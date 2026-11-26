//! Text completion via llama.cpp (prompt in, token ids + text out).

use std::num::NonZeroU32;
use std::sync::Arc;

use encoding_rs::UTF_8;
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::sampling::LlamaSampler;
use llama_cpp_2::token::LlamaToken;
use std::time::Instant;
use uie_core::completion_session::{
    begin_turn, commit_cold, commit_warm, release_held, HeldCompletion, PrefixReuse, TurnStart,
};
use uie_core::error::{Error, Result};
use uie_core::resource::{InferenceStateBudget, UnlimitedInferenceStateBudget};
use uie_telemetry::{ComputeDevice, InferMetrics};

use crate::engine::GgufEngine;

/// GGUF completion knobs. `context_tokens` maps to llama.cpp `n_ctx` (US-010).
/// Prefer [`complete_with_engine_budgeted`] so [US-027](../../../../docs/stories/027-bounded-inference-state.md)
/// can [`InferenceStateBudget::admit`] before `new_context` — never silently shrink prompts.
#[derive(Debug, Clone)]
pub struct CompleteOptions {
    pub max_new_tokens: u32,
    pub context_tokens: u32,
    pub temperature: f32,
}

impl Default for CompleteOptions {
    fn default() -> Self {
        Self {
            max_new_tokens: 64,
            context_tokens: 2048,
            temperature: 0.7,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompleteResult {
    pub text: String,
    pub token_ids: Vec<i32>,
    pub metrics: InferMetrics,
}

pub fn complete_with_engine(
    engine: &GgufEngine,
    prompt: &str,
    opts: &CompleteOptions,
) -> Result<CompleteResult> {
    complete_with_engine_budgeted(engine, prompt, opts, &UnlimitedInferenceStateBudget)
}

/// Complete after admitting context against an injected [`InferenceStateBudget`] (US-027).
pub fn complete_with_engine_budgeted(
    engine: &GgufEngine,
    prompt: &str,
    opts: &CompleteOptions,
    budget: &dyn InferenceStateBudget,
) -> Result<CompleteResult> {
    let vocab = engine.model.vocab();
    let tokens = vocab.tokenize(prompt.as_bytes(), true, true);
    run_generation(
        &engine.backend,
        &engine.model,
        tokens,
        opts,
        budget,
        engine.gpu_offload_active(),
    )
}

pub fn complete_from_prompt(
    engine: &GgufEngine,
    prompt: &str,
    opts: &CompleteOptions,
) -> Result<CompleteResult> {
    complete_with_engine(engine, prompt, opts)
}

pub fn complete_from_prompt_budgeted(
    engine: &GgufEngine,
    prompt: &str,
    opts: &CompleteOptions,
    budget: &dyn InferenceStateBudget,
) -> Result<CompleteResult> {
    complete_with_engine_budgeted(engine, prompt, opts, budget)
}

/// One user chat turn: apply the model's chat template, then generate completion tokens.
pub fn complete_chat_user_message(
    engine: &GgufEngine,
    user_message: &str,
    opts: &CompleteOptions,
) -> Result<CompleteResult> {
    let prompt = crate::chat::format_user_message_engine(engine, user_message)?;
    complete_with_engine(engine, &prompt, opts)
}

pub fn complete_chat_user_message_budgeted(
    engine: &GgufEngine,
    user_message: &str,
    opts: &CompleteOptions,
    budget: &dyn InferenceStateBudget,
) -> Result<CompleteResult> {
    let prompt = crate::chat::format_user_message_engine(engine, user_message)?;
    complete_with_engine_budgeted(engine, &prompt, opts, budget)
}

fn build_sampler(temperature: f32) -> LlamaSampler {
    if temperature <= 0.0 {
        LlamaSampler::greedy()
    } else {
        LlamaSampler::chain_simple([LlamaSampler::temp(temperature), LlamaSampler::dist(0)])
    }
}

fn run_generation(
    backend: &LlamaBackend,
    model: &LlamaModel,
    tokens: Vec<LlamaToken>,
    opts: &CompleteOptions,
    budget: &dyn InferenceStateBudget,
    gpu_offload_active: bool,
) -> Result<CompleteResult> {
    let prompt: Vec<i32> = tokens.iter().map(|token| token.0).collect();
    let mut ctx = None;
    let mut held = None;
    let result = drive_turn(
        DriveTurn {
            backend,
            model,
            gpu: gpu_offload_active,
            budget,
            opts,
            prompt: &prompt,
            keep: false,
        },
        &mut ctx,
        &mut held,
    );
    drop(ctx);
    release_held(&mut held, budget);
    result
}

/// One llama context kept beside its engine. `ctx` is `'static` only so it can
/// live in the executor; the engine allocation must stay put (boxed) and this
/// slot must drop first.
#[derive(Default)]
pub(crate) struct KeptGgufContext {
    pub ctx: Option<LlamaContext<'static>>,
    pub held: Option<HeldCompletion>,
}

impl KeptGgufContext {
    pub(crate) fn release(&mut self, budget: &dyn InferenceStateBudget) {
        self.ctx = None;
        release_held(&mut self.held, budget);
    }
}

/// Borrowing session: one sequence, one admission, prefix reuse across turns (US-037).
pub struct GgufCompletionSession<'a> {
    backend: &'a LlamaBackend,
    model: &'a LlamaModel,
    gpu: bool,
    budget: &'a dyn InferenceStateBudget,
    opts: CompleteOptions,
    ctx: Option<LlamaContext<'a>>,
    held: Option<HeldCompletion>,
}

impl<'a> GgufCompletionSession<'a> {
    pub fn open(
        engine: &'a GgufEngine,
        opts: CompleteOptions,
        budget: &'a dyn InferenceStateBudget,
    ) -> Self {
        Self {
            backend: &engine.backend,
            model: &engine.model,
            gpu: engine.gpu_offload_active(),
            budget,
            opts,
            ctx: None,
            held: None,
        }
    }

    pub fn turn(&mut self, prompt: &str) -> Result<CompleteResult> {
        let tokens = self.model.vocab().tokenize(prompt.as_bytes(), true, true);
        let prompt_ids: Vec<i32> = tokens.iter().map(|token| token.0).collect();
        drive_turn(
            DriveTurn {
                backend: self.backend,
                model: self.model,
                gpu: self.gpu,
                budget: self.budget,
                opts: &self.opts,
                prompt: &prompt_ids,
                keep: true,
            },
            &mut self.ctx,
            &mut self.held,
        )
    }

    pub fn close(&mut self) {
        self.ctx = None;
        release_held(&mut self.held, self.budget);
    }
}

impl Drop for GgufCompletionSession<'_> {
    fn drop(&mut self) {
        self.close();
    }
}

pub(crate) struct DriveTurn<'ctx, 'call> {
    pub backend: &'ctx LlamaBackend,
    pub model: &'ctx LlamaModel,
    pub gpu: bool,
    pub budget: &'call dyn InferenceStateBudget,
    pub opts: &'call CompleteOptions,
    pub prompt: &'call [i32],
    pub keep: bool,
}

pub(crate) fn drive_turn<'ctx>(
    turn: DriveTurn<'ctx, '_>,
    ctx_slot: &mut Option<LlamaContext<'ctx>>,
    held: &mut Option<HeldCompletion>,
) -> Result<CompleteResult> {
    let start = begin_turn(
        held,
        turn.budget,
        turn.prompt,
        turn.opts.context_tokens,
        turn.opts.max_new_tokens,
    )?;

    let (n_ctx, reuse, admission_for_commit) = match start {
        TurnStart::Cold {
            n_ctx,
            admission,
            prefill_tokens,
            previous,
        } => {
            if let Some(prev) = previous {
                *ctx_slot = None;
                turn.budget.release(prev.admission());
            }
            let created = match new_context(turn.backend, turn.model, n_ctx) {
                Ok(ctx) => ctx,
                Err(e) => {
                    turn.budget.release(&admission);
                    return Err(e);
                }
            };
            *ctx_slot = Some(created);
            (
                n_ctx,
                PrefixReuse {
                    reused_prefix_tokens: 0,
                    prefill_start: 0,
                    prefill_tokens,
                },
                Some(admission),
            )
        }
        TurnStart::Warm { n_ctx, reuse } => (n_ctx, reuse, None),
    };

    let cached_len = held
        .as_ref()
        .map(|existing| existing.cached_tokens().len() as u32)
        .unwrap_or(0);
    let ctx = ctx_slot
        .as_mut()
        .ok_or_else(|| Error::Runtime("kept context missing after admit".into()))?;
    let sampled = prefill_and_sample(&turn, ctx, cached_len, &reuse, n_ctx);
    let sampled = match sampled {
        Ok(done) => done,
        Err(e) => {
            let cold_admission = admission_for_commit;
            *ctx_slot = None;
            if let Some(admission) = cold_admission {
                turn.budget.release(&admission);
            } else {
                release_held(held, turn.budget);
            }
            return Err(e);
        }
    };

    if let Some(admission) = admission_for_commit {
        *held = Some(commit_cold(
            admission,
            n_ctx,
            turn.opts.context_tokens,
            turn.prompt,
            &sampled.token_ids,
        ));
    } else if let Some(existing) = held.as_mut() {
        commit_warm(existing, turn.prompt, &sampled.token_ids);
    }

    if !turn.keep {
        *ctx_slot = None;
        release_held(held, turn.budget);
    }

    Ok(sampled)
}

fn new_context<'a>(
    backend: &'a LlamaBackend,
    model: &'a LlamaModel,
    n_ctx: u32,
) -> Result<LlamaContext<'a>> {
    let ctx_tokens = NonZeroU32::new(n_ctx)
        .ok_or_else(|| Error::InvalidShape("context_tokens must be > 0".into()))?;
    // n_batch must hold a prompt that fits the window. The llama default is smaller
    // than a long n_ctx, and llama_decode aborts instead of returning an error.
    let params = LlamaContextParams::default()
        .with_n_ctx(Some(ctx_tokens))
        .with_n_batch(n_ctx)
        .with_n_ubatch(n_ctx);
    model
        .new_context(backend, params)
        .map_err(|e| Error::Runtime(format!("llama context: {e}")))
}

fn prefill_and_sample(
    turn: &DriveTurn<'_, '_>,
    ctx: &mut LlamaContext<'_>,
    cached_len: u32,
    reuse: &PrefixReuse,
    n_ctx: u32,
) -> Result<CompleteResult> {
    let run_started = Instant::now();

    let mut decode_from = reuse.prefill_start;
    if reuse.prefill_tokens == 0 {
        decode_from = reuse.prefill_start.saturating_sub(1);
    }
    if cached_len > decode_from {
        ctx.kv_cache_seq_rm(0, Some(decode_from), None)
            .map_err(|e| Error::Runtime(format!("kv cache trim: {e}")))?;
    }

    let decode_ids = &turn.prompt[decode_from as usize..];
    let batch_cap = decode_ids.len().max(64);
    let mut batch = LlamaBatch::new(batch_cap, 1);
    if !decode_ids.is_empty() {
        let last = decode_ids.len() - 1;
        for (offset, id) in decode_ids.iter().copied().enumerate() {
            let pos = decode_from as i32 + offset as i32;
            batch
                .add(LlamaToken(id), pos, &[0], offset == last)
                .map_err(|e| Error::Runtime(format!("batch add: {e}")))?;
        }
        let prefill_t0 = Instant::now();
        ctx.decode(&mut batch)
            .map_err(|e| Error::Runtime(format!("decode prompt: {e}")))?;
        let prefill_ms = prefill_t0.elapsed().as_secs_f64() * 1000.0;
        sample_new_tokens(turn, ctx, &mut batch, n_ctx, reuse, prefill_ms, run_started)
    } else {
        Err(Error::Runtime("nothing to decode for logits".into()))
    }
}

fn sample_new_tokens(
    turn: &DriveTurn<'_, '_>,
    ctx: &mut LlamaContext<'_>,
    batch: &mut LlamaBatch,
    n_ctx: u32,
    reuse: &PrefixReuse,
    prefill_ms: f64,
    run_started: Instant,
) -> Result<CompleteResult> {
    let prompt_len = u32::try_from(turn.prompt.len()).unwrap_or(u32::MAX);
    let room = n_ctx.saturating_sub(prompt_len);
    let max_gen = turn.opts.max_new_tokens.min(room);
    let mut sampler = build_sampler(turn.opts.temperature);
    let vocab = turn.model.vocab();
    let mut new_token_ids: Vec<i32> = Vec::new();
    let mut output_text = String::new();
    let mut ttft_ms = None;
    let decode_t0 = Instant::now();
    let mut completion_tokens = 0u32;
    let device = if turn.gpu {
        ComputeDevice::Gpu
    } else {
        ComputeDevice::Cpu
    };

    for n_cur in (prompt_len as i32..).take(max_gen as usize) {
        let token = sampler.sample(ctx, batch.n_tokens() - 1);
        sampler.accept(token);
        if vocab.is_eog(token) {
            break;
        }
        let token_bytes = vocab.token_to_piece(token, true, None);
        let mut piece = String::with_capacity(32);
        let mut decoder = UTF_8.new_decoder();
        let _ = decoder.decode_to_string(&token_bytes, &mut piece, false);
        output_text.push_str(&piece);
        new_token_ids.push(token.0);
        completion_tokens += 1;
        if ttft_ms.is_none() {
            ttft_ms = Some(run_started.elapsed().as_secs_f64() * 1000.0);
        }
        batch.clear();
        batch
            .add(token, n_cur, &[0], true)
            .map_err(|e| Error::Runtime(format!("batch add: {e}")))?;
        ctx.decode(batch)
            .map_err(|e| Error::Runtime(format!("decode token: {e}")))?;
    }

    let decode_ms = decode_t0.elapsed().as_secs_f64() * 1000.0;
    let total_ms = run_started.elapsed().as_secs_f64() * 1000.0;
    let mut metrics = InferMetrics {
        prompt_tokens: prompt_len,
        completion_tokens,
        ttft_ms,
        prefill_ms,
        decode_ms,
        total_ms,
        cpu_time_ms: prefill_ms + decode_ms,
        gpu_time_ms: if matches!(device, ComputeDevice::Gpu) {
            Some(prefill_ms + decode_ms)
        } else {
            None
        },
        ..InferMetrics::default()
    };
    let cached = if turn.keep {
        Some(prompt_len.saturating_add(completion_tokens))
    } else {
        None
    };
    metrics.record_completion_window(
        n_ctx,
        reuse.reused_prefix_tokens,
        reuse.prefill_tokens,
        cached,
    );
    metrics.recompute_rates();
    Ok(CompleteResult {
        text: output_text,
        token_ids: new_token_ids,
        metrics,
    })
}

/// Convenience for callers that hold an `Arc` budget.
pub fn complete_with_arc_budget(
    engine: &GgufEngine,
    prompt: &str,
    opts: &CompleteOptions,
    budget: &Arc<dyn InferenceStateBudget>,
) -> Result<CompleteResult> {
    complete_with_engine_budgeted(engine, prompt, opts, budget.as_ref())
}
