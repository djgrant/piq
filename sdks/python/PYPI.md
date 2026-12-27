# piq for Python

Use `piqit` to query Markdown files by path, YAML frontmatter and body text. You can filter, sort and group results without building an index.

## Install

Use Python 3.11 or later.

```sh
python -m pip install piqit
```

The wheel includes the Rust engine. You can use it on macOS (Apple Silicon or Intel), Linux (glibc on arm64 or x86-64) and Windows (x86-64).

## Find published posts

Save this file as `posts/2026/hello.md`.

```markdown
---
title: Hello
status: published
---

Welcome to the blog.
```

Run this code from the directory containing `posts`.

```python
from piqit import Collection

posts = Collection(base="posts", path="{year}/{slug}.md")
published = posts.scan(year=2026).filter(status="published")
rows = published.select("params.slug", "frontmatter.title").all()
assert rows == [{"slug": "hello", "title": "Hello"}]
```

The scan skips other years before opening files. For each matching file, piq reads the status and title from the frontmatter and takes the slug from the filename.

See the [Python reference](https://github.com/djgrant/piq/blob/main/docs/packages/python.md) for full-text search, typed results, async queries and custom resolvers.
