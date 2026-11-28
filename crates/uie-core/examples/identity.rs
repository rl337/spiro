// US-004 / US-007: a complete loader -> executor -> runtime -> session journey.
// The .identity suffix denotes a teaching format; no file is read or downloaded.
use std::path::Path;

use uie_core::telemetry::{ComputeDevice, ExecutionRecorder};
use uie_core::{
    Backend, CpuBackend, DataType, Error, InferenceExecutor, InferenceRuntime, IoSpec, ModelLoader,
    ModelMetadata, Result, Shape, Tensor,
};

struct Identity {
    metadata: ModelMetadata,
    inputs: Vec<IoSpec>,
    outputs: Vec<IoSpec>,
}

impl InferenceExecutor for Identity {
    fn metadata(&self) -> &ModelMetadata {
        &self.metadata
    }
    fn inputs(&self) -> &[IoSpec] {
        &self.inputs
    }
    fn outputs(&self) -> &[IoSpec] {
        &self.outputs
    }

    fn infer(&self, inputs: &[Tensor], recorder: &mut ExecutionRecorder) -> Result<Vec<Tensor>> {
        recorder.phase("identity_copy", ComputeDevice::Cpu, || {
            // Implementations validate their contract, even for direct calls.
            if inputs.len() != 1 || inputs[0].shape().dims() != [2] {
                return Err(Error::InvalidShape(
                    "expected one tensor of shape [2]".into(),
                ));
            }
            if inputs[0].dtype() != DataType::U8 {
                return Err(Error::DtypeMismatch {
                    expected: DataType::U8,
                    got: inputs[0].dtype(),
                });
            }
            // Cloning shares immutable bytes; no numeric alignment assumptions.
            Ok(vec![inputs[0].clone()])
        })
    }
}

struct IdentityLoader;

impl ModelLoader for IdentityLoader {
    fn format_id(&self) -> &str {
        "identity-example"
    }
    fn can_load(&self, path: &Path) -> bool {
        path.extension()
            .is_some_and(|extension| extension == "identity")
    }
    fn load(&self, path: &Path, _backend: &dyn Backend) -> Result<Box<dyn InferenceExecutor>> {
        if !self.can_load(path) {
            return Err(Error::ModelLoad(
                "expected .identity teaching format".into(),
            ));
        }
        let slot = |name: &str| IoSpec {
            name: name.into(),
            shape: Shape::new([2]),
            dtype: DataType::U8,
        };
        Ok(Box::new(Identity {
            metadata: ModelMetadata {
                name: "identity".into(),
                format: self.format_id().into(),
                ops: 1,
            },
            inputs: vec![slot("input")],
            outputs: vec![slot("output")],
        }))
    }
}

fn main() -> Result<()> {
    let runtime =
        InferenceRuntime::new(Box::new(CpuBackend::new())).with_loader(Box::new(IdentityLoader));
    let model = runtime.load_model(Path::new("example.identity"))?;
    assert_eq!(model.inputs()[0].name, "input");

    let mut session = runtime.create_session();
    let input = Tensor::from_bytes(DataType::U8, Shape::new([2]), vec![7, 9])?;
    let outcome = runtime.infer(
        model.as_ref(),
        &[input],
        &mut session,
        ExecutionRecorder::new("identity-success"),
    )?;
    assert_eq!(outcome.outputs[0].as_bytes(), &[7, 9]);
    assert_eq!(session.get("output").unwrap().as_bytes(), &[7, 9]);
    assert!(outcome
        .trace
        .phases
        .iter()
        .any(|p| p.name == "identity_copy"));
    assert!(outcome
        .trace
        .phases
        .iter()
        .any(|p| p.name == "runtime_session_bind"));

    // Input count is checked by the runtime; shape/dtype by this executor.
    let wrong_dtype = Tensor::from_i32_slice(Shape::new([2]), &[7, 9])?;
    let error = runtime
        .infer(
            model.as_ref(),
            &[wrong_dtype],
            &mut session,
            ExecutionRecorder::new("identity-rejected"),
        )
        .unwrap_err();
    assert!(matches!(error, Error::DtypeMismatch { .. }));
    // A failed inference does not imply the old output was cleared.
    assert_eq!(session.get("output").unwrap().as_bytes(), &[7, 9]);

    assert!(matches!(
        runtime.load_model(Path::new("unsupported.other")),
        Err(Error::ModelLoad(_))
    ));
    model.release_inference_state(); // No-op for this stateless executor.
    Ok(())
}
