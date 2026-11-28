# US-0NN: Title

**Status:** planned  
**Personas:** Liz  
**Crate / path:** `crates/...`

## User story

**As a** Liz (example)  
**I want** …  
**So that** …

## In plain terms

1. …
2. …

## Related stories

- [US-…](./…)

## Terms used

- [Term](../glossary.md#anchor)

## Acceptance notes

- …

## Acceptance tests

| Runner | Path | Command |
|--------|------|---------|
| Rust | `crates/uie-acceptance/tests/us_0NN_slug.rs` | `cargo test -p uie-acceptance --test us_0NN_slug` |
| Python | `python/acceptance/test_us_0NN_slug.py` | `python3 -m unittest discover -s python/acceptance -p test_us_0NN_slug.py -v` |

**Observability:** document which trace phases or `StoryEventLog` events this test asserts (required for CI).