use std::path::Path;
use std::sync::{Arc, Mutex};

use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::model::LlamaModel;

use uie_core::error::{Error, Result};
use uie_core::model::{InferenceExecutor, IoSpec, ModelMetadata};
use uie_core::resource::{InferenceStateBudget, UnlimitedInferenceStateBudget};
use uie_core::tensor::{DataType, Shape, Tensor};
use uie_telemetry::ExecutionRecorder;

pub const MAX_PROMPT_BYTES: usize = 2048;
const MAX_NEW_TOKENS: usize = 128;
const PAD_TOKEN_ID: i32 = 0;

use crate::complete::{drive_turn, CompleteOptions, KeptGgufContext};
use crate::engine::GgufEngine;
use crate::gpu::GgufGpuOffload;

pub struct GgufLlmExecutor {
    /// Dropped before `engine` so the llama context dies while the model is alive.
    kept: Mutex<KeptGgufContext>,
    engine: Box<GgufEngine>,
    budget: Arc<dyn InferenceStateBudget>,
    max_new_tokens: usize,
    context_tokens: u32,
    metadata: ModelMetadata,
    inputs: Vec<IoSpec>,
    outputs: Vec<IoSpec>,
}

impl GgufLlmExecutor {
    pub fn from_path(
        path: &Path,
        max_new_tokens: usize,
        budget: Arc<dyn InferenceStateBudget>,
    ) -> Result<Self> {
        Self::from_path_with_offload(path, max_new_tokens, budget, GgufGpuOffload::cpu_only())
    }

    pub fn from_path_with_offload(
        path: &Path,
        max_new_tokens: usize,
        budget: Arc<dyn InferenceStateBudget>,
        offload: GgufGpuOffload,
    ) -> Result<Self> {
        let engine = GgufEngine::load_with_offload(path, offload)?;
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("gguf")
            .to_string();
        Ok(Self {
            kept: Mutex::new(KeptGgufContext::default()),
            engine: Box::new(engine),
            budget,
            max_new_tokens,
            context_tokens: CompleteOptions::default().context_tokens,
            metadata: ModelMetadata {
                name,
                format: "gguf".into(),
                ops: 0,
            },
            inputs: vec![IoSpec {
                name: "prompt".into(),
                shape: Shape::new([MAX_PROMPT_BYTES]),
                dtype: DataType::U8,
            }],
            outputs: vec![
                IoSpec {
                    name: "completion_text".into(),
                    shape: Shape::new([MAX_NEW_TOKENS]),
                    dtype: DataType::U8,
                },
                IoSpec {
                    name: "output_ids".into(),
                    shape: Shape::new([1, MAX_NEW_TOKENS]),
                    dtype: DataType::I32,
                },
            ],
        })
    }

    pub fn set_context_tokens(&mut self, context_tokens: u32) {
        self.context_tokens = context_tokens;
    }

    pub fn with_unlimited_budget(path: &Path, max_new_tokens: usize) -> Result<Self> {
        Self::from_path(
            path,
            max_new_tokens,
            Arc::new(UnlimitedInferenceStateBudget),
        )
    }

    pub fn path(&self) -> &Path {
        &self.engine.path
    }
}

impl InferenceExecutor for GgufLlmExecutor {
    fn metadata(&self) -> &ModelMetadata {
        &self.metadata
    }

    fn inputs(&self) -> &[IoSpec] {
        &self.inputs
    }

    fn outputs(&self) -> &[IoSpec] {
        &self.outputs
    }

    fn infer(&self, inputs: &[Tensor], telemetry: &mut ExecutionRecorder) -> Result<Vec<Tensor>> {
        if inputs.is_empty() {
            return Err(Error::Runtime("expected prompt tensor".into()));
        }

        let device = if self.engine.gpu_offload_active() {
            uie_telemetry::ComputeDevice::Gpu
        } else {
            uie_telemetry::ComputeDevice::Cpu
        };

        let result = telemetry.phase("gguf_complete", device, || {
            let prompt = prompt_from_tensor(&inputs[0])?;
            let opts = CompleteOptions {
                max_new_tokens: self.max_new_tokens as u32,
                context_tokens: self.context_tokens,
                ..CompleteOptions::default()
            };
            self.turn_kept(&prompt, &opts)
        })?;
        merge_gguf_metrics(telemetry, &result);

        let text_bytes = result.text.as_bytes();
        let mut text_buf = vec![0u8; MAX_NEW_TOKENS];
        let copy_len = text_bytes.len().min(MAX_NEW_TOKENS);
        text_buf[..copy_len].copy_from_slice(&text_bytes[..copy_len]);

        let mut out_ids = vec![PAD_TOKEN_ID; MAX_NEW_TOKENS];
        let copy_ids = result.token_ids.len().min(MAX_NEW_TOKENS);
        for (i, t) in result.token_ids.iter().take(copy_ids).enumerate() {
            out_ids[i] = *t;
        }

        Ok(vec![
            Tensor::from_bytes(DataType::U8, Shape::new([MAX_NEW_TOKENS]), text_buf)?,
            Tensor::from_i32_slice(Shape::new([1, MAX_NEW_TOKENS]), &out_ids)?,
        ])
    }

    fn release_inference_state(&self) {
        if let Ok(mut kept) = self.kept.lock() {
            kept.release(self.budget.as_ref());
        }
    }
}

impl GgufLlmExecutor {
    fn turn_kept(
        &self,
        prompt: &str,
        opts: &CompleteOptions,
    ) -> Result<crate::complete::CompleteResult> {
        let backend_ptr = &self.engine.backend as *const LlamaBackend;
        let model_ptr = &self.engine.model as *const LlamaModel;
        let gpu = self.engine.gpu_offload_active();
        let mut kept = self
            .kept
            .lock()
            .map_err(|_| Error::Runtime("gguf context lock".into()))?;
        let tokens = self
            .engine
            .model
            .vocab()
            .tokenize(prompt.as_bytes(), true, true);
        let prompt_ids: Vec<i32> = tokens.iter().map(|token| token.0).collect();
        // SAFETY: `engine` is boxed, so the model address stays put when the
        // executor moves. These `'static` borrows are not stored. The context
        // kept in `kept` holds the C model pointer and is dropped before `engine`.
        let backend: &'static LlamaBackend = unsafe { &*backend_ptr };
        let model: &'static LlamaModel = unsafe { &*model_ptr };
        let budget = self.budget.as_ref();
        let crate::complete::KeptGgufContext { ctx, held } = &mut *kept;
        drive_turn(
            crate::complete::DriveTurn {
                backend,
                model,
                gpu,
                budget,
                opts,
                prompt: &prompt_ids,
                keep: true,
            },
            ctx,
            held,
        )
    }
}

fn merge_gguf_metrics(telemetry: &mut ExecutionRecorder, result: &crate::complete::CompleteResult) {
    let m = telemetry.metrics_mut();
    *m = result.metrics.clone();
}

fn prompt_from_tensor(t: &Tensor) -> Result<String> {
    match t.dtype() {
        DataType::U8 => {
            let bytes = t.as_bytes();
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            String::from_utf8(bytes[..end].to_vec())
                .map_err(|e| Error::Runtime(format!("prompt utf8: {e}")))
        }
        DataType::I32 => {
            let ids = t.as_i32_slice()?;
            let trimmed: Vec<_> = ids
                .iter()
                .take_while(|&&id| id != PAD_TOKEN_ID)
                .copied()
                .collect();
            if trimmed.is_empty() {
                return Err(Error::Runtime("empty I32 prompt".into()));
            }
            Ok(trimmed
                .iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(" "))
        }
        other => Err(Error::DtypeMismatch {
            expected: DataType::U8,
            got: other,
        }),
    }
}

/// Build a fixed-size U8 prompt tensor (NUL-padded).
pub fn prompt_tensor(text: &str, max_len: usize) -> Result<Tensor> {
    let mut buf = vec![0u8; max_len];
    let bytes = text.as_bytes();
    let n = bytes.len().min(max_len);
    buf[..n].copy_from_slice(&bytes[..n]);
    Tensor::from_bytes(DataType::U8, Shape::new([max_len]), buf)
}
