#!/usr/bin/env python3
"""
Minimal UIE client over a Unix domain socket (same framing as uie-serve).

Requires the engine daemon:
  cargo run -p uie-serve

Example:
  python3 -m pip install -e .
  python3 -m spiro.uie_client --stub llm
"""

from __future__ import annotations

import argparse
import json
import socket
import struct
import sys
from pathlib import Path

#: Version of the experimental local JSON envelope schema.
UIE_PROTOCOL_VERSION = 1


def encode_frame(msg: dict) -> bytes:
    """Serialize a message into a four-byte little-endian length and JSON body.

    Args:
        msg: JSON-serializable message mapping with a protocol ``type`` field.
            This helper does not validate envelope fields or tensor contracts.

    Returns:
        Complete frame bytes. The prefix counts UTF-8 body bytes only.

    Raises:
        TypeError: A value is not JSON serializable.
        ValueError: JSON serialization detects a circular object.
        struct.error: Body length cannot fit in an unsigned 32-bit prefix.

    Unlike the Rust receiver, this helper does not enforce the 64 MiB body
    limit. Callers must enforce it before sending. No I/O is performed.
    """
    body = json.dumps(msg, separators=(",", ":")).encode("utf-8")
    return struct.pack("<I", len(body)) + body


def read_frame(fp) -> bytes:
    """Read one framed body from a blocking binary stream.

    Args:
        fp: Binary file-like object whose ``read(n)`` returns exactly n bytes
            unless the stream ends, such as a blocking socket ``makefile('rb')``.
            Nonblocking or short-read streams are not supported.

    Returns:
        Body bytes without the length prefix; JSON is not decoded here.

    Raises:
        RuntimeError: Fewer than four prefix bytes or a truncated body are read.
        OSError: The underlying stream fails.

    Reads may block indefinitely. There is no size cap: use only with a trusted
    local server. The function neither owns nor closes ``fp``.
    """
    raw = fp.read(4)
    if len(raw) < 4:
        raise RuntimeError("connection closed")
    (n,) = struct.unpack("<I", raw)
    body = fp.read(n)
    if len(body) != n:
        raise RuntimeError("truncated frame")
    return body


def roundtrip(sock_path: str, msg: dict) -> dict:
    """Send one message on a fresh Unix connection and return decoded JSON.

    Args:
        sock_path: Local Unix-domain socket filesystem path for ``uie-serve``.
        msg: Envelope mapping. See the version-1 protocol guide for fields.

    Returns:
        Decoded server reply. A protocol ``error`` remains an ordinary mapping;
        inspect ``type`` and ``message``. No handshake, request-id, tensor, or
        output-schema validation is performed by this helper.

    Raises:
        OSError: Connect, write, or read fails (including a missing socket).
        RuntimeError: Response framing is truncated; see :func:`read_frame`.
        UnicodeDecodeError: Reply bytes cannot be decoded as JSON text.
        json.JSONDecodeError: Reply is not valid JSON.
        TypeError: Request contains a non-serializable value.
        ValueError: Serialization detects a circular object.
        struct.error: Encoded request length cannot fit in the prefix.

    This call blocks without a timeout, opens/closes a connection each time,
    and does not preserve a completion conversation across calls. A separate
    ``hello`` call does not negotiate the next connection. The socket is closed
    on success or exception. Requires Unix socket support and a trusted server.
    """
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
        s.connect(sock_path)
        s.sendall(encode_frame(msg))
        body = read_frame(s.makefile("rb"))
        return json.loads(body)


def main() -> int:  # noqa: D103
    parser = argparse.ArgumentParser(description="UIE Unix socket inference client")
    parser.add_argument(
        "--socket",
        default="/tmp/uie.sock",
        help="Unix socket path (UIE_SOCKET on server)",
    )
    parser.add_argument(
        "--stub",
        default="llm",
        help="Stub name under models/stubs/<name>.stub",
    )
    parser.add_argument(
        "--repo",
        type=Path,
        default=Path.cwd(),
        help="Repository root containing models/stubs (default: current directory)",
    )
    args = parser.parse_args()

    stub_path = (args.repo / "models/stubs" / f"{args.stub}.stub").resolve()
    if not stub_path.exists():
        print(f"stub not found: {stub_path}", file=sys.stderr)
        return 1

    hello = roundtrip(
        args.socket,
        {"type": "hello", "protocol_version": UIE_PROTOCOL_VERSION},
    )
    print("hello:", hello)

    # Placeholder infer: server validates tensor contracts; empty token row is rejected.
    # Use uie-stubs / Rust sample_input to build real payloads, or extend this script.
    infer = {
        "type": "infer",
        "request_id": "py-1",
        "model_path": str(stub_path),
        "inputs": [
            {
                "name": "input_ids",
                "dtype": "i32",
                "shape": [1, 4],
                "data": list(struct.pack("<4i", 100, 200, 42, 3)),
            }
        ],
    }
    result = roundtrip(args.socket, infer)
    print("result:", json.dumps(result, indent=2)[:500])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
