# US-007: Models, loaders, and registries

**Status:** shipped (registry + `InferenceExecutor`; ONNX via US-009)  
**Personas:** Jack, Liz  
**Crate / path:** `crates/uie-core/src/model.rs`

## User story

**As** Jack, handing off a model file—and **as** Liz, wiring it into the engine  
**I want** the runtime to pick the right loader and run the model  
**So that** we add new formats in separate crates without Liz editing the core every time Jack changes vendors.

## In plain terms

UIE splits “models” into two styles:

| Style | Trait | Typical use |
|-------|--------|-------------|
| **Plan-based** | [Inference model](../glossary.md#inference-model) | Expose an [execution plan](./005-execution-plans.md); run via `run_model`. |
| **End-to-end** | [Inference executor](../glossary.md#inference-executor) | One `infer(inputs)` call; used by ONNX today. |

Every [`InferenceExecutor`](../glossary.md#inference-executor) implements `infer(..., telemetry: &mut ExecutionRecorder)` so stubs and real models emit the same traces ([US-023](./023-inference-telemetry.md)).

A [model loader](../glossary.md#model-loader):

1. Declares its `format_id` (for example `"onnx"`).
2. Answers `can_load(path)` (often by file extension).
3. Returns a boxed **inference executor**.

The [model loader registry](../glossary.md#model-loader-registry) on the [runtime](./004-runtime-sessions.md) tries each loader until one matches. [I/O specs](../glossary.md#io-spec) describe expected input/output tensors after load.

## Related stories

- [US-004 — Runtime](./004-runtime-sessions.md) (`load_model`, `infer`)
- [US-009 — ONNX MNIST](./009-onnx-mnist.md) (first real loader)
- [US-005 — Plans](./005-execution-plans.md) (plan-style models)

## Terms used

- [Model loader](../glossary.md#model-loader)
- [Model loader registry](../glossary.md#model-loader-registry)
- [Inference executor](../glossary.md#inference-executor)
- [Inference model](../glossary.md#inference-model)
- [I/O spec](../glossary.md#io-spec)

## Acceptance notes

- The `uie-core` Rustdoc guide includes a complete teaching loader/executor and
  error-path examples, exercised by `cargo test --doc -p uie-core`. Run the same
  program with `cargo run -p uie-core --example identity`; it asserts output
  values, named session binding, failure behavior, and recorded execution phases.

- `ModelLoader`, `InferenceExecutor`, `IoSpec`, `ModelLoaderRegistry`, `ModelSource`.
- `InferenceRuntime::with_loader` + `load_model`.
- ONNX implementation tracked in [US-009](./009-onnx-mnist.md).

## Acceptance tests

| Runner | Path | Command |
|--------|------|---------|
| Rust | `crates/uie-acceptance/tests/us_007_model_loader.rs` | `cargo test -p uie-acceptance --test us_007_model_loader` |
| Rust (live) | `crates/uie-acceptance/tests/live_models.rs` | `UIE_ACCEPTANCE_MODE=live cargo test -p uie-acceptance live_us_007_load_path_from_env` |

## Observability

- **Events:** `stub_executor_loaded`, `loader_infer_trace`
- **Trace:** `assert_stub_executor_telemetry`, `assert_infer_outcome_trace`
- **CI test:** `us_007_model_loader.rs`
- **Live:** `live_us_007_load_path_from_env` records load/infer events when `UIE_LIVE_MODEL_PATH` is set
