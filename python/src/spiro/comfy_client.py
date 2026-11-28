"""Minimal ComfyUI HTTP client (queue workflow, poll, download output images)."""

from __future__ import annotations

import json
import time
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass
from pathlib import Path
from typing import Any


@dataclass(frozen=True)
class ComfyConfig:
    """Immutable ComfyUI endpoint for experimental workflow orchestration.

    Args:
        base_url: HTTP server root, default ``http://127.0.0.1:8188``.
            No URL validation, authentication, or requests occur at construction.
    """

    base_url: str = "http://127.0.0.1:8188"

    def api(self, path: str) -> str:
        """Append an API path to the endpoint after removing trailing slashes.

        Args:
            path: Endpoint suffix beginning with ``/``, for example ``/history/id``.

        Returns:
            Concatenated URL; no path escaping or validation is performed.
        """
        return f"{self.base_url.rstrip('/')}{path}"


def load_workflow(path: Path) -> dict[str, Any]:
    """Read a workflow from a local UTF-8 JSON file.

    Args:
        path: Workflow file. A top-level ``prompt`` field is unwrapped only if
            it contains a mapping; otherwise the original JSON value is returned.

    Returns:
        Parsed workflow (expected to be a node-id mapping). The JSON shape is
        not validated, so an unsuitable file can violate this expected type.

    Raises:
        OSError: The file cannot be read.
        UnicodeDecodeError: The file is not UTF-8.
        json.JSONDecodeError: The file is not valid JSON.

    No network request is made and no workflow nodes are executed.
    """
    with path.open(encoding="utf-8") as f:
        data = json.load(f)
    if "prompt" in data and isinstance(data["prompt"], dict):
        return data["prompt"]
    return data


def apply_patches(workflow: dict[str, Any], patches: dict[str, Any]) -> None:
    """Mutate workflow node inputs using a patch mapping.

    Args:
        workflow: Mutable node-id mapping returned by :func:`load_workflow`.
        patches: Mapping of node id to ``{"inputs": {"field": value}}``.
            Underscore-prefixed ids and non-mapping patch bodies are skipped.

    Returns:
        ``None``; input dictionaries are updated in place. Missing node input
        dictionaries are created. Values are assigned, not recursively merged.

    Raises:
        KeyError: A non-skipped patch names a nonexistent node.
        TypeError: Workflow/node structures have unsuitable types.
        AttributeError: Patch/input structures do not support mapping operations.

    Updates are not transactional: earlier patches remain applied after an
    error. This helper performs no network I/O or workflow-schema validation.
    """
    for node_id, body in patches.items():
        if node_id.startswith("_"):
            continue
        if not isinstance(body, dict):
            continue
        if node_id not in workflow:
            raise KeyError(f"workflow has no node {node_id!r}")
        node = workflow[node_id]
        for key, val in (body.get("inputs") or {}).items():
            node.setdefault("inputs", {})[key] = val


def queue_prompt(cfg: ComfyConfig, workflow: dict[str, Any]) -> str:
    """Submit a workflow for asynchronous execution on the server.

    Args:
        cfg: ComfyUI endpoint.
        workflow: Node-id mapping, wrapped as the HTTP body's ``prompt`` field.

    Returns:
        Server ``prompt_id`` coerced to a string, usable with :func:`wait_outputs`.

    Raises:
        OSError: POST to ``/prompt`` fails (120-second HTTP timeout).
        TypeError: Workflow JSON cannot be serialized or response shape is invalid.
        ValueError: Serialization detects a circular object or JSON is invalid.
        KeyError: Response lacks ``prompt_id``.
        UnicodeDecodeError: Response cannot be decoded as UTF-8.

    This enqueues real work. It does not retry, wait for completion, deduplicate,
    or cancel; a lost response does not mean the server rejected the work.
    """
    payload = json.dumps({"prompt": workflow}).encode("utf-8")
    req = urllib.request.Request(
        cfg.api("/prompt"),
        data=payload,
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=120) as resp:
        body = json.loads(resp.read().decode())
    return str(body["prompt_id"])


def wait_outputs(
    cfg: ComfyConfig, prompt_id: str, poll_s: float = 1.0, timeout_s: float = 3600.0
) -> dict[str, Any]:
    """Poll a queued prompt until nonempty output or failure.

    Args:
        cfg: ComfyUI endpoint.
        prompt_id: Id from :func:`queue_prompt`; inserted into the URL directly.
        poll_s: Sleep interval between unsuccessful polls (default 1 second).
        timeout_s: Monotonic polling budget (default 3600 seconds).

    Returns:
        The first truthy ``outputs`` mapping under this prompt's history entry.
        This helper does not additionally require a terminal success status.

    Raises:
        TimeoutError: Polling budget expires without outputs.
        RuntimeError: History reports status ``error``.
        OSError: A history request fails; HTTP 404 is retried, other HTTP errors
            propagate. Each HTTP request has a 60-second timeout.
        ValueError: JSON is invalid or ``poll_s`` is invalid for ``time.sleep``.
        KeyError: History has an unexpected structure.
        TypeError: History cannot be indexed as a mapping.
        AttributeError: History fields lack the expected mapping operations.
        UnicodeDecodeError: History response is not UTF-8.

    Blocks and sleeps without cancellation. ``timeout_s`` is checked between
    requests, not a hard wall-clock deadline: HTTP time and sleep can exceed it.
    Neither timeout nor failure cancels the queued server workflow.
    """
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        req = urllib.request.Request(cfg.api(f"/history/{prompt_id}"))
        try:
            with urllib.request.urlopen(req, timeout=60) as resp:
                history = json.loads(resp.read().decode())
        except urllib.error.HTTPError as e:
            if e.code == 404:
                time.sleep(poll_s)
                continue
            raise
        entry = history.get(prompt_id)
        if entry:
            status = entry.get("status") or {}
            if status.get("status_str") == "error":
                raise RuntimeError(
                    f"ComfyUI prompt {prompt_id} failed: {status.get('messages', status)}"
                )
            outputs = entry.get("outputs")
            if outputs:
                return outputs
        time.sleep(poll_s)
    raise TimeoutError(f"ComfyUI prompt {prompt_id} did not finish within {timeout_s}s")


def download_image(
    cfg: ComfyConfig,
    filename: str,
    subfolder: str = "",
    folder_type: str = "output",
) -> bytes:
    """Download one server-generated image into memory.

    Args:
        cfg: ComfyUI endpoint.
        filename: Output filename returned by :func:`first_output_image`.
        subfolder: Server-side subfolder (default empty).
        folder_type: Server storage category (default ``output``).

    Returns:
        Raw response bytes. Nothing is written to disk or image-validated.

    Raises:
        OSError: GET to ``/view`` fails (120-second HTTP timeout).

    Query parameters are URL-encoded. The entire response is buffered with no
    size cap; use a trusted server and bound expected output sizes.
    """
    params = urllib.parse.urlencode(
        {"filename": filename, "subfolder": subfolder, "type": folder_type}
    )
    req = urllib.request.Request(cfg.api(f"/view?{params}"))
    with urllib.request.urlopen(req, timeout=120) as resp:
        return resp.read()


def first_output_image(outputs: dict[str, Any]) -> tuple[str, str, str]:
    """Select the first image in node/array iteration order.

    Args:
        outputs: ComfyUI node output mapping, normally from :func:`wait_outputs`.

    Returns:
        ``(filename, subfolder, folder_type)`` strings. Missing subfolder defaults
        to empty; missing/falsy type defaults to ``output``. Selection is based
        on mapping order and does not express quality or preferred output node.

    Raises:
        RuntimeError: No output contains a truthy ``images`` sequence.
        KeyError: An image entry omits ``filename``.
        AttributeError: Node/image structures are not mappings.
        TypeError: Output structures have unsuitable types.

    Does not download, decode, or check the selected image's existence.
    """
    for _nid, out in outputs.items():
        for img in out.get("images") or []:
            return (
                str(img["filename"]),
                str(img.get("subfolder") or ""),
                str(img.get("type") or "output"),
            )
    raise RuntimeError("no images in Comfy outputs")


def health_check(cfg: ComfyConfig) -> bool:
    """Probe ``/system_stats`` without checking workflow/model readiness.

    Args:
        cfg: ComfyUI endpoint.

    Returns:
        ``True`` if HTTP opening succeeds; ``False`` on ``OSError`` (including
        HTTP/URL errors). Uses a five-second timeout and does not validate JSON.
    """
    try:
        urllib.request.urlopen(cfg.api("/system_stats"), timeout=5)
        return True
    except OSError:
        return False
