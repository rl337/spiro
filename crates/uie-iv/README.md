# UIE dependency injection

`uie-iv` **assembles configured services**; `uie-core` **loads models and executes
inference**. Build an injector once at the host application's composition root,
then pass resolved dependencies to application code. Inference paths do not
choose CI/live modes or read environment variables.

The supported composition API is [`Module`] → [`Binder`] → [`Injector`]. Register
shared instances under an exact Rust service type and a [`Named`] qualifier using
[`Key<T>`](Key). Resolve them with [`Injector::get`]. The UIE-specific convenience
methods use the same registry's default keys. These are pre-1.0 APIs, with no
stable ABI promise or automatic constructor injection.

## Start with an explicit graph

[`uie::OverrideCiModule`] supplies the required profile and loader-set bindings
and an explicit deterministic embedder. No network, weights, or environment
mutation is needed:

```rust
use uie_iv::{Injector, uie::OverrideCiModule};

let injector = Injector::from_modules(&[&OverrideCiModule])?;
assert_eq!(injector.acceptance_profile().id(), "ci");
assert!(!injector.acceptance_profile().run_live_integration());
assert_eq!(injector.loaders()[0].format_id(), "stub");
assert_eq!(injector.text_embedder().model_id(), "uie-stub-text-embed-v1");
# Ok::<(), uie_iv::IvError>(())
```

The embedder is a test double, not a semantic sentence model. A live loader
profile does not automatically select a live embedder.

## Required bindings and optional defaults

[`Injector::from_binder`] consumes the binder. `acceptance_profile` and
`loader_set` are required; construction reports the first missing slot as
[`IvError::Unbound`], not an aggregate of every missing provider:

```rust
use std::sync::Arc;
use uie_iv::{Binder, Injector, IvError, uie::CiAcceptanceProfile};

assert!(matches!(Injector::from_binder(Binder::default()),
    Err(IvError::Unbound("acceptance_profile"))));
let mut binder = Binder::default();
binder.bind_acceptance_profile(Arc::new(CiAcceptanceProfile))?;
assert!(matches!(Injector::from_binder(binder),
    Err(IvError::Unbound("loader_set"))));
# Ok::<(), IvError>(())
```

Unbound optional **default-qualified** providers default to:

- `UnlimitedMemoryBudget`: no imposed weight-residency bound.
- `UnlimitedInferenceStateBudget`: no imposed context bound.
- An empty fake accelerator probe: no accelerator advertised.
- `StubTextEmbedder`: deterministic integration fixtures only.

A named binding never satisfies a required default or supplies a missing named
provider through fallback. A successfully constructed graph is not proof of bounded memory, live-model
availability, GPU support, or server readiness. Provider constructors may do
work; the injector itself installs and resolves providers without loading models.

## Bind once, override deliberately

`bind_*` methods reject duplicates and preserve the previous binding.
`override_*` methods intentionally replace one slot without compatibility checks
or resets of other providers. Use the fallible binder when conflicts need to
propagate to the caller:

```rust
use std::sync::Arc;
use uie_iv::{Binder, Injector, IvError};
use uie_iv::uie::{CiAcceptanceProfile, LiveAcceptanceProfile, StubOnlyLoaderSet};

let mut binder = Binder::default();
binder.bind_acceptance_profile(Arc::new(CiAcceptanceProfile))?;
let conflict = binder.bind_acceptance_profile(Arc::new(LiveAcceptanceProfile));
assert!(matches!(conflict, Err(IvError::Duplicate("acceptance_profile"))));
binder.bind_loader_set(Arc::new(StubOnlyLoaderSet))?;
let injector = Injector::from_binder(binder)?;
assert_eq!(injector.acceptance_profile().id(), "ci");
# Ok::<(), IvError>(())
```

[`Module::install`] has no error return. Built-in environment modules currently
discard duplicate-binding errors and continue installing other slots: prior
bindings win in occupied slots and empty slots are filled. Installation is not
transactional. This limitation is not a recommended conflict-detection policy.
Custom modules must visibly handle failed binding or use intentional overrides.
Validate fallible providers before constructing the module and propagate their
construction errors from host bootstrap. A fallible install method would require
a separate compatibility decision.

## Named providers and exact service types

[`Binder::bind`] registers an `Arc<T>` under `Key<T>`. The qualifiers currently
available are `Default`, `Ci`, `Live`, and `Serve`; arbitrary string qualifiers
are not implemented. Names are labels, not automatic environment/profile choices.
The type and name must both match: registering a concrete implementation does
not also register every trait it implements. Declare a trait-object key when
registering an implementation as that interface.

This example selects two independently named budget providers. It also checks
duplicates, exact-key replacement, missing-name errors, and interoperability
between the default convenience methods and generic resolution:

```rust
use std::sync::Arc;
use uie_core::{FakeMemoryBudget, MemoryBudget};
use uie_iv::{Binder, Injector, IvError, Key, Module, Named, uie::OverrideCiModule};

let ci = Key::<dyn MemoryBudget>::named(Named::Ci);
let live = Key::<dyn MemoryBudget>::named(Named::Live);
let mut binder = Binder::default();
OverrideCiModule.install(&mut binder); // Supply required default bindings.
let default: Arc<dyn MemoryBudget> = FakeMemoryBudget::with_capacity(1024);
let ci_provider: Arc<dyn MemoryBudget> = FakeMemoryBudget::with_capacity(64);
binder.bind_memory_budget(Arc::clone(&default))?;
binder.bind(ci, Arc::clone(&ci_provider))?;
binder.bind(live, FakeMemoryBudget::with_capacity(256))?;
assert!(matches!(binder.bind(ci, FakeMemoryBudget::with_capacity(128)),
    Err(IvError::DuplicateKey { name: Named::Ci, .. })));
binder.override_binding(live, FakeMemoryBudget::with_capacity(512));

let injector = Injector::from_binder(binder)?;
assert_eq!(injector.get(ci)?.capacity_bytes(), Some(64));
assert_eq!(injector.get(live)?.capacity_bytes(), Some(512));
assert!(Arc::ptr_eq(&injector.get(ci)?, &ci_provider)); // Live override left Ci alone.
assert!(Arc::ptr_eq(&injector.memory_budget(), &default)); // Default is unchanged.
assert!(matches!(injector.get(Key::<dyn MemoryBudget>::named(Named::Serve)),
    Err(IvError::UnboundKey { name: Named::Serve, .. })));
let generic_default = injector.get(Key::<dyn MemoryBudget>::DEFAULT)?;
assert!(Arc::ptr_eq(&injector.memory_budget(), &generic_default));
# Ok::<(), IvError>(())
```

Custom service types also work; they need not be one of the built-in UIE traits:

```rust
use std::sync::Arc;
use uie_iv::{Binder, Injector, Key, Module, Named, uie::OverrideCiModule};
let mut binder = Binder::default();
OverrideCiModule.install(&mut binder);
let label = Key::<String>::named(Named::Serve);
binder.bind(label, Arc::new(String::from("example service")))?;
let injector = Injector::from_binder(binder)?;
assert_eq!(injector.get(label)?.as_str(), "example service");
# Ok::<(), uie_iv::IvError>(())
```

Bindings require `Send + Sync + 'static` services. Resolution returns another
shared `Arc`, not a new service or a borrowed reference tied to the injector.
Composition freezes the registry; later overrides must happen before building
an injector. Clone handles share the completed registry and provider instances.
Service state can still change through its own synchronization/interior mutability;
freezing the binding map does not freeze the provider's internal state.
The container does not infer constructors, inject fields, or provide request scopes.
The six built-in default services retain `Unbound`/`Duplicate` errors; other exact
keys use `UnboundKey`/`DuplicateKey` with the service type and qualifier.

Generic resolution returns the registered service itself. Resolving a named
`ModelLoaderSet` does not create or budget its loaders automatically.
`Injector::loaders()` creates the default set's loaders and stamps the default
inference-state budget; host composition owns the wiring for named services.

## Configuration owned by a provider

A module owns the values its provider needs. Do not introduce a catch-all settings
bag or read environment variables at inference call sites. This module replaces
only the memory provider after a baseline graph:

```rust
use uie_core::FakeMemoryBudget;
use uie_iv::{Binder, Injector, Module, uie::OverrideCiModule};

struct TestMemoryModule { capacity_bytes: u64 }
impl Module for TestMemoryModule {
    fn install(&self, binder: &mut Binder) {
        binder.override_memory_budget(FakeMemoryBudget::with_capacity(self.capacity_bytes));
    }
}
let memory = TestMemoryModule { capacity_bytes: 4096 };
let injector = Injector::from_modules(&[&OverrideCiModule, &memory])?;
assert_eq!(injector.memory_budget().capacity_bytes(), Some(4096));
assert_eq!(injector.acceptance_profile().id(), "ci");
# Ok::<(), uie_iv::IvError>(())
```

The fake is deterministic accounting, not an OS/cgroup probe. A binding does not
enforce a budget on every execution path: plain runtime loading does not reserve
weight residency. [`Injector::loaders`] stamps the injected context budget onto
loaders; implementations must actually honor it.

## Installation order and shared ownership

Modules run synchronously in slice order. Later overrides win only for the slots
they replace. A live override replaces profile/loaders but retains the previous
embedder:

```rust
use std::sync::Arc;
use uie_iv::{Injector, uie::{OverrideCiModule, OverrideLiveModule}};

let injector = Injector::from_modules(&[&OverrideCiModule, &OverrideLiveModule])?;
assert_eq!(injector.acceptance_profile().id(), "live");
assert_eq!(injector.text_embedder().model_id(), "uie-stub-text-embed-v1");
let clone = injector.clone();
assert!(Arc::ptr_eq(&injector.text_embedder(), &clone.text_embedder()));
assert!(Arc::ptr_eq(&injector.memory_budget(), &clone.memory_budget()));
# Ok::<(), uie_iv::IvError>(())
```

Cloning an injector shares providers through `Arc`; it does not isolate budgets,
create an embedder, or reload models. Each `loaders()` call asks the shared factory
for a fresh vector. Built-in factories construct new loader objects; custom
factories can share internal state. A fresh vector is not an isolation guarantee.
`Send + Sync` requires synchronization, not concurrent execution or independent
model conversations. The injector creates no global singleton; the host owns it.

## Environment bootstrap and Cargo features

Use [`acceptance_injector`] / [`uie::AcceptanceEnvModule`] for acceptance bootstrap
and [`serve_injector`] / [`uie::ServeEnvModule`] for daemon bootstrap. These modules
read environment when installed:

- `UIE_ACCEPTANCE_MODE`: `live`, `real`, or `local` selects live; otherwise CI.
- `UIE_SERVE_PROFILE`: `live` or `all` selects live loaders; otherwise stub-only.
- Matching is case-insensitive; unknown/missing/non-Unicode values use CI/stubs.
- The serve module binds a CI acceptance profile independently of acceptance env.
- Both modules fill unoccupied optional slots with unlimited budgets, an empty
  accelerator probe, and a stub embedder.

`LiveLoaderSet` starts with a stub loader. The `live-onnx`, `gguf`, and
`safetensors` features add their respective loaders in that order. Without those
features, the live chain is still stub-only. Profile identity is not a readiness
or capability check. Features do not provide weights or a live sentence embedder.

## Run the examples

```text
cargo test --locked --doc -p uie-iv
cargo run --locked -p uie-iv --example compose
cargo run --locked -p uie-iv --example named_bindings
```

The complete composition example below is included from its runnable Cargo source,
so the Rustdoc test and standalone program exercise the same code. It bridges DI
to inference, checks named outputs and trace phases, and releases executor state.

This is a **repository checkout example**: `CARGO_MANIFEST_DIR` locates the
checkout's `models/stubs/llm.stub` fixture. A downstream application must supply
its own configured model path rather than copy that repository-relative lookup.
The example is not evidence that model fixtures ship in a published package.
It stores the inference `Result`, releases model state, and only then uses `?`,
so ordinary inference errors do not skip cleanup. This is not a panic-safe guard.

The second complete example defines a custom formatting trait, binds default/CI/live
implementations in a module, overrides only the live key, and checks exact lookup
and `Arc` sharing. It runs without model fixtures. The `Binder::bind`,
`Binder::override_binding`, `Key::named`, and `Injector::get` symbol pages also
provide smaller focused executable examples.
