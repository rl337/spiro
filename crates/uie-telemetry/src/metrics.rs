use serde::{Deserialize, Serialize};

use crate::device::ComputeDevice;

/// Aggregate counters for one inference run (LLM-oriented; other modalities fill what applies).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InferMetrics {
    /// Prompt-token count when the executor has a tokenizer; stub meanings vary.
    pub prompt_tokens: u32,
    /// Generated-token count when measured; do not infer tokenizer usage for stubs.
    pub completion_tokens: u32,
    /// Time to first **generated** token (ms); `None` if no generation step.
    pub ttft_ms: Option<f64>,
    /// Executor-reported prefill duration in milliseconds.
    pub prefill_ms: f64,
    /// Executor-reported decode duration in milliseconds.
    pub decode_ms: f64,
    /// Recorder wall-clock elapsed milliseconds at finish.
    pub total_ms: f64,
    /// Sum of phase times tagged [`ComputeDevice::Cpu`].
    pub cpu_time_ms: f64,
    /// Sum of phase times tagged [`ComputeDevice::Gpu`]; `None` if no GPU phases recorded.
    pub gpu_time_ms: Option<f64>,
    /// Completion tokens per second over decode window only.
    pub decode_tokens_per_sec: Option<f64>,
    /// End-to-end tokens per second (prompt + completion over `total_ms`).
    pub overall_tokens_per_sec: Option<f64>,
    /// Context window admitted for this run. `None` until a budgeted completion fills it.
    #[serde(default)]
    pub admitted_n_ctx: Option<u32>,
    /// Prompt tokens already resident in a kept context. `None` when the run did not measure reuse.
    #[serde(default)]
    pub reused_prefix_tokens: Option<u32>,
    /// Prompt tokens decoded this turn (the suffix after a prefix hit). `None` when unmeasured.
    #[serde(default)]
    pub prefill_tokens: Option<u32>,
    /// Tokens left resident after the turn. `None` when the context was not kept.
    #[serde(default)]
    pub cached_tokens: Option<u32>,
    /// Draft tokens accepted by an exact verifier. Stays `None` until a drafter exists (US-037).
    #[serde(default)]
    pub accepted_draft_tokens: Option<u32>,
}

impl InferMetrics {
    /// Record the context window for one completion. Draft acceptance stays unknown.
    pub fn record_completion_window(
        &mut self,
        admitted_n_ctx: u32,
        reused_prefix_tokens: u32,
        prefill_tokens: u32,
        cached_tokens: Option<u32>,
    ) {
        self.admitted_n_ctx = Some(admitted_n_ctx);
        self.reused_prefix_tokens = Some(reused_prefix_tokens);
        self.prefill_tokens = Some(prefill_tokens);
        self.cached_tokens = cached_tokens;
    }

    /// Calculate rates when duration and token count are positive.
    ///
    /// Does not clear a previously supplied rate when its prerequisites become zero.
    /// Use a fresh recorder/metrics value for each run.
    pub fn recompute_rates(&mut self) {
        if self.decode_ms > 0.0 && self.completion_tokens > 0 {
            self.decode_tokens_per_sec =
                Some(self.completion_tokens as f64 / (self.decode_ms / 1000.0));
        }
        let total_tokens = self.prompt_tokens.saturating_add(self.completion_tokens);
        if self.total_ms > 0.0 && total_tokens > 0 {
            self.overall_tokens_per_sec = Some(total_tokens as f64 / (self.total_ms / 1000.0));
        }
    }

    /// Add milliseconds to CPU/GPU totals; other categories do not add a total.
    pub fn add_phase_time(&mut self, device: ComputeDevice, duration_ms: f64) {
        match device {
            ComputeDevice::Cpu => self.cpu_time_ms += duration_ms,
            ComputeDevice::Gpu => {
                *self.gpu_time_ms.get_or_insert(0.0) += duration_ms;
            }
            ComputeDevice::Accelerator | ComputeDevice::Unknown => {}
        }
    }
}
