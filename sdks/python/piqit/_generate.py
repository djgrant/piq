"""Entry point for the native CLI's manifest and hosted query protocol."""

import asyncio
import json
import os
import runpy
import sys
from pathlib import Path
from typing import Any

from ._config import _Config, env, file
from ._query import Collection, Resolver


def _describe(source: Collection | Resolver) -> dict[str, Any]:
    if isinstance(source, Resolver):
        return {
            "host": "Its resolver runs in Python",
            "scan": [p.removeprefix("params.") for p in source.fields if p.startswith("params.")],
            "filter": [
                p.removeprefix("frontmatter.")
                for p in source.fields
                if p.startswith("frontmatter.")
            ],
            "select": list(source.fields),
        }
    entry: dict[str, Any] = {"base": str(source.base), "path": source.path}
    if source.fields is not None:
        entry["fields"] = source.fields
    if source.body is not None:
        entry["body"] = source.body
    return entry


def _manifest(config: _Config) -> dict[str, Any]:
    inputs = [
        env("PIQ_PYTHON"), env("VIRTUAL_ENV"), env("PATH"), env("PYTHONPATH"),
        file(".venv"), file(sys.executable), file(__file__), *config.inputs,
    ]
    root = Path.cwd()
    for module in list(sys.modules.values()):
        path = getattr(module, "__file__", None)
        if path and Path(path).is_relative_to(root):
            inputs.append(file(path))
    return {
        "version": 1,
        "inputs": [
            {"type": i.kind, "name" if i.kind == "env" else "path": i.value}
            for i in dict.fromkeys(inputs)
        ],
        "collections": {name: _describe(c) for name, c in config.collections.items()},
    }


async def _answer(config: _Config, request: dict[str, Any]) -> dict[str, Any]:
    source = config.collections[request["collection"]]
    query = request["query"]
    rows = await source.query(query, keys="path").aio.all()
    if query.get("groupBy") or query.get("aggregates"):
        return {"rows": rows}

    documents = []
    for row in rows:
        document: dict[str, dict[str, Any]] = {}
        for path, value in row.items():
            namespace, name = path.split(".", 1)
            document.setdefault(namespace, {})[name] = value
        documents.append(document)
    return {"rows": documents}


def main() -> None:
    # Keep cached imports for the SDK and standard library. User modules
    # can change within a second without changing size, so read their source.
    sys.pycache_prefix = os.environ["PIQ_OUTPUT"]
    config = runpy.run_path(os.environ["PIQ_CONFIG"]).get("config")
    if not isinstance(config, _Config):
        raise TypeError("Expected config = define_config(...) in " + os.environ["PIQ_CONFIG"])
    request = os.environ.get("PIQ_QUERY")
    output = asyncio.run(_answer(config, json.loads(request))) if request else _manifest(config)
    Path(os.environ["PIQ_OUTPUT"]).write_text(json.dumps(output, allow_nan=False), encoding="utf-8")


if __name__ == "__main__":
    main()
