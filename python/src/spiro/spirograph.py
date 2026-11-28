"""Original Spirograph workload, packaged alongside the Python clients (US-008).

Install ``spiro-python[drawing]`` and run ``python -m spiro.spirograph``.
Imports allocate no canvas, load no Pillow, and write no files.
"""

import argparse
import math
from pathlib import Path


def spiro(values, x, y, frame_radius, shape_radius, hole_height, color):
    """Paint the legacy curve into a caller-owned RGB pixel grid (US-008).

    Args:
        values: Mutable grid indexed ``[y][x][channel]``; changed in place.
        x: Horizontal center in pixels.
        y: Vertical center in pixels.
        frame_radius: Fixed circle radius in pixels.
        shape_radius: Moving circle radius in pixels; must be nonzero.
        hole_height: Pen offset as a percentage of the moving circle radius.
        color: Three RGB integer channel values.

    Returns:
        None. Stops when the first 20 integer coordinates repeat.

    Raises:
        ZeroDivisionError: The moving circle radius is zero.
        IndexError: A generated coordinate exceeds the supplied grid bounds.

    Coordinates are not clipped or validated; negative indices have Python's
    usual list semantics. Use the known demo parameters for the reference image.
    """
    prefix = []
    last_n = []

    i = -1
    while True:
        i += 1
        outer_angle = i * math.pi / 180.0 / 10
        inner_angle = frame_radius / shape_radius * i * math.pi / 180 / 10

        hole_range_min = hole_height / 100.0 * shape_radius
        hole_range_max = shape_radius - hole_range_min
        hole_range = hole_range_max - hole_range_min

        outer_x = frame_radius * math.cos(outer_angle)
        outer_y = frame_radius * math.sin(outer_angle)

        inner_x = hole_range * math.cos(inner_angle)
        inner_y = hole_range * math.sin(inner_angle)

        nx = int(x + outer_x + inner_x)
        ny = int(y + outer_y + inner_y)
        coord = (nx, ny)

        last_n.append(coord)
        if i < 20:
            prefix.append(coord)
        else:
            last_n = last_n[1:]

        if i > 20 and prefix == last_n[-len(prefix) :]:
            break

        values[ny][nx][0] = color[0]
        values[ny][nx][1] = color[1]
        values[ny][nx][2] = color[2]


def render(output: Path) -> None:
    """Draw the original six layers and save the 2048×2048 RGB image using Pillow.

    Args:
        output: Destination image path. The suffix selects the Pillow format;
            the CLI defaults to ``output.jpg`` in the working directory.

    Returns:
        None. Allocates the canvas and writes the output only when called.

    Raises:
        ModuleNotFoundError: Pillow is missing; install the ``drawing`` extra.
        OSError: The destination cannot be written.
        ValueError: Pillow cannot infer a format from the filename suffix.
    """
    from PIL import Image

    img_width = img_height = 2048
    center_x = img_width / 2
    center_y = img_height / 2
    values = [[[0, 0, 0] for _ in range(img_width)] for _ in range(img_height)]
    spiro(values, center_x, center_y, 600, 360, 31, (0xFF, 0xFF, 0x00))
    spiro(values, center_x, center_y, 600, 235, 1, (0x80, 0xFF, 0x80))
    spiro(values, center_x, center_y, 600, 105, 17, (0x00, 0xFF, 0xFF))
    spiro(values, center_x, center_y, 400, 250, 31, (0xFF, 0xFF, 0x80))
    spiro(values, center_x, center_y, 400, 150, 1, (0xFF, 0x8F, 0x80))
    spiro(values, center_x, center_y, 400, 35, 15, (0xFF, 0xFF, 0xFF))
    img = Image.new("RGB", (img_width, img_height), 0x000000)
    for y in range(img_height):
        for x in range(img_width):
            img.putpixel((x, y), tuple(values[y][x]))
    img.save(output)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--output", type=Path, default=Path("output.jpg"), help="Destination image path"
    )
    args = parser.parse_args()
    try:
        render(args.output)
    except ModuleNotFoundError as exc:
        if exc.name != "PIL":
            raise
        parser.error("Pillow is required for drawing; install spiro-python[drawing]")


if __name__ == "__main__":
    main()
