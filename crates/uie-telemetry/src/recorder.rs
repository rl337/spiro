use web_time::Instant;

use crate::device::ComputeDevice;
use crate::metrics::InferMetrics;
use crate::sink::global_sink;
use crate::trace::{ExecutionTrace, PhaseSpan};

/// Mutable per-run trace builder. Create a fresh recorder for each run.
///
/// Owned runtime calls finish it; direct executor/embed calls borrow it and leave
/// finishing to the caller. Dropping it emits nothing. Cloning copies phases and
/// start time, not an independent fresh run. No tensor contents are recorded here.
#[derive(Debug, Clone)]
pub struct ExecutionRecorder {
    run_id: String,
    model_name: Option<String>,
    model_format: Option<String>,
    user_story: Option<String>,
    backend_id: Option<String>,
    transport: Option<String>,
    started: Instant,
    phases: Vec<PhaseSpan>,
    metrics: InferMetrics,
}

impl ExecutionRecorder {
    /// Start a wall clock with a caller-defined correlation id and empty metrics.
    ///
    /// The id is not generated or checked for uniqueness. No sink I/O occurs yet.
    pub fn new(run_id: impl Into<String>) -> Self {
        Self {
            run_id: run_id.into(),
            model_name: None,
            model_format: None,
            user_story: None,
            backend_id: None,
            transport: None,
            started: Instant::now(),
            phases: Vec::new(),
            metrics: InferMetrics::default(),
        }
    }

    /// Set display model name and format, returning the owned recorder.
    pub fn with_model(mut self, name: impl Into<String>, format: impl Into<String>) -> Self {
        self.model_name = Some(name.into());
        self.model_format = Some(format.into());
        self
    }

    /// Set the backend diagnostic label, returning the owned recorder.
    pub fn with_backend(mut self, id: impl Into<String>) -> Self {
        self.backend_id = Some(id.into());
        self
    }

    /// Set an informational transport label, such as `ipc`.
    pub fn with_transport(mut self, t: impl Into<String>) -> Self {
        self.transport = Some(t.into());
        self
    }

    /// Direct executor calls (no runtime) still tag stub/format for acceptance traces.
    pub fn tag_stub_executor(
        &mut self,
        model_name: impl Into<String>,
        user_story: impl Into<String>,
    ) {
        if self.model_format.is_none() {
            self.model_format = Some("stub".into());
        }
        if self.model_name.is_none() {
            self.model_name = Some(model_name.into());
        }
        if self.user_story.is_none() {
            self.user_story = Some(user_story.into());
        }
    }

    /// Borrow counters for an executor to populate measurements.
    ///
    /// Durations use milliseconds and rates use tokens/second. Values are not
    /// validated here; inapplicable/unmeasured optional fields should remain `None`.
    pub fn metrics_mut(&mut self) -> &mut InferMetrics {
        &mut self.metrics
    }

    /// Append a phase and add its supplied duration to applicable device totals.
    ///
    /// Duration is milliseconds; no validation or automatic timing occurs. Nested
    /// phases can double-count device totals relative to wall time.
    pub fn record_phase_ms(
        &mut self,
        name: impl Into<String>,
        device: ComputeDevice,
        duration_ms: f64,
    ) {
        self.metrics.add_phase_time(device, duration_ms);
        self.phases.push(PhaseSpan {
            name: name.into(),
            device,
            duration_ms,
        });
    }

    /// Time a closure and record a phase span.
    pub fn phase<R>(
        &mut self,
        name: impl Into<String>,
        device: ComputeDevice,
        f: impl FnOnce() -> R,
    ) -> R {
        let t0 = Instant::now();
        let out = f();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        self.record_phase_ms(name, device, ms);
        out
    }

    /// Consume this recorder, calculate wall time/rates, emit, and return the trace.
    ///
    /// Emission is synchronous through the process-wide sink and may block. The
    /// sink API reports no errors; the JSONL sink is best-effort. Panics in a custom
    /// sink propagate. Call once after the measured operation, including explicit
    /// finishing after direct-call errors if partial phases are required.
    pub fn finish(mut self) -> ExecutionTrace {
        self.metrics.total_ms = self.started.elapsed().as_secs_f64() * 1000.0;
        self.metrics.recompute_rates();
        let trace = ExecutionTrace {
            run_id: self.run_id,
            model_name: self.model_name,
            model_format: self.model_format,
            user_story: self.user_story,
            backend_id: self.backend_id,
            transport: self.transport,
            phases: self.phases,
            metrics: self.metrics,
        };
        global_sink().emit(&trace);
        trace
    }
}
