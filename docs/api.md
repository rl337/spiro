# Python integration reference

These reference pages are generated from the Python clients by Sphinx autodoc.
Building them imports the modules; it does not start a server, load models, or
make inference requests. The clients use Python's standard library.
File arguments use the standard-library [pathlib.Path](https://docs.python.org/3/library/pathlib.html#pathlib.Path) type.
JSON and framing failures include [json.JSONDecodeError](https://docs.python.org/3/library/json.html#json.JSONDecodeError)
and [struct.error](https://docs.python.org/3/library/struct.html#struct.error).

The primary integration is the [Rust host API](rust-api.md). These helpers are
experimental adapters, not a native Python UIE binding. Read the
[public API policy](public-api.md) and [IPC protocol](ipc-protocol.md) before
choosing an integration. External service adapters call LM Studio/ComfyUI rather
than the UIE runtime. Imports do not require either service to be running.

## Install and import

From the repository root:

```bash
python3 -m venv .venv
source .venv/bin/activate
python -m pip install -e .
```

The distribution is named **`spiro-python`**; its import package is **`spiro`**.
The installed clients have no third-party runtime dependencies. Use a regular
`python -m pip install /path/to/spiro` for a non-editable installation.
The original drawing ships in the same `spiro` package. Install its optional
dependency and run it with:

```bash
python -m pip install -e '.[drawing]'
python -m spiro.spirograph --output output.jpg
```

Importing `spiro.spirograph` does not load Pillow or draw an image; only rendering
needs Pillow. `--help` also works without the extra.

```python
from spiro.uie_client import UIE_PROTOCOL_VERSION, roundtrip
from spiro.lmstudio_client import LmStudioConfig, chat
from spiro.comfy_client import ComfyConfig
```

### Migration from the repository-directory imports

Replace `python.uie_client`, `python.lmstudio_client`, and `python.comfy_client`
with `spiro.uie_client`, `spiro.lmstudio_client`, and `spiro.comfy_client`.
Bare `import uie_client` is also unsupported. Remove custom `PYTHONPATH` or
`sys.path` additions and install the package into the interpreter running your
application, tests, or Sphinx. There are no compatibility aliases under the old
names; clients now have one module identity.

Run `python -m spiro.uie_client --stub llm` from the repository root, or supply
`--repo /path/to/spiro` from elsewhere. Stubs are read from
`<repo>/models/stubs/<name>.stub` and are not bundled in the wheel. `--repo`
defaults to the current working directory. The engine must see the same absolute
model path. `python -m spiro.spiro_via_engine --repo /path/to/spiro` provides the
small connection demo; both module commands accept `--help`.

The legacy `spiro.py` drawing script now lives in `spiro.spirograph` so running
from the checkout does not shadow the installed `spiro` package.

## Unix socket client

Start `cargo run -p uie-serve` before making requests. The
[byte-channel story](stories/020-inference-byte-channel.md) describes framing
and tensor contracts.

```{eval-rst}
.. automodule:: spiro.uie_client
   :members: UIE_PROTOCOL_VERSION, encode_frame, read_frame, roundtrip
```

## LM Studio client

Configure an OpenAI-compatible LM Studio endpoint, then use `chat` for text or
an optional image. Calls require a running server and a loaded model.

```{eval-rst}
.. automodule:: spiro.lmstudio_client
   :members: LmStudioConfig, chat, health_check
```

## ComfyUI client

These helpers load and patch workflows, queue prompts, poll results, and download
images. See the [image generation runbook](runbooks/qwen-image-comfy-lmstudio.md)
for server setup.

```{eval-rst}
.. automodule:: spiro.comfy_client
   :members: ComfyConfig, load_workflow, apply_patches, queue_prompt, wait_outputs, download_image, first_output_image, health_check
```

## Original Spirograph drawing

The reference workload lives alongside the clients in the installed package.
It paints the original six curves into a 2048×2048 RGB image. It is a Python
reference drawing, independent of calls to the Rust engine.

```{eval-rst}
.. automodule:: spiro.spirograph
   :members: spiro, render
```
