#!/usr/bin/env python3
"""
Drive the Rust Spiro-style tensor path through uie-serve (stub or future workload).

Today this demonstrates the byte channel: Python sends an infer request; the engine
returns tensors. To paint output.jpg via Rust, use `cargo run -p uie-spiro` or load
a dedicated spiro workload manifest once exposed over IPC.

  Terminal 1: cargo run -p uie-serve
  Install first: python3 -m pip install -e .
  Terminal 2: python3 -m spiro.spiro_via_engine
"""

import argparse
from pathlib import Path

from spiro.uie_client import UIE_PROTOCOL_VERSION, roundtrip


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--socket", default="/tmp/uie.sock", help="Engine Unix socket")
    parser.add_argument("--repo", type=Path, default=Path.cwd(), help="Repository root")
    args = parser.parse_args()
    sock = args.socket
    roundtrip(sock, {"type": "hello", "protocol_version": UIE_PROTOCOL_VERSION})
    # Example: same IPC path a future `spiro.stub` workload would use for canvas tensors.
    print("Connected to UIE engine on", sock)
    print("Stub path for experiments:", (args.repo / "models/stubs/llm.stub").resolve())
    print("For full Spiro JPEG output, run: cargo run -p uie-spiro")


if __name__ == "__main__":
    main()
