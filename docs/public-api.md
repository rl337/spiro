# Public API and compatibility policy

Spiro's primary product API is an **in-process Rust library**. Applications own
their process, storage, and network endpoints; UIE loads and executes models
inside that process. This follows the [host requirements](requirements/in-process-host.md).
The socket protocol is a secondary integration for separate processes.

This page defines the intended support boundary for the current 0.1 development
line. It does not declare a stable 1.0 API. Pin a Git revision or vendored subtree
revision; crates are not all published. Public Rust visibility and a generated
reference entry do not, by themselves, promote an experimental utility.

## Application API

The recommended path is [host composition → load → inspect → infer](rust-api.md).

- **Data:** `uie_core::{DataType, Shape, Tensor, TensorView}`. Own contiguous byte
  buffers with explicit dtype/dimensions; there is no general dynamic-stride API.
- **Execution:** `InferenceRuntime::{new, register_loader, with_loader, backend,
  load_model, create_session, infer}` and its `infer_with_trace` alias.
  `Session::{bind, get, take, allocate}` is a named tensor arena.
- **Results:** `InferOutcome::{outputs, trace}`, `Error`, and `Result<T>`.
  Callers match error variants in Rust; no error-string parsing contract exists.
- **Composition:** `uie_iv::{Injector, Binder, Module, Key, Named}`. Register
  shared providers with `Binder::bind`, intentionally replace an exact key with
  `override_binding`, and resolve with `Injector::get`. UIE-specific convenience
  methods use the same default-qualified entries. Required profile/loader defaults
  remain necessary. Prefer a host-owned module; `OverrideCiModule` supplies
  deterministic test dependencies. Environment-reading entrypoints are application
  bootstrap helpers, not hot-path configuration. Qualifiers currently form the
  closed set `Default`, `Ci`, `Live`, and `Serve`; lookup never falls back to another
  qualifier or implicitly registers a concrete provider under its traits.
- **Embedding interface:** `uie_embeddings::{TextEmbedder, TextEmbedderConfig}`.
  The shipped implementation is `StubTextEmbedder`. It is useful for integration
  tests, **not semantic retrieval**. A live sentence embedding provider is pending.

Public types appearing in these signatures are part of the documented contract
closure: `Backend`, `BackendId`, `Device`, `IoSpec`, `ModelMetadata`,
`InferenceExecutor`, `ModelLoader`, the DI profile/loader-provider traits,
`IvError`, `ExecutionRecorder`, `ExecutionTrace`, `PhaseSpan`, `InferMetrics`,
`ComputeDevice`, and the budget/accelerator traits returned by the injector.
See the [generated Rust reference](rust-api.md#generated-rust-reference) for exact
signatures. This does not promote every item in their containing crates.

## Extension API

Extension authors can implement these contracts; application code normally consumes them.

- `ModelLoader` claims a local path and returns an owned `InferenceExecutor`.
  `ModelLoaderRegistry` uses registration order, with no retry on a claimed load
  failure. `ModelMetadata` is descriptive; it is not a content-based model identity.
- `InferenceExecutor` advertises positional `IoSpec` inputs/outputs, validates
  actual inputs, returns matching outputs, and records execution phases. Shared
  mutable state must be synchronized. `Send + Sync` does not promise independent
  conversations on one instance.
- `Backend` owns allocation and direct operation execution. `CpuBackend` is the
  default reference implementation; an accelerator enum does not prove hardware
  implementation or availability.
- `Module::install`, generic keyed registration, and the typed binder conveniences
  assemble host dependencies. Modules install shared instances eagerly; generic
  lookup does not execute provider factories or apply loader-specific budget wiring.
  Configuration stays on owning providers. No scattered `UIE_*` reads or universal
  settings bag: see [DI requirements](requirements/dependency-injection.md).
- `MemoryBudget` with `MemoryEstimate`/`Reservation`, and `InferenceStateBudget`
  with `ContextRequest`/`StateAdmission`, describe resource admission. Providers
  must implement synchronized accounting. Selecting a bounded provider matters
  only on paths that actually invoke it; plain runtime loading does not reserve
  residency automatically.
- `ExecutionRecorder` records model/backend identity, phases, and metrics;
  `finish` consumes it, emits to the configured sink, and returns an owned trace.
  `TelemetrySink` is an optional process-wide integration; global sink changes
  affect other callers and are not per-request configuration.

## Experimental integrations

These surfaces are documented so users can evaluate them without mistaking them
for a general-purpose, production SDK:

- **IPC v1:** `uie_ipc` wire messages, framing, channels, and `InferenceEngineHost`.
  Intended for trusted local processes; [protocol and lifecycle](ipc-protocol.md).
- **Python socket helpers:** `spiro.uie_client.encode_frame`, `read_frame`,
  `roundtrip`, and `UIE_PROTOCOL_VERSION`. Low-level dictionaries, blocking I/O,
  and a new connection per request; no Python binding to the in-process engine.
  Install the `spiro-python` distribution; see the [import migration guide](api.md#install-and-import).
- **External service adapters:** explicitly listed LM Studio and ComfyUI helpers
  in the [Python reference](api.md). They call those services, not UIE's runtime,
  and do not define a UIE-hosted HTTP/OpenAI API.
- **Browser preview:** `WasmInferenceEngine` has `deviceLabel`, `loadOnnx`, and
  `inferMnistF32`; CPU ONNX and MNIST-shaped inputs only. `webgpu` is rejected.
  See [US-026](stories/026-browser-wasm-inference.md).
- **Graph scaffold:** `InferenceModel`, `ExecutionPlan`, `Graph`, `Op`, `OpKind`,
  `SessionConfig`, `run_model`, and `run_op`. The runtime plan path currently
  accepts only `Noop`; it is separate from loader/executor inference.
- Catalogs, pipelines, benchmark controls, completion-cache plumbing, fake
  providers, test assertions, binaries, and original drawing scripts remain
  specialized/internal or experimental utilities. Their `pub` exports remain
  available; this policy does not remove or rename them.

## Compatibility and change review

API documentation must distinguish **current behavior**, **extension obligations**,
and **planned guarantees**. Before changing a supported signature, field meaning,
tensor layout, error variant, model identity, or state-lifetime rule, update the
relevant requirement/story, source reference, example, and acceptance coverage.
Describe breaking changes and migration in the change description. Pre-1.0 status
permits evolution; it does not justify undocumented changes.

Protocol `PROTOCOL_VERSION = 1` identifies the existing envelope schema. It is not
a promise of SemVer 1.0, enforced negotiation, authentication, or a stable C ABI.
Wire changes need an explicit version/compatibility decision. JSON fields and error
display strings are not substitutes for that review.

## Graduation blockers

These are current gaps to fix with focused regression tests before promising a
stable, broadly validated public SDK. They are not guarantees consumers should
rely on:

1. **Uniform tensor validation:** checked dimension multiplication/allocation,
   consistent empty/scalar shape policy, endian/alignment-safe typed access, and
   an unambiguous empty-text representation. Current typed byte views can panic
   on misalignment; shape arithmetic can overflow.
2. **Uniform execution validation:** runtime-level dtype/shape and output count
   checks. The runtime checks input count only. IPC currently zips outputs with
   specifications and can silently drop unmatched outputs; this is a defect to
   eliminate, not a supported truncation policy.
3. **Clear bounded-state guarantees:** verify enforcement on each loader/host
   path, executor conversation ownership, failed-run traces, cleanup, and deadlines.
   Injector defaults are unlimited and a tensor `Session` is not a model-state guard.
4. **A complete Python SDK:** persistent sessions, explicit deadlines/frame caps,
   typed request/response validation, and structured protocol errors. Existing
   helpers have none of these guarantees.
5. **Live embeddings:** implement and validate the model/tokenizer/pooling identity,
   reference weights, normalization, token truncation, and memory-budget contract.
   Changing stub `max_chars` affects results without changing its fixed model id;
   never use that id/configuration as a production embedding-space identity.

## Documentation checks

Public entries need a purpose, parameters and units, input/output layouts,
ownership/lifecycle, errors and panics, concurrency, side effects, maturity, and a
working example. Source comments are authoritative for exact behavior. Sphinx
and Rustdoc are built together; documented core modules reject missing Rust docs,
Rustdoc rejects warnings, and executable Rust examples run in CI.

Existing execution coverage includes [US-007](stories/007-models-loaders.md),
[US-020](stories/020-inference-byte-channel.md),
[US-033](stories/033-text-embeddings.md), and
[US-034](stories/034-in-process-host.md). This work documents those existing
interfaces; it does not introduce an additional runtime feature.
