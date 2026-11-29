# Spiro · Universal Inference Engine

**Good inference at any scale. Built with the edge in mind.**

Spiro is evolving from a Python spirograph generator into a Rust inference
engine. UIE brings model loaders, tensor contracts, runtimes, and byte-channel
clients together, with edge and embedded performance guiding the tradeoffs.

Start with the [documentation guide](README.md), explore the
[user stories](stories/README.md), or use the [Python API reference](api.md).
Stories distinguish implemented behavior from planned capabilities.

## Chat with a local model in your browser

<a href="browser-chat/index.html">Open Spiro browser chat</a>, choose a compatible GGUF chat model,
and click **Load model**. The selected file and dialogue stay in the browser.
The page runs on CPU, with a single-thread path for ordinary static hosting.
See the [browser guide](stories/026-browser-wasm-inference.md) for setup and limits.

## Try the drawing workload

```bash
git clone https://github.com/rl337/spiro.git
cd spiro
cargo run -p uie-spiro
```

The Rust demo writes `output.jpg`. See the [Spiro workload story](stories/008-spiro-demo.md)
for its relationship to the original Python drawing.

```{toctree}
:caption: Start here
:maxdepth: 1

README
mandate
glossary
personas
public-api
rust-api
ipc-protocol
api
documentation
branding
```

```{toctree}
:caption: Engineering
:maxdepth: 1

contributing
story-conventions
acceptance-tests
requirements/README
requirements/dependency-injection
requirements/in-process-host
requirements/text-embeddings
requirements/validation-and-ci
testing/end-to-end-tests
```

```{toctree}
:caption: User stories
:maxdepth: 1
:glob:

stories/README
stories/0*
```

```{toctree}
:caption: Runbooks and research
:maxdepth: 1
:glob:

runbooks/*
inspiration/README
inspiration/inference-optimizations
inspiration/trouble-*
inspiration/implementation-*
```
