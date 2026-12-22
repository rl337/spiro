# US-025: Bounded model admission and residency

**Status:** partial (CI fake budget + host admission; live cgroup provider later)  
**Personas:** Jack, Liz  
**Crate / path:** `crates/uie-ipc` (host cache), `crates/uie-iv` (budget provider), loaders metadata  
**Inspiration:** EDGE-MEM-01 in [`docs/inspiration/trouble-edge-inference-2026-11-24.md`](../inspiration/trouble-edge-inference-2026-11-24.md)

## User story

**As a** Jack  
**I want** a model and its request state admitted only within a configured [memory budget](../glossary.md#memory-budget)  
**So that** one inference load cannot OOM the service or neighbouring container workloads.

## In plain terms

1. An injected **budget provider** (cgroup-backed live; fake in CI) exposes remaining capacity and peak usage.
2. Before load, the host **estimates** weights + workspace (+ unknown confidence) and **reserves** capacity.
3. If the next model would exceed the budget, the host **rejects / defers**, or **evicts an idle** cached executor per policy — never an in-use one.
4. Failed loads release reservations; concurrent admissions cannot double-spend the same bytes.
5. Telemetry / story events record model id, estimate, budget source, decision, and peak when known.

## Related stories

- [US-007](./007-models-loaders.md) — loaders / cache surface
- [US-020](./020-inference-byte-channel.md) — `InferenceEngineHost` residency
- [US-021](./021-model-registry-scan.md) — discovering candidates to load
- [US-024](./024-dependency-injection.md) — inject budget provider
- [US-027](./027-bounded-inference-state.md) — per-session state after admission
- [US-028](./028-constrained-benchmark-controls.md) — measure peak under cap

## Terms used

- [Memory budget](../glossary.md#memory-budget)
- [Model loader](../glossary.md#model-loader)
- [Inference executor](../glossary.md#inference-executor)
- [Composition root](../glossary.md#composition-root)

## Acceptance notes

- **Today (CI):** `FakeMemoryBudget` + `InferenceEngineHost::with_budget` — reserve/commit, hard reject when over capacity (no eviction), idle eviction then admit, failed load releases reservation. Events via `AdmissionEvent` + `StoryEventLog`.
- **DI:** `uie-iv` binds `UnlimitedMemoryBudget` by default; tests override with `OverrideFakeMemoryBudgetModule` / direct `with_budget`.
- **Live (future):** Linux cgroup v2 `memory.max` / `current` / `peak` / `events` in a bounded container; no OOM kill under the controlled workload. Report process RSS separately from cgroup usage.

## Acceptance tests

| Runner | Path | Command |
|--------|------|---------|
| Rust | `crates/uie-acceptance/tests/us_025_bounded_admission.rs` | `cargo test -p uie-acceptance --test us_025_bounded_admission` |

## Observability

- **Events:** `StoryEventLog` (`admission_contract_*`) plus `FakeMemoryBudget::take_events` (`Reserve` / `Reject` / `Commit` / `Release` / `ReleaseResidency`).
- **CI test:** `us_025_bounded_admission.rs`


## Pending research (not shipped)

[TR-20261222-TIERED-WEIGHTS](../inspiration/trouble-tiered-weight-residency-2026-12-22.md) proposes acceptance for loader-backed tiered weight residency and a shared weight/state/staging budget. Current fake-budget tests do not validate streamed weights; no new executable assertions or implementation are included in this research change.
