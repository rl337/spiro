// US-024 / US-034: explicit composition and in-process stub inference.
use std::path::Path;

use uie_core::telemetry::ExecutionRecorder;
use uie_core::{CpuBackend, InferenceRuntime, Shape, Tensor};
use uie_iv::{uie::OverrideCiModule, Injector};
use uie_stub_models::telemetry_assert::assert_stub_executor_telemetry;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Assemble dependencies once, outside the request path.
    let injector = Injector::from_modules(&[&OverrideCiModule])?;
    let mut runtime = InferenceRuntime::new(Box::new(CpuBackend::new()));
    for loader in injector.loaders() {
        runtime.register_loader(loader);
    }

    // This bundled fixture exercises contracts without real weights.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/stubs/llm.stub");
    let model = runtime.load_model(&path)?;
    let input = Tensor::from_i32_slice(Shape::new([1, 4]), &[100, 200, 42, 3])?;
    let mut session = runtime.create_session();
    let result = runtime.infer(
        model.as_ref(),
        &[input],
        &mut session,
        ExecutionRecorder::new("compose-example"),
    );
    // A tensor Session does not own completion state. Release explicitly on
    // success or error before inspecting the fallible result.
    model.release_inference_state();
    let outcome = result?;

    assert_eq!(outcome.outputs.len(), model.outputs().len());
    for (tensor, spec) in outcome.outputs.iter().zip(model.outputs()) {
        assert_eq!(
            session.get(&spec.name).unwrap().as_bytes(),
            tensor.as_bytes()
        );
    }
    assert_eq!(outcome.trace.run_id, "compose-example");
    assert_stub_executor_telemetry(&outcome.trace);
    assert!(outcome
        .trace
        .phases
        .iter()
        .any(|p| p.name == "runtime_session_bind"));

    // The string-facing interface is a separately resolved provider.
    let embedder = injector.text_embedder();
    let mut recorder = ExecutionRecorder::new("compose-embedding");
    let vectors = embedder.embed(&["one test chunk".into()], &mut recorder)?;
    assert_eq!(vectors[0].len(), embedder.dimensions());
    uie_embeddings::assert_embed_telemetry(&recorder.finish());
    Ok(())
}
