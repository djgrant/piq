---
title: Python
description: Query Markdown files and resolver records from Python.
---

# Python

[Install the wheel](../manual/installation#python) and create the sample post from the [quick start](../manual/quickstart#python). Run the examples below in order from the directory containing `content`.

## Collections

```python
from pathlib import Path
from piqit import Collection, Q

posts = Collection(
    base=Path("content/posts"),
    path="{year}/{slug}.md",
    fields=["title", "status", {"name": "rating", "type": "number", "optional": True}],
    body=["raw", "html", "headings"],
)
published = posts.scan(year=2026).filter(status="published")
recent = (
    published.filter(Q(tags="python") | Q(featured=True))
    .sort("-frontmatter.date", "params.slug")
    .select("params.slug", title="frontmatter.title")
    .limit(10)
)
```

The path pattern names the params. `fields` describes frontmatter for CLI tooling. Use strings or dictionaries with a `name` and optional `type`, `optional` and `description`. Set `body` to the parts to include in `body.*`.

Each call returns a new query. You can reuse `published` to build another query. Call `all()`, `first()` or `one()` to read the files each time. Iteration and truth tests raise `TypeError`.

## Conditions

Use local names in `scan` for params and `filter` for frontmatter. Pass a mapping for names such as `"post-type"`. Every condition must match, including earlier calls on the same field. Combine `Q` objects with `&` and `|`. Use parentheses around each combination.

```python
from piqit import between, contains, exists, not_

drafts = posts.filter({"post-type": "essay"}, status=not_("published"))
rated = published.filter(rating=between(3, 5), author=exists())
titles = published.filter(title=contains("hello", ignore_case=True))
assert titles.select("params.slug").first() == {"slug": "hello"}
```

| Helper from `piqit` | Test |
| --- | --- |
| `equals(value)` or a plain value | Equal to a string, number, boolean or `None` |
| `in_(values)` | Equal to any value in the iterable |
| `contains(text)`, `word(text)` | Substring or whole word or phrase |
| `gt(x)`, `gte(x)`, `lt(x)`, `lte(x)` | Greater, greater or equal, less, less or equal |
| `between(low, high)` | Both bounds inclusive. Pass `left_closed=False` or `right_closed=False` to exclude an endpoint |
| `exists()`, `exists(False)` | Present or absent. Missing, null and empty lists count as absent |
| `not_(test)` or `~` before a constraint | Reverse the result for the entire field |

`equals`, `in_`, `contains` and `word` accept `ignore_case=True`. Frontmatter comparisons preserve types. For params, `scan(year=2026)` matches the text `2026` and `scan(year=None)` leaves the year unrestricted.

For lists, any item can match. A single item must meet both bounds of `between`. Separate filters can match different items. For example, `[1, 9]` matches `filter(n=gte(3)).filter(n=lte(6))` but fails `filter(n=between(3, 6))`.

Use `search('hello "welcome to"')` to require both the word and the phrase across params, frontmatter and raw body. Search ignores case and can require opening every file left after the scan.

## Ordering and projection

Use full paths across namespaces, including `file.path`, `params.slug`, `frontmatter.title` and `body.raw`. Prefix a sort key with `-` for descending order. A missing or null sort value comes last in either direction.

```python
latest = (
    posts.sort("-frontmatter.date", "params.slug")
    .limit_by("params.year", 1)
    .offset(0).limit(5)
    .select("params.slug", "frontmatter.*")
    .keys("path")
)
assert latest.first()["params.slug"] == "hello"
```

`limit_by` needs a sort. Give it a list of paths to limit each combination. piq applies the offset and limit afterwards.

By default, `select` uses the last path segment as the key. A wildcard such as `frontmatter.*` includes each field under its own name. Use aliases or `keys("path")` to avoid duplicate output names. For resolvers, use full paths when mixing wildcards and other fields. Select only the values you need. A query using just params and file paths can run without reading file contents.

## Rows and models

```python
from dataclasses import dataclass

@dataclass
class Post:
    slug: str
    title: str

query = published.select("params.slug", title="frontmatter.title")
assert query.all() == [{"slug": "hello", "title": "Hello"}]
assert query.one(Post) == Post("hello", "Hello")
assert query.first(decode=lambda row: row["slug"]) == "hello"

async def articles() -> list[Post]:
    return await query.aio.all(Post)
```

| Call | Returns |
| --- | --- |
| `all()` | A list, empty when no rows match |
| `first()` | A row or `None` |
| `one()` | A row. Raises `NoRowsError` or `MultipleRowsError` otherwise |

Each method accepts a model or a `decode` function and has an async equivalent under `.aio`. Existing offsets and limits apply, so `limit(1).one()` cannot detect a second match. Engine errors raise `QueryError`. Its `file` attribute identifies the file when available.

piq calls `Model(**row)` for each result. You can use a dataclass or a Pydantic model if you have Pydantic installed. Missing fields have no key, so model defaults apply. Explicit nulls become `None`. Choose the projection before decoding.

## Summaries

```python
from piqit import avg, count, gte

years = posts.group_by("params.year").all()
stats = (
    published.group_by(year="params.year")
    .aggregate(articles=count(), rating=avg("frontmatter.rating"))
    .having(articles=gte(1))
    .sort("-articles")
    .all()
)
assert stats == [{"year": "2026", "articles": 1, "rating": None}]
```

Use `group_by` alone for distinct values. Leave it out to aggregate all matches together. Import `count`, `min`, `max`, `sum` and `avg` from `piqit`. Only `count()` takes no field. Other aggregates skip null and missing values. Use numeric fields for sums and averages. Without an alias, `avg("frontmatter.rating")` produces `avg_rating`.

Use aggregate output names for `having`. Sort by those names or by group paths. Omit `select` and `limit_by` in summaries.

## Resolvers

```python
from piqit import Request, Resolver

def fetch_users(request: Request):
    yield {"params": {"id": "42"}, "frontmatter": {"name": "Alice"}}

users = Resolver(fields=["params.id", "frontmatter.name"], resolve=fetch_users)
assert users.filter(name="Alice").select("params.id").all() == [{"id": "42"}]
```

List concrete paths in `fields`. Return or yield records grouped by namespace. Use `.aio` for async functions and async generators. Synchronous calls with async resolvers raise `TypeError`.

For a synchronous resolver returning a synchronous iterator, `.aio` calls the resolver, reads the iterator and closes it on the same worker thread. This lets you open a SQLite cursor in the callback. If you use an async callback, keep thread-bound resources inside the code that consumes them.

You can reuse a dictionary in a generator. piq encodes each record before requesting the next item. It buffers the encoded records until Rust runs the query. Return only the fields in `request.fields` to reduce the work your resolver does.

piq validates a query before calling your resolver. Use `request.fields` to fetch the required values. You can inspect `request.scan`, `request.filter`, `request.sort` and `request.search` to narrow the results. Return every possible match. Rust applies the final filters, ordering and pagination.

Only stop at `request.limit` if it is set and you applied every condition and sort exactly. It includes the offset. For summaries, per-group limits and searches handled by piq, expect `None`.

By default, include `body.raw` in the field list and supply text there for searches. For a service with its own search, set `searches=True` and apply `request.search` yourself. piq then skips its own text search.

## CLI and shared queries

Put `config = define_config(posts=posts, users=users)` in `piq.config.py` after importing `define_config` from `piqit` and defining the collections. Register the original collections before applying query methods. See [Python configs](../manual/cli#setup-python-configs) for interpreter selection and cache inputs.

For a query already in piq's shared JSON format, pass the decoded mapping to `posts.query({"select": ["params.slug"]}, keys="path").all()`. This starts a fresh query on the collection.
