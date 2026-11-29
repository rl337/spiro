# Local-file browser chat (US-026)

The static app loads a **user-selected, compatible GGUF chat model** directly through the
browser File API into `@wllama/wllama@4.0.0`. Model bytes are not uploaded or
fetched from a server. Messages stay in the page. This remains a llama.cpp WASM
executor alongside Spiro's separate Rust ONNX/WASM path.

## Compatible models

The picker is not tied to a model family or parameter count. It accepts one
GGUF file and passes it directly to the bundled runtime. Supported architectures,
quantization formats, chat templates, and available browser/WASM memory determine
whether a model can load and chat. A `.gguf` extension or valid header alone is
not a compatibility guarantee. Embedding-only models and vision projector files
are not chat models; split-file selection is not exposed by this picker.

Qwen3 0.6B Q8_0 is a tested example, not a requirement. The opt-in live acceptance
suite below deliberately uses that known fixture; the application has no Qwen
architecture, filename, or model-size allowlist. The page displays the loaded
model's metadata name, falling back to the chosen filename.

Qwen3-VL-2B-Instruct Q4_K_M has also been checked manually for text chat.
Choose the main model GGUF, rather than its separate `mmproj` projector file.
This interface accepts text messages; it does not expose image input.

## Use the hosted page

The documentation build places this app at `/spiro/browser-chat/` on the same
Pages site as the docs. Open **browser chat** from the documentation home page,
choose the local `.gguf`, and click **Load model**. Wait for **Ready on CPU**,
then type a message and click **Send**.

The displayed thread count is reported by the runtime after loading. Ordinary
static hosting uses one CPU thread. A cross-origin-isolated page can use four;
the app does not depend on those headers being available. Chromium is the
validated browser. No arbitrary-browser compatibility promise is made.

**New conversation** clears dialogue while retaining the model. **Unload model**
disposes the runtime and permits another file selection. Failed loads dispose
the partial runtime before a fresh attempt. Reloading forgets the selection and
conversation. No local model or transcript is intentionally persisted by this app.

After the runtime and model load, chat and New conversation work offline in the
same open tab. Reloading or loading another model can need application assets
again. This is not a `file:///` or installable-PWA distribution.

## Developer preview and static build

Node.js 22/npm are build/development tools, not reader requirements:

```bash
cd web/qwen
npm ci
npm start
# Open http://127.0.0.1:18766
```

The preview builds and serves the **same allowlisted artifact** used by Pages.
It has no model path configuration, `/model.gguf` route, upload endpoint, or
inference endpoint. Select the model through the page.

```bash
npm run build
# Serve dist/ with any ordinary static HTTP server.
```

`build.mjs` copies the app, pinned self-contained runtime JS (including worker
code), WASM, and the upstream license into `dist/`, with a SHA-256 manifest.
It never copies test code, other dependencies, or GGUFs. The combined docs build
stages the same output into `docs/_build/html/browser-chat/`.

To exercise isolated hosting, set `QWEN_CROSS_ORIGIN_ISOLATION=1` on the preview
server. `QWEN_BASE_PATH=/spiro/browser-chat/` tests a nested project-site path.
Neither option is required by readers.

## Validation

```bash
npm run test:unit
npx playwright install chromium
npm test
```

Without `SPIRO_QWEN_MODEL`, Playwright runs picker/error UI checks without weights
and explicitly skips the live-model cases. From the repo root, run the full
opt-in real-model suite with:

```bash
SPIRO_QWEN_MODEL=/absolute/path/to/Qwen3-0.6B-Q8_0.gguf ./scripts/browser-qwen-ci.sh
```

That path is read only by the test runner, which selects the file through the
browser picker. It is not passed to the static server. Two browser projects
test plain nested static hosting and isolated hosting. They capture actual
thread mode, model SHA-256, messages, errors, requests and lifecycle events.
Checks cover corrupt-load recovery, offline dependent turns, cleared reset
history, unload, and absence of HTTP model requests, uploads or external assets.

The demo rejects requests over 15 messages or 1024 UTF-8 bytes of serialized
history, preserves previous history on rejection, and asks for a new conversation.
It replays message history with `cache_prompt: false`; conversation continuity
does not imply persistent KV-cache reuse. WebGPU is explicitly unsupported.
