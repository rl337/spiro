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

## Unix socket client

Start `cargo run -p uie-serve` before making requests. The
[byte-channel story](stories/020-inference-byte-channel.md) describes framing
and tensor contracts.

```{eval-rst}
.. automodule:: python.uie_client
   :members: UIE_PROTOCOL_VERSION, encode_frame, read_frame, roundtrip
```

## LM Studio client

Configure an OpenAI-compatible LM Studio endpoint, then use `chat` for text or
an optional image. Calls require a running server and a loaded model.

```{eval-rst}
.. automodule:: python.lmstudio_client
   :members: LmStudioConfig, chat, health_check
```

## ComfyUI client

These helpers load and patch workflows, queue prompts, poll results, and download
images. See the [image generation runbook](runbooks/qwen-image-comfy-lmstudio.md)
for server setup.

```{eval-rst}
.. automodule:: python.comfy_client
   :members: ComfyConfig, load_workflow, apply_patches, queue_prompt, wait_outputs, download_image, first_output_image, health_check
```
