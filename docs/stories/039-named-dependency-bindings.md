# US-039: Named dependency bindings

**Status:** shipped\
**Personas:** Jack, Pete\
**Crate / path:** `crates/uie-iv`

## User story

**As a** Jack\
**I want** to bind and resolve multiple implementations of the same service by name\
**So that** one host can explicitly choose between providers without rebuilding its dependency graph.

## In plain terms

1. A module registers a shared provider under a typed `Key` and a `Named` qualifier.
2. Different names and different service types are independent bindings.
3. Binding the same key twice fails and preserves the first provider. An explicit override replaces only that key.
4. Resolution returns the registered shared provider or an error identifying the missing type and name.
5. Existing typed methods use the default key. Required default bindings and optional defaults retain their existing behavior.
6. Cloned injectors share providers. Names do not change profiles or select an environment automatically.

## Related stories

- [US-024](./024-dependency-injection.md) — module composition and overrides
- [US-035](./035-host-stub-bindings.md) — explicit host providers

## Terms used

- [Composition root](../glossary.md#composition-root)
- [Named binding](../glossary.md#named-binding)

## Acceptance notes

The acceptance tests exercise names through modules, duplicate and missing-key errors, default-method interoperability, and shared ownership. No weights or network are needed.

The Rustdoc guide and the `Key::named`, `Binder::bind`, `Binder::override_binding`,
and `Injector::get` symbol pages include executable examples of these contracts.
Run `cargo test --doc -p uie-iv`. The complete custom-service example also runs
with `cargo run -p uie-iv --example named_bindings` and is included directly in
the crate's Rustdoc, so the displayed program and tested source stay together.

## Acceptance tests

| Runner | Path | Command |
|--------|------|---------|
| Rust | `crates/uie-acceptance/tests/us_039_named_bindings.rs` | `cargo test -p uie-acceptance --test us_039_named_bindings` |

## Observability

Tests assert `StoryEventLog` events for named resolution, isolated overrides, default compatibility, and missing-provider rejection.
