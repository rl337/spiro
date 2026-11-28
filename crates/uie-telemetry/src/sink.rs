use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use tracing::debug;

use crate::trace::ExecutionTrace;

/// Process-wide synchronous consumer of finished traces.
///
/// Implementations must synchronize shared state and should bound latency.
/// Emission has no error return. Avoid re-entering global sink access from `emit`:
/// that callback runs while its global mutex is held.
pub trait TelemetrySink: Send + Sync {
    /// Consume a borrowed trace synchronously without taking ownership.
    fn emit(&self, trace: &ExecutionTrace);
}

/// Discard traces without I/O (the default when JSONL is not configured).
pub struct NoopSink;

impl TelemetrySink for NoopSink {
    fn emit(&self, _trace: &ExecutionTrace) {}
}

/// Best-effort append-only JSON-lines file sink.
///
/// Opens the file for each emission. Failures do not fail inference; serialization
/// failures are logged and file-open/write errors are ignored. Separate sink
/// instances/processes writing one file do not gain a shared cross-process lock.
pub struct JsonlSink {
    path: PathBuf,
}

impl JsonlSink {
    /// Read `UIE_TRACE_JSONL`; return a configured sink without creating the file.
    ///
    /// This is a legacy telemetry bootstrap helper, not a per-request configuration
    /// API. New host configuration should pass an explicit path at composition time.
    pub fn from_env() -> Option<Self> {
        std::env::var("UIE_TRACE_JSONL").ok().map(|p| Self {
            path: PathBuf::from(p),
        })
    }

    /// Store an output path without creating parent directories or opening it.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

impl TelemetrySink for JsonlSink {
    fn emit(&self, trace: &ExecutionTrace) {
        let line = match serde_json::to_string(trace) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(error = %e, "trace serialize failed");
                return;
            }
        };
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let _ = writeln!(f, "{line}");
            debug!(path = %self.path.display(), run_id = %trace.run_id, "trace appended");
        }
    }
}

fn default_sink() -> Box<dyn TelemetrySink> {
    JsonlSink::from_env()
        .map(|s| Box::new(s) as Box<dyn TelemetrySink>)
        .unwrap_or_else(|| Box::new(NoopSink))
}

static GLOBAL_SINK: OnceLock<Mutex<Box<dyn TelemetrySink>>> = OnceLock::new();

/// Access the process-wide sink, lazily configured from `UIE_TRACE_JSONL` once.
///
/// The returned handle locks during emission; poisoned locks silently drop traces.
pub fn global_sink() -> SinkGuard<'static> {
    let lock = GLOBAL_SINK.get_or_init(|| Mutex::new(default_sink()));
    SinkGuard { lock }
}

/// Handle to the global sink; emission acquires the internal mutex.
pub struct SinkGuard<'a> {
    lock: &'a Mutex<Box<dyn TelemetrySink>>,
}

impl SinkGuard<'_> {
    /// Forward synchronously under the global mutex, or drop on lock poisoning.
    pub fn emit(&self, trace: &ExecutionTrace) {
        if let Ok(guard) = self.lock.lock() {
            guard.emit(trace);
        }
    }
}

/// Replace the process-wide sink for subsequent emissions.
///
/// Affects every caller, not just the current request; blocks on an in-flight
/// emission. A poisoned mutex causes a silent no-op. Configure at bootstrap,
/// not concurrently per request. No restoration guard is returned.
pub fn set_global_sink(sink: Box<dyn TelemetrySink>) {
    let lock = GLOBAL_SINK.get_or_init(|| Mutex::new(default_sink()));
    if let Ok(mut guard) = lock.lock() {
        *guard = sink;
    }
}
