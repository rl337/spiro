# Rust API: dependency injection and model execution

Rustdoc is the primary reference for the Rust application and extension APIs.
The crate guides explain the complete workflows; symbol pages specify parameters,
ownership, errors, panics, lifecycle, and implementation obligations. Sphinx
provides the cross-language entrypoint and [public API policy](public-api.md).

## Generated Rust reference

```{raw} html
<ul>
  <li><a href="rust/uie_iv/index.html"><strong>Dependency injection:</strong> uie-iv guide and API</a> — compose services, own configuration, bind and override providers.</li>
  <li><a href="rust/uie_core/index.html"><strong>Model execution:</strong> uie-core guide and API</a> — implement loaders/executors, construct tensors, run sessions, inspect outputs and traces.</li>
  <li><a href="rust/uie_embeddings/index.html">uie-embeddings</a> — string interface and deterministic CI stub.</li>
  <li><a href="rust/uie_telemetry/index.html">uie-telemetry</a> — recorders, phases, metrics, and sinks.</li>
  <li><a href="rust/uie_ipc/index.html">uie-ipc</a> — experimental local transport.</li>
  <li><a href="rust/uie_stub_models/index.html">uie-stub-models</a> — deterministic integration fixtures.</li>
</ul>
```

Use `DOCS_PYTHON=.venv-docs/bin/python bash scripts/build-docs.sh` to build the
combined site. A Sphinx-only build does not refresh these Rust pages.

## Dependency injection learning path

The `uie-iv` crate guide covers an explicit CI graph, required bindings/defaults,
named-key registration and lookup, duplicate detection, custom modules, isolated
overrides, shared ownership, environment bootstrap, and optional features. Worked
examples cover both inference composition and custom named services.

```{raw} html
<p>Reference: <a href="rust/uie_iv/binder/struct.Binder.html">Binder</a> ·
<a href="rust/uie_iv/module/trait.Module.html">Module</a> ·
<a href="rust/uie_iv/injector/struct.Injector.html">Injector</a> ·
<a href="rust/uie_iv/key/struct.Key.html">Key</a> ·
<a href="rust/uie_iv/key/enum.Named.html">qualifiers</a> ·
<a href="rust/uie_iv/error/enum.IvError.html">composition errors</a>.</p>
```

DI supports exact typed/named bindings through `Key<T>`, `Binder::bind`, and
`Injector::get`. Existing UIE convenience methods resolve the same registry's
default bindings. The guide explains missing/duplicate keys, available qualifiers,
shared ownership, and the currently infallible module-install signature.

## Model execution learning path

The `uie-core` guide covers positional model I/O versus named session storage,
tensor ownership/layouts, compiler-enforced lifetimes, model-state cleanup,
errors/traces, resource admission, and complete custom loader/executor execution.

```{raw} html
<p>Reference: <a href="rust/uie_core/runtime/struct.InferenceRuntime.html">InferenceRuntime</a> ·
<a href="rust/uie_core/runtime/struct.Session.html">Session</a> ·
<a href="rust/uie_core/model/trait.ModelLoader.html">ModelLoader</a> ·
<a href="rust/uie_core/model/trait.InferenceExecutor.html">InferenceExecutor</a> ·
<a href="rust/uie_core/tensor/struct.Tensor.html">Tensor</a> ·
<a href="rust/uie_core/resource/index.html">resource contracts</a>.</p>
```

The two frameworks remain separate: DI assembles providers; core loads/executes
models without depending on DI. Examples do not imply stronger validation,
state isolation, live-model availability, or memory guarantees than implemented.

## Executable documentation

Rustdoc tests run Rust fenced examples and their assertions. `compile_fail`
examples check that invalid borrowing does not compile. The main composition and
identity examples share source with standalone Cargo programs:

```bash
cargo test --locked --doc -p uie-core -p uie-iv
cargo run --locked -p uie-core --example identity
cargo run --locked -p uie-iv --example compose
cargo run --locked -p uie-iv --example named_bindings
```

All examples use default features and require no downloaded weights or external
services. The composition example uses a fixture bundled in this repository.
Doctest warnings are denied in both crates. Missing docs are denied throughout
`uie-iv` and the documented execution modules; strict Rustdoc/link checks run
in the combined documentation workflow. See the [build guide](documentation.md).
