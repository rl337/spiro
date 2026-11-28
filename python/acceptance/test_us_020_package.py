"""US-020: installed package names, framing, and module entry points."""

import importlib
import io
import json
import subprocess
import sys
import tempfile
import unittest

from spiro.uie_client import encode_frame, read_frame


class Us020PackageAcceptance(unittest.TestCase):
    def test_us_020_installed_clients_and_framing(self) -> None:
        events = []
        for name in (
            "uie_client",
            "comfy_client",
            "lmstudio_client",
            "spiro_via_engine",
            "spirograph",
        ):
            module = importlib.import_module(f"spiro.{name}")
            self.assertEqual(module.__name__, f"spiro.{name}")
        self.assertNotIn("PIL", sys.modules, "client/drawing imports must not load Pillow")
        events.append("spiro_clients_imported")
        message = {"type": "hello", "protocol_version": 1}
        self.assertEqual(json.loads(read_frame(io.BytesIO(encode_frame(message)))), message)
        events.append("installed_framing_roundtrip")
        self.assert_story_events(events, ["spiro_clients_imported", "installed_framing_roundtrip"])

    def test_us_020_module_entrypoints_outside_checkout(self) -> None:
        events = []
        with tempfile.TemporaryDirectory() as cwd:
            for name in ("uie_client", "spiro_via_engine"):
                result = subprocess.run(
                    [sys.executable, "-I", "-m", f"spiro.{name}", "--help"],
                    cwd=cwd,
                    capture_output=True,
                    text=True,
                    check=True,
                )
                self.assertIn("--repo", result.stdout)
                self.assertEqual(result.stderr, "")
                events.append(f"{name}_entrypoint")
            drawing = subprocess.run(
                [sys.executable, "-I", "-m", "spiro.spirograph", "--help"],
                cwd=cwd,
                capture_output=True,
                text=True,
                check=True,
            )
            self.assertIn("--output", drawing.stdout)
            missing = subprocess.run(
                [sys.executable, "-I", "-m", "spiro.uie_client", "--stub", "llm"],
                cwd=cwd,
                capture_output=True,
                text=True,
            )
            self.assertEqual(missing.returncode, 1)
            self.assertIn("models/stubs/llm.stub", missing.stderr)
            self.assertIn(cwd, missing.stderr)
            events.append("missing_cwd_stub_reported")
        self.assert_story_events(
            events,
            ["uie_client_entrypoint", "spiro_via_engine_entrypoint", "missing_cwd_stub_reported"],
        )

    def assert_story_events(self, events: list[str], expected: list[str]) -> None:
        self.assertEqual(events, expected, "US-020 installed-package events")


if __name__ == "__main__":
    unittest.main()
