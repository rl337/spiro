use serde::{Deserialize, Serialize};

use crate::device::ComputeDevice;
use crate::metrics::InferMetrics;

/// One labeled phase with a measured or supplied duration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhaseSpan {
    /// Executor-defined phase label, such as `prefill`.
    pub name: String,
    /// Device category supplied by the recorder caller; not independently probed.
    pub device: ComputeDevice,
    /// Phase elapsed duration in milliseconds.
    pub duration_ms: f64,
}

/// Owned completed run measurements, serializable to JSON.
///
/// Contains identifiers and timing data, not tensor payloads. Optional fields
/// mean unmeasured or inapplicable, not a measured zero.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionTrace {
    /// Caller-supplied correlation id; no uniqueness guarantee.
    pub run_id: String,
    /// Optional display model label, not a content identity.
    pub model_name: Option<String>,
    /// Optional loader format label.
    pub model_format: Option<String>,
    /// User story id for stub and catalog rows (e.g. `US-010`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_story: Option<String>,
    /// Optional backend diagnostic identity.
    pub backend_id: Option<String>,
    /// Optional caller-supplied transport label.
    pub transport: Option<String>,
    /// Phase spans in recording order; nesting/overlap is permitted.
    pub phases: Vec<PhaseSpan>,
    /// Aggregated measurements and derived rates.
    pub metrics: InferMetrics,
}

/// Wire-friendly subset for IPC / dashboards.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceSummary {
    /// Caller correlation id copied from the full trace.
    pub run_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Optional acceptance/story label; not required for live models.
    pub user_story: Option<String>,
    /// End-to-end elapsed wall time in milliseconds.
    pub total_ms: f64,
    /// Time to first generated token in milliseconds, if measured.
    pub ttft_ms: Option<f64>,
    /// Generated tokens/second in the decode window, if measured.
    pub decode_tokens_per_sec: Option<f64>,
    /// Sum of CPU-tagged phase durations; may include nested phases.
    pub cpu_time_ms: f64,
    /// Sum of GPU-tagged phase durations, or None if no GPU phase was recorded.
    pub gpu_time_ms: Option<f64>,
}

impl From<&ExecutionTrace> for TraceSummary {
    fn from(t: &ExecutionTrace) -> Self {
        Self {
            run_id: t.run_id.clone(),
            user_story: t.user_story.clone(),
            total_ms: t.metrics.total_ms,
            ttft_ms: t.metrics.ttft_ms,
            decode_tokens_per_sec: t.metrics.decode_tokens_per_sec,
            cpu_time_ms: t.metrics.cpu_time_ms,
            gpu_time_ms: t.metrics.gpu_time_ms,
        }
    }
}
