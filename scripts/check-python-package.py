#!/usr/bin/env python3
"""US-020: build/install a wheel and exercise it without source-path overrides.

Requires ``python -m pip install build`` in the caller's environment.
The isolated wheel test environment is created in a temporary directory.
"""

import os
import subprocess
import sys
import tempfile
import venv
from pathlib import Path
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]


def main() -> None:
    with tempfile.TemporaryDirectory(prefix="spiro-package-") as directory:
        work = Path(directory)
        subprocess.run(
            [sys.executable, "-m", "build", "--wheel", "--outdir", str(work)],
            cwd=ROOT,
            check=True,
        )
        wheel = next(work.glob("*.whl"))
        with ZipFile(wheel) as archive:
            files = archive.namelist()
            packages = {name.split("/")[0] for name in files if ".dist-info/" not in name}
            if packages != {"spiro"}:
                raise RuntimeError(f"unexpected wheel packages: {packages}")
            if "spiro/spirograph.py" not in files:
                raise RuntimeError("wheel is missing the original drawing module")
            if any("acceptance" in name for name in files):
                raise RuntimeError("wheel contains development-only sources")
        environment = work / "venv"
        venv.EnvBuilder(with_pip=True).create(environment)
        python = environment / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
        subprocess.run([str(python), "-m", "pip", "install", "--no-index", str(wheel)], check=True)
        env = {key: value for key, value in os.environ.items() if key != "PYTHONPATH"}
        # With cwd on sys.path this catches a root spiro.py shadowing the package.
        subprocess.run(
            [str(python), "-c", "import spiro; assert spiro.__path__; print(spiro.__file__)"],
            cwd=ROOT,
            env=env,
            check=True,
        )
        subprocess.run(
            [
                str(python),
                "-I",
                "-m",
                "unittest",
                "discover",
                "-s",
                str(ROOT / "python/acceptance"),
                "-p",
                "test_us_020_package.py",
                "-v",
            ],
            cwd=work,
            env=env,
            check=True,
        )
    print("Python wheel: only spiro packaged; installed imports and CLI checks passed")


if __name__ == "__main__":
    main()
