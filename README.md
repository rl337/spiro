![Spiro — Universal Inference Engine](docs/_static/spiro-logo.svg)

# spiro → Universal Inference Engine (UIE)

This repository began as a small Python Spirograph generator (`spiro.spirograph`). It is being evolved into a **universal inference engine** written in Rust, with the original drawing retained as a reference workload.

**Mandate:** build a **good inference engine at any scale**. That goal does not
change for edge work — but when we must **compromise**, we favor **edge and
embedded performance** (WASM, Raspberry Pi–class ARM, tight RAM/CPU) over
datacenter-only assumptions. See [`docs/mandate.md`](./docs/mandate.md).

**Documentation:** user stories, [acceptance tests](./docs/acceptance-tests.md), and a glossary live in [`docs/`](./docs/README.md).

The Sphinx site includes a [public API policy](./docs/public-api.md),
[Rust host reference](./docs/rust-api.md), [IPC protocol](./docs/ipc-protocol.md),
and generated [Python integration reference](./docs/api.md).
See [building and publishing documentation](./docs/documentation.md) for local
preview and GitHub Pages setup.

## Current layout

| Path | Role |
|------|------|
| `python/src/spiro/spirograph.py` | Original Spirograph drawing in the Python package |
| `crates/uie-core` | Core engine: tensors, backends, runtime, model traits |
| `crates/uie-spiro` | Rust port of the spiro workload + demo binary |
| `crates/uie-ipc` | Byte-channel protocol + in-process / Unix transports |
| `crates/uie-serve` | Long-running inference on a Unix domain socket |
| `python/src/spiro/uie_client.py` | Minimal Python client for the socket API |
| `crates/uie-loader-gguf` | US-010: GGUF text completions (LM Studio weights) |
| `crates/uie-llm` | CLI: `list-gguf`, `--prompt` completion |
| `Cargo.toml` | Rust workspace root |

## Quick start (Rust demo)

```bash
cargo run -p uie-spiro
```

Writes `output.jpg` (same 2048×2048 artwork as the Python script).

The original drawing and Python clients share the `spiro` package. To run the
Python reference in an activated virtual environment:

```bash
python -m pip install -e '.[drawing]'
python -m spiro.spirograph
```

## Inference byte channel (IPC)

Install the Python clients into an activated virtual environment, then start
the socket engine:

```bash
python3 -m venv .venv
source .venv/bin/activate
python -m pip install -e .
cargo run -p uie-serve
```

In another terminal with that environment activated:

```bash
python3 -m spiro.uie_client --stub llm
```

The distribution is `spiro-python`, imported as `spiro.uie_client` (and
`spiro.comfy_client` / `spiro.lmstudio_client`). Run the client from the repository
root or pass `--repo /path/to/spiro`. See the [installation and migration guide](docs/api.md#install-and-import).

In-process tests use the same framing via `InProcessChannel` (`cargo test -p uie-ipc`). See [US-020](docs/stories/020-inference-byte-channel.md).

## Text completion (LM Studio GGUF)

```bash
./scripts/build-gguf.sh
cp config/model_roots.example.yaml config/model_roots.yaml   # if needed
cargo run -p uie-llm -- list-gguf
cargo run -p uie-llm -- --model "$UIE_GGUF_MODEL" --prompt "Hello"
```

See [US-010](docs/stories/010-llm-text-completions.md).

## Acceptance tests (per user story)

```bash
./scripts/acceptance-ci.sh          # stub mode (CI default)
./scripts/acceptance-live.sh        # real models on your machine
```

Agents and contributors: follow [.cursor/skills/uie-user-stories/SKILL.md](.cursor/skills/uie-user-stories/SKILL.md).

## Architecture (scaffold)

```mermaid
flowchart TB
  subgraph loaders [Model loaders]
    ML[ModelLoader trait]
  end
  subgraph core [uie-core]
    T[Tensor / Shape / DataType]
    RT[InferenceRuntime + Session]
    OP[Op / OpKind graph]
    BM[InferenceModel]
  end
  subgraph backends [Backends]
    CPU[CpuBackend]
    ACC[Future: CUDA / WASM / ...]
  end
  ML --> BM
  BM --> RT
  RT --> CPU
  RT --> ACC
  RT --> T
  CPU --> T
```

### Next steps

1. **Real model loaders** — ONNX / SafeTensors / GGUF implementing `ModelLoader`.
2. **Graph executor** — wire `Session` I/O to `Backend::execute` for each `Op` in `ExecutionPlan`.
3. **Backend plugins** — dynamic registration (`BackendRegistry`) and optional `uie-backend-*` crates (CPU today; **Pi GPU** [US-030](docs/stories/030-pi-gpu-backend.md) and **NPU** [US-031](docs/stories/031-npu-backend.md) when hardware is available).
4. **Python bridge** — optional PyO3 crate wrapping `uie-core` so `spiro.spirograph` can call the Rust runtime.
