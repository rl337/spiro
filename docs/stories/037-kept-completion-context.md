# US-037: Kept GGUF completion context

**Status:** partial (CI ledger and metrics; live GGUF prefix hit when a model path is set)  
**Personas:** Liz, Pete  
**Crate / path:** `crates/uie-core` (`completion_session`), `crates/uie-loader-gguf` (`GgufCompletionSession`), `crates/uie-telemetry`

## User story

**As a** Liz  
**I want** one GGUF completion to keep its llama context across turns of the same session  
**So that** a follow-up prompt reuses the tokens already decoded, and a small machine still has a single context budget.

## In plain terms

1. The first turn admits a context window, builds one llama context, and decodes the whole prompt.
2. A later turn on the same window does not admit again. If the new prompt continues the resident tokens, only the new suffix is prefilled.
3. A prompt that diverges trims the cache back to the shared token prefix and decodes from there. One sequence only.
4. A turn that does not fit the admitted window is rejected. The prompt is not shortened to make it fit, and the existing context stays until the caller closes it.
5. Changing the requested context size drops the old context, releases that admission, and admits a new one.
6. Closing the session, or dropping it, releases the admission once.
7. Metrics record the admitted window, reused prefix tokens, tokens prefilled this turn, and tokens left resident when the context is kept. Accepted draft tokens stay unknown: there is no drafter.

## Related stories

- [US-010](./010-llm-text-completions.md) — one-shot GGUF completion
- [US-023](./023-inference-telemetry.md) — phase clocks these counters sit beside
- [US-027](./027-bounded-inference-state.md) — the admission this session holds
- [US-028](./028-constrained-benchmark-controls.md) — missing counters stay unknown
- [US-038](./038-connection-state-budget.md) — the serve path keeps and releases this context

## Terms used

- [Inference state](../glossary.md#inference-state)
- [Prefix reuse](../glossary.md#prefix-reuse)
- [Infer metrics](../glossary.md#infer-metrics)
- [Token](../glossary.md#token)
- [Session](../glossary.md#session)

## Acceptance notes

- **Today (CI):** `begin_turn` / `commit_cold` / `commit_warm` / `release_held` on `FakeInferenceStateBudget`. One accept across a warm extension, reject without release when the next span exceeds the admitted window, one release on close. `InferMetrics::record_completion_window` fills the window counters and leaves `accepted_draft_tokens` as `None`. Old metrics JSON without those fields still deserializes.
- **Live:** `GgufCompletionSession` keeps the llama context. `live_us_037_kept_gguf_context` (feature `gguf`) checks that a second turn with the same prompt reports a prefix hit. One-shot `complete_*` still drops the context and reports no resident tokens.
- **Bench:** `uie-llm bench` prints cold one-shot prefill against later turns on one kept session. Compare `prefill_ms`. A warm row is not an EligibleWin under US-028.

## Acceptance tests

| Runner | Path | Command |
|--------|------|---------|
| Rust | `crates/uie-acceptance/tests/us_037_kept_context.rs` | `cargo test -p uie-acceptance --test us_037_kept_context` |
| Rust (live) | `crates/uie-acceptance/tests/live_models.rs` | `UIE_ACCEPTANCE_MODE=live cargo test -p uie-acceptance --features gguf --test live_models live_us_037_kept_gguf_context` |

## Observability

- **Events:** `StoryEventLog` (`kept_context_one_admission`, `kept_context_prefix_reuse`, `kept_context_reject_without_release`, `kept_context_release_once`, `kept_context_draft_tokens_unknown`).
- **Metrics:** `admitted_n_ctx`, `reused_prefix_tokens`, `prefill_tokens`, `cached_tokens`. `accepted_draft_tokens` stays `None`.
- **CI test:** `us_037_kept_context.rs`
