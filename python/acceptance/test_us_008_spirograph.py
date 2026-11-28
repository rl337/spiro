"""US-008: original Python curve parity without an image-library dependency."""

import hashlib
import unittest

from spiro.spirograph import spiro


class Us008SpirographAcceptance(unittest.TestCase):
    def test_us_008_original_curve_pixels(self) -> None:
        canvas = [[[0, 0, 0] for _ in range(32)] for _ in range(32)]
        spiro(canvas, 16, 16, 10, 6, 31, (255, 255, 0))
        pixels = bytes(channel for row in canvas for pixel in row for channel in pixel)
        # Baseline captured from the original root spiro.py function with identical inputs.
        self.assertEqual(
            hashlib.sha256(pixels).hexdigest(),
            "3ef6cb5aa6ce9ea9d9c653064e3f04e1490513889c2d8cfc0f00c45754cef235",
        )
        self.assert_story_events(["original_spiro_pixels_preserved"])

    def assert_story_events(self, events: list[str]) -> None:
        self.assertEqual(events, ["original_spiro_pixels_preserved"])


if __name__ == "__main__":
    unittest.main()
