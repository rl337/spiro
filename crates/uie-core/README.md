# UIE model execution

`uie-core` defines **model loading, tensor I/O, and inference execution**.
`uie-iv` assembles configured providers for the host to pass to it. Core has no
DI-framework dependency and does not read `UIE_*` environment variables. Both
APIs are pre-1.0.

## Application and extension entrypoints

Applications use [`InferenceRuntime`] with an owned [`Backend`], register
[`ModelLoader`] implementations, load an owned [`InferenceExecutor`], then call
[`InferenceRuntime::infer`] with positional [`Tensor`] inputs. [`InferOutcome`]
returns owned outputs and a finished execution trace. [`Session`] stores named
outputs and caller-bound tensors.

The execution contracts live in [`model`], [`runtime`], [`tensor`], [`error`],
[`backend`], [`infer`], and [`resource`]. [`telemetry`] reexports trace/recorder
types. [`ModelMetadata`] is descriptive; it is not a content identity.

The graph-plan API ([`InferenceModel`], [`ExecutionPlan`], [`Op`], [`OpKind`]) is
an experimental scaffold. [`InferenceRuntime::run_op`] accepts only `Noop` today;
it does not forward arbitrary operations to [`Backend::execute`]. `SessionConfig`
is reserved and is not consumed by session creation. Capability probes,
accelerator fakes, and completion-cache helpers are specialized/experimental
exports, not evidence that every hardware path is implemented.

## Tensor layout and ownership

A [`Tensor`] is contiguous immutable bytes with dtype and shape. Clones share
storage through `Arc`; typed constructors copy their inputs into little-endian
bytes. [`TensorView`] borrows bytes and owns a clone of the dimensions.

```rust
use uie_core::{DataType, Shape, Tensor};

let tensor = Tensor::from_f32_slice(Shape::new([1, 2]), &[0.25, 0.75])?;
assert_eq!(tensor.dtype(), DataType::F32);
assert_eq!(tensor.nbytes(), 8);
assert_eq!(tensor.shape().dims(), &[1, 2]);
let clone = tensor.clone();
assert_eq!(tensor.as_bytes().as_ptr(), clone.as_bytes().as_ptr());
let values: Vec<f32> = tensor.as_bytes().chunks_exact(4)
    .map(|bytes| f32::from_le_bytes(bytes.try_into().unwrap())).collect();
assert_eq!(values, vec![0.25, 0.75]);
# Ok::<(), uie_core::Error>(())
```

Bound shape products and allocations before constructing tensors. [`Shape::new`]
is unchecked and [`Shape::num_elements`] can overflow. [`Tensor::from_bytes`]
checks computed byte count but not positive dimensions; zero-allocation helpers
reject empty/zero dimensions. Scalar/empty-tensor policy is not uniform yet.
[`Tensor::as_f32_slice`] / [`Tensor::as_i32_slice`] use native-endian views and
can panic on misaligned bytes. Explicit little-endian decoding, as above, avoids
those assumptions. Text helpers use a lone-zero sentinel, making a single NUL
and empty text ambiguous. These are current limits, not intended guarantees.

## Positional model I/O and named session storage

[`InferenceExecutor::inputs`] defines slice order. Binding tensors into a session
does not supply or reorder the inference `inputs` argument. The runtime checks
**input count only**; executors must validate actual shape/dtype and produce one
correctly typed/shaped result per output spec. Runtime output validation is not
yet uniform.

Success binds outputs by spec name, replacing previous entries and sharing
immutable storage with the returned tensors. The arena also supports scratch
allocation and moving tensors out:

```rust
use uie_core::{CpuBackend, DataType, InferenceRuntime, Shape, Tensor};

let runtime = InferenceRuntime::new(Box::new(CpuBackend::new()));
let mut session = runtime.create_session();
session.allocate("scratch", DataType::U8, Shape::new([2]))?;
assert_eq!(session.get("scratch").unwrap().as_bytes(), &[0, 0]);
session.bind("scratch", Tensor::from_bytes(DataType::U8, Shape::new([2]), vec![4, 5])?);
let output = session.take("scratch").unwrap();
assert_eq!(output.as_bytes(), &[4, 5]);
assert!(session.get("scratch").is_none());
# Ok::<(), uie_core::Error>(())
```

## Runtime, executor, and session lifetimes

The runtime owns its backend and loaders. The caller owns a loaded executor;
its return type cannot borrow the backend supplied to `ModelLoader::load`, so
it must own retained resources. A session borrows its backend and cannot outlive
it. This deliberately invalid example is checked by Rustdoc:

```compile_fail
use uie_core::{CpuBackend, InferenceRuntime};

let session = {
    let runtime = InferenceRuntime::new(Box::new(CpuBackend::new()));
    runtime.create_session() // Would borrow a runtime that is about to be dropped.
};
let _ = session.get("output");
```

Create sessions from the runtime used for inference: there is no backend identity
check for independently constructed sessions. A tensor arena is **not a generation
conversation or KV-cache owner**. Stateful clients must serialize their logical
conversation and call [`InferenceExecutor::release_inference_state`] when it ends,
including after an error. Dropping the arena does not perform this cleanup.
`Send + Sync` requires synchronized state; it does not guarantee parallelism or
isolated conversations.

## Failure and telemetry

Match [`Error`] variants rather than display strings. They distinguish tensor
validation, model loading, backend/runtime/I/O failures, unsupported operations,
and budget refusal/negotiation. Recovery is operation-specific; retrying can
repeat expensive work or mutate state again.

```rust
use std::path::Path;
use uie_core::{CpuBackend, Error, InferenceRuntime};

let runtime = InferenceRuntime::new(Box::new(CpuBackend::new()));
assert!(matches!(runtime.load_model(Path::new("unknown.format")), Err(Error::ModelLoad(_))));
```

Runtime inference consumes its `ExecutionRecorder`. Success finishes it, emits
to the process-wide sink, and returns the trace. Failure currently returns no
trace and does not finish it. Old session values may remain after failed runs;
there is no transactional reset of executor state.

Direct [`InferenceExecutor::infer`] calls borrow a recorder instead: the caller
can finish it after success or error to retain recorded phases. Durations are
milliseconds and rates use tokens/second. Optional values mean unknown/inapplicable,
not zero. Nested phase totals need not equal wall time. Executors record meaningful
phases; examples should not assert exact elapsed durations.

## Admission and execution policy

[`MemoryBudget`] concerns weights/residency; [`InferenceStateBudget`] concerns
prompt-plus-generation context. A configured provider matters only on paths that
invoke it. Plain runtime loading does not reserve weight residency, and a bound
state budget must be honored by the loader. Defaults may be unlimited.

A reservation needs explicit release on failure or commit on success, followed
by residency release on unload. State admissions also need release. These are
not automatic RAII guards or proofs of physical RAM limits. [`resource`] provides
runnable admission, rejection, and negotiation examples.

## Implement a loader, executor, or backend

[`ModelLoader`] recognizes a local format and returns an executor. The registry
uses the first matching probe in registration order; its loading error is final,
without fallback to later loaders. A probe is not proof that weights exist. Do
not substitute stubs when a live load fails.

[`InferenceExecutor`] supplies advertised positional I/O, actual tensor validation,
trace phases, and state cleanup where needed. The complete example below implements
both traits and runs success, wrong-dtype, and unknown-format paths.

[`Backend`] supplies allocation and direct kernel operations. Complete inference
is delegated to the executor, not automatically decomposed into backend kernel
calls. [`CpuBackend`] directly supports Noop and U8/F32 Fill; other direct
operations return unsupported errors. Optional graph loading defaults to unsupported.

## Run the examples

```text
cargo test --locked --doc -p uie-core
cargo run --locked -p uie-core --example identity
```

The full example below shares source with the standalone program. All normal
Rust examples execute assertions without external services or weights. The
`compile_fail` block verifies the borrowing boundary.
