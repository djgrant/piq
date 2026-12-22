# Quick Start

## Python

Save this Markdown file as `content/posts/2026/hello.md`.

```md
---
title: Hello
status: published
---

Welcome to the blog.
```

Run this code from the directory containing `content`.

```python
from piqit import Collection

posts = Collection(base="content/posts", path="{year}/{slug}.md")
published = posts.scan(year=2026).filter(status="published")
rows = published.select("params.slug", "frontmatter.title").all()
assert rows == [{"slug": "hello", "title": "Hello"}]
```

With `scan`, piq skips other years before opening files. With `filter`, it reads the status from each matching file. For a list of slugs in any status, use `posts.scan(year=2026).select("params.slug").all()`. This query only needs file paths.

See the [Python reference](../packages/python) for typed results, async queries and resolvers. To reuse `posts` from the terminal, put the definition in a [Python config](cli#setup-python-configs).

## TypeScript


### Define a resolver

```typescript
import { fileMarkdown } from "piqit/resolvers";
import { z } from "zod";

export const posts = fileMarkdown({
  base: "content/posts",
  path: "{year}/{slug}.md",
  frontmatter: z.object({
    title: z.string(),
    status: z.enum(["draft", "published"]),
    tags: z.array(z.string()).default([]),
  }),
  body: { html: true, headings: true },
});
```

#### Resolver options

- `base`: base directory for content files.
- `path`: path pattern used for scan constraints and `params.*` extraction.
- `frontmatter`: StandardSchema-compatible schema (Zod works out of the box).
- `body`: optional body fields such as `raw`, `html`, and `headings`.

### Run a query

```typescript
import { piq } from "piqit";
import { posts } from "./posts-resolver";

const results = await piq
  .from(posts)
  .scan({ year: "2024" })
  .filter({ status: "published" })
  .select("params.slug", "frontmatter.title", "body.html")
  .exec();

// [{ slug: 'hello-world', title: 'Hello World', html: '<h1>...</h1>' }]
```

Note that query results are flattened, so a select with `params.slug` and `frontmatter.title` produces an output of `{ slug, title }`.

### Query steps

- `scan()` narrows by path parameters.
- `filter()` narrows by loaded fields such as frontmatter.
- `search()` narrows by words in the whole document, such as `.search('release notes')`.
- `select()` declares returned fields and the resolver work needed to produce them.
- `exec()` runs query and returns all rows.

### Common variants

```typescript
// Alias output keys
.select({
  postSlug: "params.slug",
  postTitle: "frontmatter.title",
})

// Stream API
for await (const row of piq.from(posts).scan({}).select("params.slug").stream()) {
  console.log(row.slug);
}

// Single result helpers
const maybePost = await piq
  .from(posts)
  .scan({ year: "2024", slug: "hello-world" })
  .select("params.slug", "frontmatter.title")
  .single()
  .exec();
```
