"""Regression checks for per-rule story citation requirements."""

import importlib.util
from pathlib import Path
import unittest
from unittest.mock import patch


spec = importlib.util.spec_from_file_location(
    "story_governance", Path(__file__).with_name("verify-story-governance.py")
)
governance = importlib.util.module_from_spec(spec)
spec.loader.exec_module(governance)


class CheckinStoriesTest(unittest.TestCase):
    def checkins(self, paths, cited, cfg=None):
        if cfg is None:
            cfg = governance.load_config()
        with (
            patch.object(governance, "git_changed_files", return_value=paths),
            patch.object(governance, "commit_story_ids", return_value=set(cited)),
        ):
            return governance.verify_checkins(cfg, "unused-base")

    def test_browser_story_does_not_require_all_other_stories(self):
        self.assertEqual(
            self.checkins(
                ["crates/uie-wasm/src/engine.rs", "web/qwen/main.js"], ["US-026"]
            ),
            [],
        )
        self.assertEqual(
            self.checkins(["docs/stories/026-browser-wasm-inference.md"], []), []
        )

    def test_unrelated_story_and_missing_evidence_fail(self):
        for cited in ([], ["US-020"]):
            with self.subTest(cited=cited):
                errors = self.checkins(["web/qwen/main.js"], cited)
                self.assertEqual(len(errors), 1)
                self.assertIn("web/qwen/main.js", errors[0])
                self.assertIn("US-026", errors[0])

    def test_separate_path_requirements_cannot_bypass_each_other(self):
        paths = ["web/qwen/main.js", "python/uie_ipc.py"]
        errors = self.checkins(paths, ["US-026"])
        self.assertEqual(len(errors), 1)
        self.assertIn("python/uie_ipc.py", errors[0])
        self.assertEqual(self.checkins(paths, ["US-020", "US-026"]), [])

    def test_overlapping_rules_must_both_be_satisfied(self):
        cfg = {
            "diff_rules": [
                {"glob": "crates/**", "stories": ["US-020", "US-026"]},
                {"glob": "crates/uie-ipc/**", "stories": ["US-020"]},
            ]
        }
        paths = ["crates/uie-ipc/src/lib.rs"]
        errors = self.checkins(paths, ["US-026"], cfg)
        self.assertEqual(len(errors), 1)
        self.assertIn("rule crates/uie-ipc/**", errors[0])
        self.assertEqual(self.checkins(paths, ["US-020"], cfg), [])

    def test_exempt_and_unmapped_paths_keep_existing_behavior(self):
        self.assertEqual(
            self.checkins([".github/workflows/docs.yml", "README.md"], []), []
        )

    def test_edited_acceptance_file_provides_its_story(self):
        self.assertEqual(
            self.checkins(["crates/uie-acceptance/tests/us_026_browser_wasm.rs"], []),
            [],
        )


if __name__ == "__main__":
    unittest.main()
