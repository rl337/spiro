# Local IPC protocol v1

**Experimental, trusted local clients only.** The supported host hot path remains
[in-process Rust](rust-api.md). IPC has no authentication, authorization, remote
transport security, cancellation, or hard deadlines. Protect socket access and
model paths through the owning application/operator configuration.

## Frame format

Every socket message is one four-byte unsigned **little-endian** body length,
followed by that many bytes of UTF-8 JSON. The prefix is excluded from the body
length. Rust codecs reject bodies over **64 MiB (67,108,864 bytes)**. A frame may
contain exactly one message; Rust `decode_frame` rejects trailing bytes.

JSON objects use a snake_case `type` discriminator. Unknown fields are currently
accepted by serde, but required fields and their JSON types must be present.
The schema version constant is 1. It does not mean a stable public 1.0 SDK.

## Messages

### Version probe

```json
{"type":"hello","protocol_version":1}
```

Matching versions receive:

```json
{"type":"hello_ack","protocol_version":1,"engine":"uie-ipc"}
```

A mismatch returns an `error` message. A hello is recommended, but the current
server also accepts `infer` without it. There is no negotiated per-connection
state that prevents a client from skipping the probe.

### Inference

This request targets a `.stub` fixture on the **server's filesystem**. Replace
the example path with the absolute path in the server checkout.

```json
{
  "type": "infer",
  "request_id": "example-1",
  "model_path": "/absolute/path/to/spiro/models/stubs/llm.stub",
  "inputs": [{
    "name": "input_ids",
    "dtype": "i32",
    "shape": [1, 4],
    "data": [100, 0, 0, 0, 200, 0, 0, 0, 42, 0, 0, 0, 3, 0, 0, 0]
  }]
}
```

- `request_id`: caller correlation string, echoed on success; uniqueness is not
  enforced. Error replies do not echo it.
- `model_path`: local server path, not an upload, URL, catalog id, or sandboxed
  capability. The server loads/caches it through its configured loader chain.
- `inputs`: tensors in executor order. Names are labels/session bindings; they
  do not select/reorder positional inputs or prove the schema matches a model.
- Each tensor has a string `name`, case-sensitive `dtype` (`f32`, `f64`, `i32`,
  `u8`), an integer-dimension `shape`, and a `data` array of byte integers 0–255.
  Numeric values must be packed into bytes, not placed in `data` as JSON floats.
  UIE numeric constructors use little-endian representation. Byte count must
  equal dimension product times scalar width (4, 8, 4, or 1 respectively).

Clients must bound positive dimensions and their multiplication before sending.
Current tensor conversion does not provide complete overflow/shape validation.
Model-specific dtype/shape checks are delegated to executors.

### Success

An `infer_result` contains `request_id`, `outputs` using the same tensor encoding,
and optional `trace`. Output slot order/names come from the executor. The current
engine emits a trace; consumers should still handle absence in the v1 schema.

`trace` fields are `run_id`, optional `user_story`, `total_ms`, nullable `ttft_ms`,
nullable `decode_tokens_per_sec`, `cpu_time_ms`, and nullable `gpu_time_ms`.
Durations are milliseconds; throughput is tokens per second. Null means unknown
or inapplicable. Full phase lists and kept-context counters remain in-process
trace data, not this compact summary. Errors have no trace in the envelope.

There is a known output-cardinality gap: the server zips results with declared
output specs and can drop unmatched tensors. Treat this as a
[graduation blocker](public-api.md#graduation-blockers), never intentional truncation.

### Failure

```json
{"type":"error","message":"human-readable diagnostic"}
```

The error message has no stable machine-readable code or request id. Runtime,
loader, tensor, and budget errors become strings. Do not parse them for retry
logic. Unexpected valid message types return an error. Malformed JSON/framing
can instead close the connection without a reply. EOF is not an error envelope.

## Connection and model lifecycle

`UnixSocketChannel` preserves one Unix connection for repeated request/reply
calls. `UnixListenerChannel` accepts and serves one client at a time; one idle
client can block later clients. There is no multiplexing or built-in timeout.
Serving may bind the socket after removing an existing file at that path; use
an operator-owned socket path, not an arbitrary user-supplied one.

Executors are cached by path in a host. Kept completion state belongs to those
executors. When the accepted Unix connection ends, the server releases kept
state on cached executors. This does not evict model weights or reset the entire
cache. In-process channels release kept state when dropped.

`InProcessChannel::roundtrip` calls the host directly with a cloned message; it
does not exercise JSON framing or its 64 MiB cap. Raw send/receive methods on
this channel are unsupported. It is useful for contract tests, not proof of
socket framing compatibility.

## Python usage (requires a running local server)

Install the Python clients with `python3 -m pip install -e .` in an activated
virtual environment ([installation and migration](api.md#install-and-import)).
Start `cargo run -p uie-serve`, then run from the repository root using that
environment's Python:

```python
from pathlib import Path
import struct
from spiro.uie_client import UIE_PROTOCOL_VERSION, roundtrip

hello = roundtrip("/tmp/uie.sock", {
    "type": "hello", "protocol_version": UIE_PROTOCOL_VERSION,
})
if hello.get("type") != "hello_ack":
    raise RuntimeError(hello)

reply = roundtrip("/tmp/uie.sock", {
    "type": "infer", "request_id": "python-example",
    "model_path": str(Path("models/stubs/llm.stub").resolve()),
    "inputs": [{"name": "input_ids", "dtype": "i32", "shape": [1, 4],
                "data": list(struct.pack("<4i", 100, 200, 42, 3))}],
})
if reply.get("type") != "infer_result":
    raise RuntimeError(reply)
assert reply.get("trace", {}).get("run_id") == "python-example"
```

Each Python `roundtrip` opens and closes a **new connection**. The probe above
checks the endpoint but does not negotiate the next call. Successive calls do
not retain a completion conversation. The helper returns protocol errors as
dictionaries; it only raises for transport/framing/JSON failures.

The Python reader has no frame cap or timeout and assumes blocking reads return
the requested byte count unless EOF. It is unsuitable for arbitrary nonblocking
streams or untrusted peers. The Rust size cap does not protect a Python client
from a malicious response. See exact helper contracts in the [Python reference](api.md).
