"""Run the shared engine cases through the installed Python package."""

import base64
import json
import operator
import unittest
from functools import reduce
from pathlib import Path
from tempfile import TemporaryDirectory

import piqit
from piqit import Collection, QueryError, Request, Resolver

SPEC = Path(__file__).resolve().parents[3] / "spec" / "engine"


def constraint(value):
    if not isinstance(value, dict):
        return value
    if "not" in value:
        return piqit.not_(constraint(value["not"]))
    if value.keys() & {"gt", "gte"} and value.keys() & {"lt", "lte"}:
        return piqit.between(
            value.get("gt", value.get("gte")),
            value.get("lt", value.get("lte")),
            left_closed="gte" in value,
            right_closed="lte" in value,
        )
    for name in ("equals", "contains", "word", "in"):
        if name in value:
            helper = piqit.in_ if name == "in" else getattr(piqit, name)
            return helper(value[name], ignore_case=value.get("ignoreCase", False))
    ((name, bound),) = value.items()
    return getattr(piqit, name)(bound)


def conditions(fields):
    for name, combine in (("any", operator.or_), ("all", operator.and_)):
        if isinstance(fields.get(name), list):
            return reduce(combine, map(conditions, fields[name]))
    return piqit.Q({name: constraint(value) for name, value in fields.items()})


def build(source, spec, keys):
    """Exercise the fluent API on the same data as the wire-format tests."""
    query = source.keys(keys)
    for stage in ("scan", "filter", "having"):
        if stage in spec:
            query = getattr(query, stage)(conditions(spec[stage]))
    if "search" in spec:
        query = query.search(spec["search"])
    if "sort" in spec:
        paths = [
            ("-" if key.get("direction") == "desc" else "") + key["path"]
            for key in spec["sort"]
        ]
        query = query.sort(*paths)
    if "limitBy" in spec:
        by = spec["limitBy"]
        query = query.limit_by(by["fields"], by["limit"])
    for stage in ("offset", "limit"):
        if spec.get(stage) is not None:
            query = getattr(query, stage)(spec[stage])
    for key, method in (("groupBy", "group_by"), ("select", "select")):
        for field in spec.get(key, []):
            alias, sep, path = field.partition("=")
            add = getattr(query, method)
            query = add(**{alias: path}) if sep and "." not in alias else add(field)
    for op in spec.get("aggregates", []):
        if op == "count":
            query = query.aggregate(piqit.count())
        elif "countAs" in op:
            query = query.aggregate(**{op["countAs"]: piqit.count()})
        else:
            ((name, field),) = op.items()
            alias, sep, path = field.partition("=")
            aggregate = getattr(piqit, name)
            if sep and "." not in alias:
                query = query.aggregate(**{alias: aggregate(path)})
            else:
                query = query.aggregate(aggregate(field))
    return query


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
        self.assertEqual(len(calls), 2 if "rows" in case else 1)
        if expected := case.get("resolver"):
            for request in calls:
                self.assertCountEqual(request.fields, expected["fields"])
                self.assertEqual(request.limit, expected["limit"])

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
        query = build(source, case["query"], case.get("keys", "path"))
        self.assertEqual(query.all(), expected)
