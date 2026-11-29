#!/usr/bin/env bash
# US-026: real browser GGUF CPU chat; requires an operator-provided Qwen3 0.6B.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=/dev/null
source "$ROOT/scripts/load-dotenv.sh"
export SPIRO_QWEN_MODEL="${SPIRO_QWEN_MODEL:-$HOME/.lmstudio/models/Qwen/Qwen3-0.6B-GGUF/Qwen3-0.6B-Q8_0.gguf}"
if [[ ! -f "$SPIRO_QWEN_MODEL" ]]; then
  echo "Set SPIRO_QWEN_MODEL to an existing Qwen3 0.6B GGUF." >&2
  exit 1
fi
cd "$ROOT/web/qwen"
npm ci
npm run test:unit
npx playwright install chromium
npm test
