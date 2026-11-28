"""LM Studio OpenAI-compatible chat (text + optional vision image)."""

from __future__ import annotations

import base64
import json
import mimetypes
import urllib.request
from dataclasses import dataclass
from pathlib import Path
from typing import Any


@dataclass(frozen=True)
class LmStudioConfig:
    """Immutable endpoint configuration for the experimental LM Studio adapter.

    Args:
        base_url: OpenAI-compatible API root including ``/v1``. Default:
            ``http://127.0.0.1:1234/v1``. No credentials or URL validation are added.
        model: Optional server model id. ``None`` omits it from requests, leaving
            model selection to the server. Construction makes no HTTP requests.
    """

    base_url: str = "http://127.0.0.1:1234/v1"
    model: str | None = None

    def chat_url(self) -> str:
        """Return the API root with ``/chat/completions`` appended.

        Trailing slashes are removed. No connectivity or URL validation occurs.
        """
        return f"{self.base_url.rstrip('/')}/chat/completions"


def _image_data_url(path: Path) -> str:
    mime, _ = mimetypes.guess_type(path.name)
    mime = mime or "image/png"
    raw = path.read_bytes()
    b64 = base64.standard_b64encode(raw).decode("ascii")
    return f"data:{mime};base64,{b64}"


def chat(
    cfg: LmStudioConfig,
    user_text: str,
    image_path: Path | None = None,
    max_tokens: int = 512,
) -> str:
    """Request one synchronous text or vision completion from LM Studio.

    Args:
        cfg: Endpoint and optional model selection.
        user_text: Content of a single user turn; no history is retained.
        image_path: Optional local image, read and base64-encoded into a data URL.
            MIME type is inferred from its filename, defaulting to ``image/png``.
        max_tokens: Forwarded generation limit (default 512); not validated here.

    Returns:
        First choice's message content coerced to ``str``. Rich content and tools
        are not normalized into a UIE tensor or structured response.

    Raises:
        OSError: Image reading or HTTP transport fails. HTTP errors propagate
            as ``urllib.error.HTTPError``; the HTTP timeout is 600 seconds.
        json.JSONDecodeError: The response body is not valid JSON.
        UnicodeDecodeError: The response is not valid UTF-8.
        KeyError: The response omits the expected choices/message/content fields.
        IndexError: The response has no choices.
        TypeError: The response layout cannot be indexed as expected.

    Reads the entire image and reply into memory. Sends a non-streaming POST
    with temperature 0.2, no authentication header, retries, or conversation
    state. Server error replies are not translated into UIE errors.
    """
    content: list[dict[str, Any]]
    if image_path is not None:
        content = [
            {"type": "text", "text": user_text},
            {
                "type": "image_url",
                "image_url": {"url": _image_data_url(image_path)},
            },
        ]
    else:
        content = user_text

    body: dict[str, Any] = {
        "messages": [{"role": "user", "content": content}],
        "max_tokens": max_tokens,
        "temperature": 0.2,
    }
    if cfg.model:
        body["model"] = cfg.model

    req = urllib.request.Request(
        cfg.chat_url(),
        data=json.dumps(body).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=600) as resp:
        data = json.loads(resp.read().decode())
    return str(data["choices"][0]["message"]["content"])


def health_check(cfg: LmStudioConfig) -> bool:
    """Probe the configured server's ``/models`` endpoint.

    Args:
        cfg: Endpoint configuration; the selected model is not checked.

    Returns:
        ``True`` after an HTTP response is read; ``False`` on ``OSError``
        (including HTTP/URL errors). The probe uses a five-second timeout and
        does not validate the response JSON or prove a model can infer.
    """
    try:
        req = urllib.request.Request(cfg.base_url.rstrip("/") + "/models")
        with urllib.request.urlopen(req, timeout=5) as resp:
            resp.read()
        return True
    except OSError:
        return False
