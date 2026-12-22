import json
import shutil
import subprocess
import sys
from pathlib import Path

from setuptools import Extension, setup
from setuptools.command.bdist_wheel import bdist_wheel
from setuptools.command.build_ext import build_ext

ROOT = Path(__file__).resolve().parents[2]
VERSION = json.loads((ROOT / "sdks/typescript/package.json").read_text(encoding="utf8"))["version"]
LIBRARY = {"darwin": "libpiq.dylib", "win32": "piq.dll"}.get(sys.platform, "libpiq.so")


class BuildEngine(build_ext):
    def get_ext_filename(self, fullname):
        return str(Path(*fullname.split(".")[:-1], LIBRARY))

    def build_extension(self, ext):
        target = ROOT / "target"
        subprocess.run(
            ["cargo", "build", "--release", "--locked", "-p", "piq-ffi", "--target-dir", target],
            cwd=ROOT,
            check=True,
        )
        destination = Path(self.get_ext_fullpath(ext.name))
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(target / "release" / LIBRARY, destination)


class EngineWheel(bdist_wheel):
    def get_tag(self):
        # ctypes loads the platform library without linking to a Python ABI.
        return "py3", "none", super().get_tag()[2]


setup(
    version=VERSION,
    ext_modules=[Extension("piqit.piq", sources=[])],
    cmdclass={"build_ext": BuildEngine, "bdist_wheel": EngineWheel},
)
