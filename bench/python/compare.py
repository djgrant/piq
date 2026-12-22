"""Compare the shipped C interface with a projection-only PyO3 prototype."""

import hashlib
import json
import resource
import statistics
import subprocess
import sys
import timeit
from pathlib import Path


def workload(binding, case):
    if binding == "ctypes":
        import _engine as engine
    else:
        import piqcompare as engine

    if case == "records":
        fields = ["params.id", "frontmatter.title"]
        request = {"fields": fields, "query": {"select": fields}}
        records = [
            {"params": {"id": str(i)}, "frontmatter": {"title": f"Café {i}"}}
            for i in range(10_000)
        ]

        def run():
            if binding == "ctypes":
                engine.prepare_records(request)
                return engine.query_records(
                    request, bytearray(engine.encode(records), "utf-8")
                )["rows"]
            engine.prepare(fields, fields)
            return engine.records(fields, fields, records)

    else:
        root = str(Path.cwd())
        collection = {"base": case, "path": "{slug}.md"}
        paths = ["params.slug"]
        request = {"root": root, "collection": collection, "query": {"select": paths}}

        def run():
            if binding == "ctypes":
                return engine.query(request)["rows"]
            return engine.files(root, case, collection["path"], paths)

    return run


def measure(binding, case):
    run = workload(binding, case)
    assert len(run()) == (3 if case == "small" else 10_000)
    n = 500 if case == "small" else 10
    ms = statistics.median(timeit.repeat(run, number=n, repeat=5)) * 1000 / n
    rss = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    mib = rss / (1024**2 if sys.platform == "darwin" else 1024)
    # Check all rows after recording peak memory, outside the timed loop.
    digest = hashlib.sha256(json.dumps(run(), sort_keys=True).encode()).hexdigest()
    print(json.dumps([ms, mib, digest]))


def compare():
    for case, count in [("small", 3), ("large", 10_000), ("records", 0)]:
        if count:
            Path(case).mkdir()
            for i in range(count):
                Path(case, f"{i}.md").touch()
        digests = set()
        for binding in ("ctypes", "native"):
            command = [sys.executable, __file__, binding, case]
            ms, mib, digest = json.loads(subprocess.check_output(command))
            digests.add(digest)
            print(f"{case} {binding}: {ms:.4f} ms, {mib:.2f} MiB")
        assert len(digests) == 1, f"Different rows for {case}"


if __name__ == "__main__":
    if len(sys.argv) == 1:
        compare()
    else:
        measure(*sys.argv[1:])
