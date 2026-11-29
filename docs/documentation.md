# Building and publishing documentation

The site uses Sphinx, MyST Markdown, the Furo theme, and autodoc for Python
client reference pages. Existing Markdown files remain the source of truth.

## Local build

From the repository root, with Python 3.12, Node.js 22/npm, and the repository's Rust toolchain:

```bash
python3.12 -m venv .venv-docs
.venv-docs/bin/python -m pip install -r docs/requirements.txt
npm ci --prefix web/qwen
DOCS_PYTHON=.venv-docs/bin/python bash scripts/build-docs.sh
.venv-docs/bin/python -m http.server --directory docs/_build/html 8000
```

Open <http://localhost:8000>. Search, navigation, and the logo work under the
GitHub Pages `/spiro/` path as well as locally. Build output is ignored by Git.
The build checks selected Python docstrings, runs Rust documentation examples,
builds Rust reference pages with warnings denied, and builds Sphinx strictly.
The resulting artifact contains Rust references under `rust/` and the static local-file chat app under `browser-chat/`. The app includes the pinned JavaScript/WebAssembly runtime and its license, never model weights. Ordinary hosting uses one CPU thread; isolated hosting can use multiple threads. Readers choose their own GGUF and need no Node.js or local server.
Generated HTML is rebuilt fresh. An offline site check verifies local links,
assets, static anchors, and the crate landing pages before upload. Rustdoc's root
redirect and one inherited `tracing` documentation link are repaired during
assembly; no runtime code or dependency source is rewritten.

For a faster prose-only preview, run
`.venv-docs/bin/python -m sphinx -n -W --keep-going -b html docs docs/_build/html`.
This does not create or refresh Rust reference pages or the browser app. Stage the latter with `node web/qwen/build.mjs docs/_build/html/browser-chat` after installing the locked browser dependencies.

## Editing

### Rustdoc is the Rust API manual

Concentrate Rust API documentation in `uie-iv` (composition) and `uie-core`
(execution). Each crate includes its README as its native guide. Public symbols
document precise contracts; the Sphinx [Rust entrypoint](rust-api.md) links to
those guides rather than maintaining another copy of them.

The complete `compose`, `identity`, and `named_bindings` programs under the crates' `examples/`
directories are included directly into Rustdoc and can also run through Cargo.
Edit that shared source when changing a worked example. Ordinary Rust fences
compile and execute; assert relevant results and phases, with no timing thresholds.
Use `compile_fail` only for intentionally invalid Rust, such as a session outliving
its runtime, and verify it fails for the intended reason. Do not hide a broken
example behind `ignore` or substitute a compile-only example for a runnable one.

```bash
cargo test --locked --doc -p uie-core -p uie-iv
cargo run --locked -p uie-core --example identity
cargo run --locked -p uie-iv --example compose
cargo run --locked -p uie-iv --example named_bindings
```

Both crates deny doctest warnings. The complete `uie-iv` surface and the main
execution modules deny missing docs. The site build denies Rustdoc warnings,
including broken intra-doc links. These checks complement behavioral acceptance.

See [Rust's documentation test guide](https://doc.rust-lang.org/rustdoc/write-documentation/documentation-tests.html)
for ordinary examples, hidden setup lines, and `compile_fail` behavior.

### Shared guides and Python references

Add new guides to the toctree in `index.md`. Use relative Markdown links between
guides and full GitHub URLs for source files outside `docs/`. Heading fragments
are generated to match Markdown anchors. Story templates are excluded.

`api.md` selects import-safe client modules. Autodoc imports code during a build;
keep network calls and other actions inside functions. The original `spiro.py`
is intentionally excluded because it draws on import.

The [public API policy](public-api.md) defines application, extension, and
experimental surfaces. Update source documentation and runnable examples when
changing an API contract. Selected core Rust modules deny missing documentation;
the Python coverage guard lists intentional reference entries. Neither coverage
check proves the described runtime invariants—acceptance tests remain necessary.

The Rust reference uses [Cargo documentation builds](https://doc.rust-lang.org/cargo/commands/cargo-doc.html)
and [Rustdoc documentation lints](https://doc.rust-lang.org/rustdoc/lints.html).

## GitHub Pages

The `Documentation` workflow checks pull requests with a strict HTML build.
Pushes to `main` and manual runs on `main` also deploy the built HTML to the
`github-pages` environment. Other branches cannot publish through this workflow.

In repository **Settings → Pages → Build and deployment**, select
**GitHub Actions** as the source. The environment must allow deployments from
`main`. After merging or pushing the workflow, check its run under **Actions**.
The deployment step reports the published URL:
<https://rl337.github.io/spiro/>.

The workflow follows [GitHub's custom Pages workflow instructions](https://docs.github.com/en/pages/getting-started-with-github-pages/using-custom-workflows-with-github-pages).
Only the deploy job receives Pages and OIDC write permissions. Pull requests
build without deployment credentials. Sphinx's `githubpages` extension writes
`.nojekyll` so underscore-prefixed assets are served.
