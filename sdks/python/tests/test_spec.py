"""Run the shared engine cases through the installed Python package."""

import base64
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from piqit import Collection, QueryError, Request, Resolver

SPEC = Path(__file__).resolve().parents[3] / "spec" / "engine"


class EngineTests(unittest.TestCase):
    def test_files(self):
        for suite in sorted(SPEC.glob("*.json")):
            for case in json.loads(suite.read_bytes()):
                with self.subTest(suite=suite.name, case=case["name"]), TemporaryDirectory() as tmp:
                    base = Path(tmp) / "content"
                    if not case.get("missingBase"):
                        base.mkdir()
                    contents = {name: text.encode() for name, text in case["files"].items()}
                    for name, data in case.get("filesBase64", {}).items():
                        contents[name] = base64.b64decode(data)
                    for name, data in contents.items():
                        path = base / name
                        path.parent.mkdir(parents=True, exist_ok=True)
                        path.write_bytes(data)
                    self.check_query(Collection(base=base, **case["collection"]), case, base)

    def test_records(self):
        for case in json.loads((SPEC / "records/cases.json").read_bytes()):
            with self.subTest(case=case["name"]):
                self.check_resolver(case)

    def check_resolver(self, case):
        calls = []

        def resolve(request: Request):
            calls.append(request)
            return case.get("records", [])

        source = Resolver(fields=case["fields"], searches=case.get("searches", False), resolve=resolve)
        self.check_query(source, case)
        if "records" not in case:
            self.assertEqual(calls, [])
            return
        self.assertEqual(len(calls), 1)
        if expected := case.get("resolver"):
            self.assertCountEqual(calls[0].fields, expected["fields"])
            self.assertEqual(calls[0].limit, expected["limit"])

    def check_query(self, source, case, base=None):
        def run():
            return source.query(case["query"], keys=case.get("keys", "path")).all()

        if "error" in case:
            with self.assertRaises(QueryError) as failure:
                run()
            if name := case["error"].get("file"):
                self.assertIn(name, str(failure.exception))
            return

        expected = case["rows"]
        if base:
            for row in expected:
                for key, value in row.items():
                    if isinstance(value, str):
                        row[key] = value.replace("$BASE", base.as_posix())
        self.assertEqual(run(), expected)
