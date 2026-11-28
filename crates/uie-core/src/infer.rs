//! Successful inference outcomes and runtime execution plumbing.

#![deny(missing_docs)]

use uie_telemetry::{ComputeDevice, ExecutionRecorder, ExecutionTrace};

use crate::backend::Backend;
use crate::error::Result;
use crate::model::InferenceExecutor;
use crate::runtime::Session;
use crate::tensor::Tensor;

/// Result of [`crate::InferenceRuntime::infer`].
#[derive(Debug)]
pub struct InferOutcome {
    /// Owned executor results in declared output order.
    pub outputs: Vec<Tensor>,
    /// Finished success trace, also emitted to the global telemetry sink.
    pub trace: ExecutionTrace,
}

/// Low-level implementation of [`crate::InferenceRuntime::infer`].
///
/// Has the same validation, ownership, failure, and lifecycle limitations as
/// the runtime method. Most application callers should use the runtime entrypoint.
pub fn run_infer_with_trace(
    backend: &dyn Backend,
    model: &dyn InferenceExecutor,
    inputs: &[Tensor],
    session: &mut Session<'_>,
    recorder: ExecutionRecorder,
) -> Result<InferOutcome> {
    if inputs.len() != model.inputs().len() {
        return Err(crate::error::Error::Runtime(format!(
            "expected {} inputs, got {}",
            model.inputs().len(),
            inputs.len()
        )));
    }

    let mut rec = recorder.with_backend(backend.id().to_string()).with_model(
        model.metadata().name.clone(),
        model.metadata().format.clone(),
    );

    let outputs = model.infer(inputs, &mut rec)?;

    rec.phase("runtime_session_bind", ComputeDevice::Cpu, || {
        for (i, spec) in model.outputs().iter().enumerate() {
            if let Some(tensor) = outputs.get(i) {
                session.bind(spec.name.clone(), tensor.clone());
            }
        }
        Ok(())
    })?;

    let trace = rec.finish();
    Ok(InferOutcome { outputs, trace })
}
