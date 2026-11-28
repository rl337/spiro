#!/usr/bin/env python3
"""Require selected Python integration APIs to describe inputs/results/failures.

Parse source without importing application modules or contacting services.
This guard checks documentation coverage, not runtime contract correctness.
"""

import ast
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PUBLIC = {
    "python/src/spiro/spirograph.py": ["spiro", "render"],
    "python/src/spiro/uie_client.py": ["encode_frame", "read_frame", "roundtrip"],
    "python/src/spiro/lmstudio_client.py": ["LmStudioConfig", "chat", "health_check"],
    "python/src/spiro/comfy_client.py": [
        "ComfyConfig",
        "load_workflow",
        "apply_patches",
        "queue_prompt",
        "wait_outputs",
        "download_image",
        "first_output_image",
        "health_check",
    ],
}


def main() -> int:
    errors = []
    checked = 0
    for filename, names in PUBLIC.items():
        tree = ast.parse((ROOT / filename).read_text(encoding="utf-8"))
        definitions = {
            node.name: node
            for node in tree.body
            if isinstance(node, (ast.FunctionDef, ast.ClassDef))
        }
        for name in names:
            node = definitions.get(name)
            doc = ast.get_docstring(node) if node else None
            checked += 1
            if not doc:
                errors.append(f"{filename}:{name}: missing public API docstring")
                continue
            if "Args:" not in doc:
                errors.append(f"{filename}:{name}: missing parameter descriptions")
            if isinstance(node, ast.FunctionDef):
                if "Returns:" not in doc:
                    errors.append(f"{filename}:{name}: missing result description")
                for arg in node.args.args:
                    if f"{arg.arg}:" not in doc:
                        errors.append(f"{filename}:{name}: undocumented argument {arg.arg}")
                # Health probes intentionally convert transport failures to False.
                if name != "health_check" and "Raises:" not in doc:
                    errors.append(f"{filename}:{name}: missing error description")
    if errors:
        print("\n".join(errors))
        return 1
    print(f"Python API documentation: {checked} entries covered")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
