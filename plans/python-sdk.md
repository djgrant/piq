# Python SDK for piq

Build the complete Python SDK in `sdks/python` on the existing `python-sdk` branch. A Python developer should be able to install a wheel, query a directory, reuse the collection in the CLI and write a resolver without learning Rust. Deliver the full scope together. Leave publication to the maintainer.

## The experience to build

```python
from dataclasses import dataclass
from pathlib import Path

from piqit import Collection, Q, avg, count, gte

posts = Collection(base=Path("content/posts"), path="{year}/{slug}.md")
published = posts.scan(year=2026).filter(status="published")
recent = (
    published.filter(Q(tags="python") | Q(featured=True))
    .sort("-frontmatter.date")
    .select("params.slug", title="frontmatter.title")
    .limit(10)
)

@dataclass
class Post:
    slug: str
    title: str

rows = recent.all()
articles = recent.all(Post)
latest = recent.first(Post)

stats = (
    published.group_by(author="frontmatter.author")
    .aggregate(articles=count(), rating=avg("frontmatter.rating"))
    .having(articles=gte(5))
    .sort("-articles")
    .all()
)
```

Inside an async function use `await recent.aio.all(Post)`. Make these examples executable tests. Use `piqit` as the import name and check distribution name availability before documenting installation. Flag any conflict.

## Query contract

Use [the shared spec](../spec/README.md) for behaviour and [the Swift SDK](../docs/packages/swift.md) to check coverage. Keep planning and execution in Rust. Preserve piq's cost model, including path-only scans and explicit projections.

- Collections start immutable, lazy queries directly. Reusing a query must be safe. Each terminal call executes it afresh. Avoid implicit execution through iteration, truth tests or display.
- Support keyword equality, mappings for arbitrary field names, typed constraint helpers for every engine test and `Q` groups with `&` and `|`. Include `contains`, `gte` and inclusive `between`. Preserve range semantics on lists, repeated conditions, missing values, null and Unicode. Support field negation. Only expose group negation if it preserves the spec for all inputs.
- Cover search, multi-key sort with leading `-` for descending, offset, limit, `limit_by`, wildcard selection, aliases and full-path keys. Use local names in scan and filter, qualified paths across namespaces. Reject output collisions. Support distinct groups, every aggregate, aliases, having and summary sorting.
- Return flat dictionaries by default. Support `.all(Model)` via `Model(**row)` for dataclasses and Pydantic, plus `.all(decode=callable)` for custom row conversion. Keep selection explicit. Preserve omitted keys and explicit nulls. Give useful errors with field or file context where available.
- Provide `all()`, `first()` and `one()` with the same decoding options on sync and `.aio` queries. Return a list, an optional row and exactly one row respectively. Raise distinct errors for zero and multiple rows from `one()`. Respect existing limits and offsets and avoid fetching unnecessary rows.
- Ship `py.typed` and test inferred return types for dictionaries, models and decoders in both execution modes. Keep Pydantic optional. Collection schemas describe fields for tooling independently of result models.

## Resolvers and CLI

```python
from piqit import Request, Resolver

def fetch_users(request: Request):
    yield {"params": {"id": "42"}, "frontmatter": {"name": "Alice"}}

users = Resolver(fields=["params.id", "frontmatter.name"], resolve=fetch_users)
names = users.filter(name="Alice").select("params.id").all()
```

Support ordinary functions, generators, async functions and async generators. Expose the prepared query, required fields, search and safe limit through a typed request. Validate before calling user code. Honour resolver-owned search and let Rust apply final record semantics. Keep blocking work off the event loop. Give a clear error when synchronous execution encounters an async resolver.

Support `piq.config.py` with `config = define_config(posts=posts, users=users)`. Integrate discovery, interpreter and virtual environment selection, schema metadata, relative paths, manifest caching and hosted queries with `piq-config`. Track imported project files and declared environment and file inputs. Document precedence and test cache invalidation. Add the Python equivalent of the shared project in `spec/projects` and exercise it through the native CLI.

## Bindings, distribution and verification

Compare `ctypes` over `piq-ffi` with PyO3 and maturin using representative small queries, large result sets and resolver records. Measure end-to-end time and memory, including conversion. Record the evidence and maintenance tradeoffs. Choose a single binding and ship it without a fallback.

Provide wheels with the engine bundled for the project's supported macOS, Linux and Windows architectures. Require no Rust toolchain, standalone CLI or third-party runtime dependencies for normal SDK use. Integrate builds, tests, versioning and release tooling with the repository. Test installed wheels in clean environments in CI.

Run the shared file and record cases through the public Python API. Cover Python-specific behaviour, async execution, type checking, packaging and CLI integration. Run relevant existing regression suites. Update the README, manual, package reference, docs navigation and contributor instructions with runnable examples. Check the rendered docs.

Commit coherent changes as you go. Report the binding decision, tests run, platform checks still awaiting CI and any remaining gaps. Discuss significant departures from this design with the user.
