# US-026: Browser WASM inference and local-file chat

**Status:** shipped  
**Personas:** Pete, Liz  
**Crate / path:** `crates/uie-wasm`, `web/mnist/`, `web/qwen/`

## User story

**As a** Pete  
**I want** CPU inference in Chromium, with a hosted chat page that reads a model I choose locally
**So that** I can run the tiny ONNX classifier or chat with a compatible local GGUF model without uploading my model or running an inference server.

## Use browser chat

<a href="../browser-chat/index.html">Open browser chat</a>, choose a compatible local GGUF chat model, and click
**Load model**. After **Ready on CPU**, enter a message and click **Send**.
Readers do not install Node.js or start a local server. The page downloads its
application/runtime assets; the selected model and messages stay in the browser.

The picker does not restrict model family or parameter count. The bundled runtime
must support the model architecture, quantization, and chat template, and the
model must fit in available browser memory. The current picker handles a single
GGUF file. [Qwen3 0.6B Q8_0](https://huggingface.co/Qwen/Qwen3-0.6B-GGUF) is the
live-tested example, not a required model. The loaded model's name appears on the page.
Qwen3-VL-2B-Instruct Q4_K_M has also been checked manually for text chat using
the main model GGUF. Image input and separate `mmproj` files are not exposed by this interface.

The page displays the runtime's actual thread count. Ordinary static hosting
uses one thread, including the nested GitHub Pages path. Cross-origin-isolated
hosting can use four. Chromium is validated; other browsers may have different
WASM capabilities. The model is selected again after reloading.

**New conversation** clears the transcript/history and retains the model.
**Unload model** disposes the runtime before another file can be selected.
Invalid or failed loads are cleaned up before retrying. Chat and New conversation
work offline after the application/model load in the same open tab.

## In plain terms

1. `OnnxModel::from_bytes` shares an ONNX memory loader between native and WASM.
2. `uie-wasm` exposes CPU `WasmInferenceEngine` through wasm-bindgen. The MNIST
   page fetches its tiny vendored model and digit-one fixture, runs inference,
   and checks the result/device and measured CPU phase.
3. The separate GGUF chat executor uses the pinned `@wllama/wllama@4.0.0` runtime.
   It is not the native Rust GGUF loader compiled to WASM.
4. The browser File API supplies `File`/`Blob` directly to `loadModel([file])`.
   There is no model URL, upload, or server-side model path in the app.
5. A static build contains only the page, app JS, pinned runtime JS/WASM,
   branding, license and integrity manifest. The documentation build stages it
   under `browser-chat/`. Developer preview serves this same artifact.
6. Chat replays explicit message history with `cache_prompt: false`. The guard
   rejects requests above 15 messages or 1024 UTF-8 bytes of serialized history;
   rejected requests preserve history. This is not automatic context truncation
   or a claim of persistent KV-cache reuse.
7. `webgpu` is explicitly rejected. CPU thread fallback is deliberate and
   reported after load, rather than mislabeling available hardware.

## Related stories

- [US-003](003-backends-cpu.md) — CPU backend
- [US-009](009-onnx-mnist.md) — native ONNX classifier
- [US-023](023-inference-telemetry.md) — execution phases

## Acceptance notes

- Existing native ONNX tests and the small MNIST Chromium gate stay independent.
- Node contract tests exercise the local-File boundary, invalid input, busy
  operations, disposal and static artifact integrity. They use a fake runtime
  and do not establish model capability.
- Weight-free browser checks exercise picker state/errors on both hosting modes.
- The opt-in local-file Qwen test runs actual inference from the built static
  app with and without isolation headers, including `/spiro/browser-chat/`.
- Live evidence contains model SHA-256, browser version, requested and observed
  threads, messages, timing, request log and lifecycle events. It checks failed
  load recovery, offline dependent replies, cleared reset request history and
  no recalled code, then unload. No model request, upload, or external asset
  request is allowed; browser-local blob worker URLs are not HTTP uploads.
- See [developer build and validation](https://github.com/rl337/spiro/blob/main/web/qwen/README.md) in the source
  repository for commands. The live suite requires a local GGUF; CI does not
  download or publish weights.

## Acceptance tests

| Runner | Path | Command |
|--------|------|---------|
| Rust | `crates/uie-wasm/src/engine.rs` (`native_tests`) | `cargo test -p uie-wasm` |
| Rust | `crates/uie-acceptance/tests/us_026_browser_wasm.rs` | `cargo test -p uie-acceptance --test us_026_browser_wasm` |
| Node | `web/qwen/engine.test.mjs` | `cd web/qwen && npm run test:unit` |
| Chromium | `web/qwen/qwen.spec.mjs` (picker, no weights) | `cd web/qwen && npm test` |
| Chromium (live) | `web/qwen/qwen.spec.mjs` | `./scripts/browser-qwen-ci.sh` |
| Chromium | `web/mnist/mnist.spec.mjs` | `./scripts/wasm-mnist-ci.sh` |

## Observability

- ONNX phases: `onnx_validate_inputs` / `onnx_tract_run`; MNIST digit, device,
  and positive `cpu_time_ms` remain checked.
- `StoryEventLog`: core WASM/MNIST packaging plus static chat packaging.
- Live chat lifecycle: `failed_load_disposed`, `local_file_loaded`,
  `observed_single_thread` or `observed_multithread`, `offline_followups`,
  `reset_cleared_history`, `model_unloaded` in attached evidence.
