# US-038: Connection-scoped state budget

**Status:** partial (CI bind + release; GGUF executor uses the stamped budget when a model is loaded)  
**Personas:** Pete, Liz  
**Crate / path:** `crates/uie-iv` (`Injector::loaders`), `crates/uie-loader-gguf`, `crates/uie-ipc`, `crates/uie-serve`

## User story

**As a** Pete  
**I want** the serve path to use the injected inference-state budget, and to drop that context when the client disconnects  
**So that** a follow-up on the same connection reuses one admission, and the next client does not inherit it.

## In plain terms

1. The composition root stamps the injector's inference-state budget onto each loader when it materializes loaders. GGUF keeps that budget on the executor. Other loaders ignore it.
2. Calls on the same cached executor share one kept completion context until something releases it.
3. A Unix connection releases every cached executor's inference state when the client disconnects, including on a decode or write error.
4. An in-process channel releases that state when the channel is dropped, not after each round-trip.
5. A loader built without the injector still defaults to an unlimited state budget.

## Related stories

- [US-020](./020-inference-byte-channel.md) — the byte channel this session rides
- [US-024](./024-dependency-injection.md) — the budget is bound in a module, not read at the call site
- [US-027](./027-bounded-inference-state.md) — what the budget admits
- [US-034](./034-in-process-host.md) — in-process channel is the session boundary
- [US-037](./037-kept-completion-context.md) — the context being released

## Terms used

- [Inference state](../glossary.md#inference-state)
- [Byte channel](../glossary.md#byte-channel)
- [In-process host](../glossary.md#in-process-host)
- [Composition root (uie-iv)](../glossary.md#composition-root-uie-iv)

## Acceptance notes

- **Today (CI):** `Injector::loaders` stamps a fake state budget (`fake_state`) onto a probe loader. Two in-process round-trips then dropping the channel release once. A Unix connection that handles one infer and then disconnects also releases once.
- **Live:** `GgufLlmExecutor` turns use that stamped budget and `GgufCompletionSession`'s keep path. `uie-serve` builds the host from `inj.loaders()`, so the serve process gets the same stamp.
- **Bench:** the same `uie-llm bench` runs the prompt through the connection executor, then calls `release_inference_state`. The next turn must report `reused_prefix_tokens` of 0 (`release_resets_prefix`).

## Acceptance tests

| Runner | Path | Command |
|--------|------|---------|
| Rust | `crates/uie-acceptance/tests/us_038_connection_state.rs` | `cargo test -p uie-acceptance --test us_038_connection_state` |

## Observability

- **Events:** `StoryEventLog` (`state_budget_bound_on_loader`, `connection_releases_kept_state`).
- **CI test:** `us_038_connection_state.rs`
