"""Integration tests against the native CLI and installed SDK."""

import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
import venv
from pathlib import Path

import piqit

ROOT = Path(__file__).resolve().parents[3]
PROJECTS = ROOT / "spec/projects"
PIQ = Path(os.environ.get("PIQ_BIN", ROOT / "target/debug/piq")).resolve()


class CliTests(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.env = dict(os.environ, PIQ_CACHE_DIR=tmp.name, PIQ_PYTHON=sys.executable)
        self.config = self.root / "piq.config.py"

    def piq(self, *args: str, cwd: Path | None = None) -> str:
        result = subprocess.run(
            [PIQ, *args],
            cwd=cwd or self.root,
            env=self.env,
            text=True,
            capture_output=True,
            check=False,
        )
        self.stderr = result.stderr
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout

    def test_config_rejects_queries(self) -> None:
        posts = piqit.Collection(base=".", path="{slug}.md")
        with self.assertRaisesRegex(TypeError, "posts"):
            piqit.define_config(posts=posts.filter(status="published"))

    def test_shared_project(self) -> None:
        for flags in [
            ["--schema"],
            ["--filter", "status=published", "--select", "params.slug,frontmatter.title"],
        ]:
            expected = self.piq("notes", *flags, cwd=PROJECTS / "json")
            self.assertIn("title", expected)
            self.assertEqual(
                self.piq("notes", *flags, cwd=PROJECTS / "python"), expected
            )

    def test_hosted_resolver(self) -> None:
        self.config.write_text("""
from piqit import Resolver, define_config

async def users(request):
    for id, name in enumerate(["Amy", "Bob", "Alice"]):
        yield {"params": {"id": id}, "frontmatter": {"name": name}}

config = define_config(users=Resolver(fields=["params.id", "frontmatter.name"], resolve=users))
""")
        output = self.piq(
            "users", "--filter", "name:contains=A", "--sort", "params.id",
            "--offset", "1", "--limit", "1", "--select", "key=params.id,frontmatter.*",
        )
        self.assertEqual(json.loads(output), {"key": 2, "name": "Alice"})
        self.assertEqual(json.loads(self.piq("users", "--count")), {"count": 3})

    def test_interpreter_precedence(self) -> None:
        self.config.write_text("""
from pathlib import Path
import sys
from piqit import Collection, define_config

config = define_config(notes=Collection(base=".", path="{slug}.md", fields=[Path(sys.prefix).name]))
""")
        self.env["PYTHONPATH"] = str(Path(piqit.__file__).parent.parent)
        self.env.pop("PIQ_PYTHON")
        self.env.pop("VIRTUAL_ENV", None)
        venv.create(self.root / ".venv", symlinks=os.name != "nt")
        venv.create(self.root / "active", symlinks=os.name != "nt")
        self.assertIn(".venv", self.piq("notes", "--schema"))
        self.env["VIRTUAL_ENV"] = str(self.root / "active")
        self.assertIn("active", self.piq("notes", "--schema"))
        self.env["PIQ_PYTHON"] = sys.executable
        self.assertIn(Path(sys.prefix).name, self.piq("notes", "--schema"))

    def test_cache(self) -> None:
        self.config.write_text("""
from pathlib import Path
import os
from piqit import Collection, define_config, env, file
from settings import field

print("loaded")
name = field + os.environ["SUFFIX"] + Path("extra").read_text()
config = define_config(
    notes=Collection(base=".", path="{slug}.md", fields=[name]),
    inputs=[env("SUFFIX"), file("extra")],
)
""")
        settings = self.root / "settings.py"
        settings.write_text("field = 'a'")
        extra = self.root / "extra"
        extra.write_text("1")
        self.env["SUFFIX"] = "x"

        def schema() -> str:
            return self.piq("notes", "--schema")

        # Allow for clock skew between the filesystem and the cache writer.
        time.sleep(0.05)
        self.assertIn("ax1", schema())
        self.assertIn("loaded", self.stderr)
        self.assertIn("ax1", schema())
        self.assertNotIn("loaded", self.stderr)
        self.env["SUFFIX"] = "y"
        self.assertIn("ay1", schema())
        settings.write_text("field = 'b'")
        time.sleep(0.05)
        self.assertIn("by1", schema())
        extra.write_text("2")
        self.assertIn("by2", schema())
