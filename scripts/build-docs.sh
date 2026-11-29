#!/usr/bin/env bash
# Build the complete Sphinx + Rustdoc site without live weights or services.
set -euo pipefail
cd "$(dirname "$0")/.."

docs_python="${DOCS_PYTHON:-python3}"
rust_target="docs/_build/rust-target"
packages=(-p uie-core -p uie-iv -p uie-embeddings -p uie-ipc -p uie-telemetry -p uie-stub-models)
export RUSTDOCFLAGS="${RUSTDOCFLAGS:-} -D warnings"

"$docs_python" scripts/check-api-docs.py
# Start from fresh generated pages; keep Cargo's compiled dependency cache.
"$docs_python" - <<'PY'
import shutil
from pathlib import Path

for path in (Path("docs/_build/html"), Path("docs/_build/rust-target/doc")):
    if path.exists():
        shutil.rmtree(path)
PY
cargo test --locked --doc "${packages[@]}"
cargo doc --locked --lib --no-deps --target-dir "$rust_target" "${packages[@]}"
"$docs_python" -m sphinx -E -n -W --keep-going -b html docs docs/_build/html

# A fresh Rustdoc target keeps unrelated native/WASM artifacts out of Pages.
# Remove only the generated destination so deleted Rust pages cannot linger.
"$docs_python" - <<'PY'
import shutil
import tomllib
from pathlib import Path

destination = Path("docs/_build/html/rust")
if destination.exists():
    shutil.rmtree(destination)
shutil.copytree("docs/_build/rust-target/doc", destination)

# Cargo's selected-package build has no workspace root index. Rustdoc's
# help/settings pages expect one. A relative redirect also works under /spiro/.
(destination / "index.html").write_text(
    '<!doctype html><html lang="en"><meta charset="utf-8">'
    '<title>Spiro Rust reference</title>'
    '<meta http-equiv="refresh" content="0; url=../rust-api.html">'
    '<a href="../rust-api.html">Spiro Rust reference</a></html>',
    encoding="utf-8",
)

# tracing 0.1.44's blanket Instrument documentation uses a relative dispatcher
# URL. Rustdoc copies it into downstream crates without rebasing it. Repair that
# exact upstream link in the generated artifact, leaving source docs untouched.
lock = tomllib.loads(Path("Cargo.lock").read_text(encoding="utf-8"))
tracing_version = next(p["version"] for p in lock["package"] if p["name"] == "tracing")
old = 'href="dispatcher#setting-the-default-subscriber"'
new = f'href="https://docs.rs/tracing/{tracing_version}/tracing/dispatcher/index.html#setting-the-default-subscriber"'
for page in destination.rglob("*.html"):
    content = page.read_text(encoding="utf-8")
    if old in content:
        page.write_text(content.replace(old, new), encoding="utf-8")
print("Combined documentation: docs/_build/html/index.html")
PY
# The browser app contains runtime assets only; users select their own GGUF.
node web/qwen/build.mjs docs/_build/html/browser-chat
"$docs_python" scripts/check-docs-site.py
