# piq

A document-based, cost-aware query interface, with a Rust core and SDKs for Python, Swift and TypeScript.

## What is piq?

**piq** is a query layer for document collections. It's designed for content-heavy applications where you're reading structured files (markdown, JSON, etc.) and want explicit control over resolution cost.

**Document-based:** Works with discrete items. No joins at the query layer—relationships are your responsibility. Waterfalls are valid; N+1 is the smell.

**Cost-aware:** The layered model surfaces resolution cost as a first-class API concept. You know what you're paying for.

**Query interface:** Read-only. No storage engine, no writes, no indexes. Queries run against a source of truth that something else manages.

**One engine:** A Rust core lists, reads, filters and sorts your files. You can use it from Python, Swift or TypeScript, or from a terminal with the `piq` command.

## Installation

For TypeScript, install the SDK. It includes the engine, so you don't need Rust:

```bash
npm install piqit
```

For Python 3.11 or later, install the [Python wheel](docs/manual/installation.md#python). To try a query from the repository root, run this example with the sample notes.

```python
from piqit import Collection

notes = Collection(base="spec/projects/content", path="{year}/{slug}.md")
titles = notes.scan(year=2024).filter(status="published").select("frontmatter.title")
assert titles.all() == [{"title": "First Note"}]
```

To query from a terminal, [install the `piq` command](docs/manual/cli.md#setup). It's a native program, and it reads collections from a `piq.config.ts`, `piq.config.swift`, `piq.config.py` or `piq.json`.

The command and Python and TypeScript SDKs run on macOS, Linux (glibc) and 64-bit Windows.

## Documentation

The docs are organized into two sections that match the docs site structure.

### User Manual

- [Introduction](docs/manual/introduction.md)
- [Installation](docs/manual/installation.md)
- [Quick Start](docs/manual/quickstart.md)
- [Query Pipeline](docs/manual/query-pipeline.md)
- [Recipes](docs/manual/recipes.md)
- [Resolvers](docs/manual/resolvers.md)
- [CLI](docs/manual/cli.md)

### Packages

- [`piqit`](docs/packages/piqit.md)
- [Python](docs/packages/python.md)
- [Swift](docs/packages/swift.md)

### Contributing

- [Building and testing Python wheels](sdks/python/README.md)
- [The Rust crates](crates/README.md)
- [The spec that every language shares](spec/README.md)

## TypeScript SDK

The rest of this page covers the TypeScript SDK. Everything is in the `piqit` package:

| Import | Contains | Runs in |
| --- | --- | --- |
| `piqit` | The query builder, its types, and `staticContent` | Any JavaScript runtime |
| `piqit/resolvers` | `fileMarkdown` and the Markdown parsers | Node.js and Bun |
| `piqit/config` | `defineConfig` and other helpers for `piq.config.ts` | Node.js and Bun |

The `docs` directory holds the documentation source and the site that publishes it. Run `pok docs dev` to preview it.

## Quick Start

```typescript
import { piq } from 'piqit'
import { fileMarkdown } from 'piqit/resolvers'
import { z } from 'zod'

// Create a resolver for markdown posts
const posts = fileMarkdown({
  base: 'content/posts',
  path: '{year}/{slug}.md',
  frontmatter: z.object({
    title: z.string(),
    status: z.enum(['draft', 'published']),
    tags: z.array(z.string()),
  }),
  body: { html: true, headings: true }
})

// Query for published posts from 2024
const results = await piq.from(posts)
  .scan({ year: '2024' })
  .filter({ status: 'published' })
  .select('params.slug', 'frontmatter.title', 'body.html')
  .exec()

// Results are FLAT - field names from the last path segment:
// [{ slug: 'hello-world', title: 'Hello World', html: '<p>...' }]
```

## Core Design Principles

**Cost-awareness is the core abstraction.** The API makes resolution cost visible. The layers aren't implementation detail—they're the API contract.

**Explicit over implicit.** Users declare what they're paying for. No hidden work.

**Progressive resolution.** Scan -> filter -> select. Each step is opt-in.

**Minimal and cheap by default.** Return minimal data. User adds more explicitly.

**Invalid queries are type errors.** Not runtime surprises. TypeScript catches mistakes.

**piq says what, resolver says how.** The query declares intent. The resolver figures out the cheapest way to satisfy it.

## The Fluent API

Queries follow a method chain that matches cost escalation:

```typescript
piq.from(posts)
  .scan({ year: '2024' })    // enumerate by pattern (cheap)
  .filter({ status: 'published' })  // narrow by criteria (costs I/O)
  .select('params.slug', 'frontmatter.title')  // what to read
  .exec()  // execute
```

### scan()

Finds items by pattern. This is your cheapest operation—it works at the collection level without reading file contents.

```typescript
// Find all posts from 2024
piq.from(posts).scan({ year: '2024' })

// Find a specific post
piq.from(posts).scan({ year: '2024', slug: 'hello-world' })

// Find all posts (empty constraints)
piq.from(posts).scan({})
```

For filesystem resolvers, scan leverages path structure. Put high-cardinality, frequently-filtered fields in your path pattern.

### filter()

Narrows results by document-level criteria. Requires reading frontmatter from each item, so use after scan has narrowed the set.

```typescript
// Find published posts from 2024
piq.from(posts)
  .scan({ year: '2024' })
  .filter({ status: 'published' })
```

Filter parameters match the frontmatter schema. Only items that match every filter are included, also when you call `filter()` several times.

### Operators

`scan()` and `filter()` match exact values by default. Pass an operator object to match in other ways:

```typescript
piq.from(messages)
  .scan({
    date: { gte: '2026-10-01', lt: '2026-12-16' },
    from: { not: { contains: 'noreply', ignoreCase: true } },
  })
  .filter({ attachments: { exists: true } })
```

The operators are `equals`, `in`, `contains`, `word`, `gt`, `gte`, `lt`, `lte`, `exists` and `not`. A list matches when any of its items does. Matching is case-sensitive unless `ignoreCase` is `true`. The [query pipeline](docs/manual/query-pipeline.md#constraint-operators) page describes each operator.

Use a group to find items that match any of several constraints:

```typescript
piq.from(messages)
  .filter({ any: [{ from: { contains: 'acme' } }, { subject: { word: 'invoice' } }] })
```

### search()

Finds documents that contain every word of a text. Double quotes find a phrase.

```typescript
piq.from(messages)
  .scan({ year: '2026' })
  .search('"door code" office')
```

It looks in the params, the frontmatter and the body, finds whole words, and ignores case. It reads every document that is left after the scan, unless a `limit()` lets it stop early. [Text Search](docs/manual/query-pipeline.md#text-search) has the rules.

### Summaries

```typescript
const volumes = await piq.from(messages)
  .groupBy('params.sender')
  .count()
  .sort('count', 'desc')
  .limit(10)
  .exec()
```

See [Summaries](docs/manual/query-pipeline.md#summaries) for distinct values, aggregates and filtering groups.

### limitBy()

Keeps up to the requested number of rows for each value of a field, in the order of the sort. This returns the latest release of each package:

```typescript
piq.from(releases)
  .sort('frontmatter.date', 'desc')
  .limitBy('params.package', 1)
  .select('params.package', 'params.version')
```

The query needs a `sort()`. When the sort and the field both come from the path, piq doesn't have to open every file. [Per-group limits](docs/manual/query-pipeline.md#per-group-limits) has the rules.

### select()

Declares which fields to include in results. **Required for document queries.**

The select API uses dotted paths and produces **flat results**—the final segment of each path becomes the property name.

```typescript
.select('params.slug', 'frontmatter.title', 'body.html')
// Result: { slug: 'hello-world', title: 'Hello World', html: '<p>...' }
```

### exec()

Executes the query and returns all results as an array.

```typescript
const results = await piq.from(posts)
  .scan({ year: '2024' })
  .select('params.slug')
  .exec()
// results: Array<{ slug: string }>
```

### single()

Returns a builder for single-result queries.

```typescript
// Returns first result or undefined
const post = await piq.from(posts)
  .scan({ year: '2024', slug: 'hello-world' })
  .select('params.slug', 'frontmatter.title')
  .single()
  .exec()

// Throws if no results
const post = await piq.from(posts)
  .scan({ year: '2024', slug: 'hello-world' })
  .select('params.slug')
  .single()
  .execOrThrow()
```

### stream()

For large result sets, stream results instead of loading all into memory:

```typescript
for await (const post of piq.from(posts).scan({}).select('params.slug').stream()) {
  console.log(post.slug)
}
```

## The Select API

Select uses dotted-string paths that map to the resolver's namespaced output. Results are **flat**—the last segment of each path becomes the property name.

### Namespaces

For the `fileMarkdown` resolver:

- `params` — extracted from path patterns (free, from scan)
- `frontmatter` — YAML metadata (light I/O)
- `body` — parsed content (heavy I/O)

### Variadic Strings

The simplest form—list the fields you want:

```typescript
.select('params.slug', 'params.year', 'frontmatter.title', 'body.html')

// Result type inferred as:
// { slug: string; year: string; title: string; html: string }
```

The field name is the last segment of each path.

### Object Form (Aliasing)

When you need custom property names or have naming collisions:

```typescript
.select({
  postSlug: 'params.slug',
  postTitle: 'frontmatter.title',
  content: 'body.html'
})

// Result: { postSlug: string; postTitle: string; content: string }
```

### Wildcards

Select all fields from a namespace:

```typescript
.select('params.*')
// Result: { slug: string; year: string }  (all params fields)

.select('params.*', 'frontmatter.*')
// Result: { slug, year, title, status, tags, ... }
```

### Collision Detection

If two paths have the same final segment, TypeScript reports a compile-time error:

```typescript
// ERROR: 'title' appears in both paths
.select('params.title', 'frontmatter.title')

// FIX: use object form to alias
.select({ paramTitle: 'params.title', frontmatterTitle: 'frontmatter.title' })
```

This prevents runtime surprises where one field overwrites another.

## Defining Resolvers

### fileMarkdown

The primary resolver for markdown content with YAML frontmatter.

```typescript
import { fileMarkdown } from 'piqit/resolvers'
import { z } from 'zod'

const posts = fileMarkdown({
  // Base directory for finding files
  base: 'content/posts',
  
  // Path pattern with {param} placeholders
  path: '{year}/{slug}.md',
  
  // Schema for frontmatter (any StandardSchema-compatible library)
  frontmatter: z.object({
    title: z.string(),
    status: z.enum(['draft', 'published']),
    tags: z.array(z.string()).default([]),
  }),
  
  // Body parsing options
  body: {
    raw: true,      // Include raw markdown
    html: true,     // Include HTML conversion
    headings: true  // Extract headings with slugs
  }
})
```

### Path Patterns

Path patterns use `{param}` syntax to define URL-style segments:

```typescript
'{year}/{slug}.md'           // Matches: 2024/hello-world.md
'{category}/{year}/{slug}.md' // Matches: tech/2024/my-post.md
'TASK-{num}-{title}.md'      // Matches: TASK-123-title-which-may-include-hyphens.md
```

Parameters extracted from the path are available as `params.*` in select.
When multiple params share a segment, matching is left-to-right, so trailing params can include additional separators (like `-`).

### StandardSchema

Frontmatter schemas use [StandardSchema](https://github.com/standard-schema/standard-schema), compatible with:

- Zod
- Valibot
- ArkType
- Any library implementing the standard

### Body Options

Control what gets parsed from the markdown body:

```typescript
body: {
  raw: true,      // string - original markdown
  html: true,     // string - converted to HTML
  headings: true  // Heading[] - extracted heading structure
}
```

The `Heading` type:

```typescript
interface Heading {
  depth: number   // 1-6
  text: string    // Heading text
  slug: string    // URL-safe slug
}
```

## Edge / Worker Environments

For environments without filesystem access (Cloudflare Workers, etc.), use the `staticContent` resolver with pre-compiled content.

### Entry Points

- `piqit` — `staticContent` and the query builder, with no Node.js dependencies
- `piqit/resolvers` — `fileMarkdown`, for the build step

### Build Step

Compile content at build time:

```typescript
import { fileMarkdown } from 'piqit/resolvers'

const posts = fileMarkdown({ base: 'content/posts', path: '{year}/{slug}.md', ... })

// search() in the worker needs body.raw, so add `body: { raw: true }` above to use it.
// Unlike exec(), resolve() keeps the namespaces that staticContent needs
const allPosts = await posts.resolve({
  select: ['params.*', 'frontmatter.*', 'body.*'],
})

await Bun.write(
  'src/generated/content.ts',
  `export const posts = ${JSON.stringify(allPosts)};`
)
```

### Worker Usage

```typescript
import { posts } from './generated/content'
import { piq, staticContent } from 'piqit'

const postsResolver = staticContent(posts)

export default {
  async fetch(request: Request) {
    const results = await piq.from(postsResolver)
      .scan({ year: '2024' })
      .select('params.slug', 'frontmatter.title')
      .exec()

    return Response.json(results)
  }
}
```

## Design Patterns

### Encode filters in the scan

Put high-cardinality, frequently-filtered fields in your path pattern where enumeration can extract them:

```typescript
// Good: year in path, filterable without I/O
fileMarkdown({ path: '{year}/{slug}.md' })
.scan({ year: '2024' })  // Fast - just glob pattern

// Less efficient: year only in frontmatter
.scan({})
.filter({ year: '2024' })  // Must read every file
```

### Let scan return meta for free

Design sources so enumeration carries summary data. The `params` namespace comes from the path—it's free.

```typescript
// Path: {status}/{date}/{slug}.md
.scan({ status: 'published' })
.select('params.date', 'params.slug')  // Free data from path
```

### Filter is for narrowing large sets

Use filter when you need data not encodable in the path:

```typescript
.scan({ year: '2024' })           // Narrow to ~50 files
.filter({ status: 'published' })  // Further narrow by frontmatter
.select('params.slug', 'body.html')
```

### Waterfalls are fine; N+1 is the smell

Fetching a post then its author is one waterfall—acceptable.

```typescript
// Fine: one query, then one more
const post = await getPost(slug)
const author = await getAuthor(post.authorId)
```

Fetching 100 posts then 100 separate author queries is N+1—restructure or batch.

```typescript
// Bad: 100 posts, 100 author queries
for (const post of posts) {
  const author = await getAuthor(post.authorId)  // N+1!
}
```

## Comparison to GraphQL

GraphQL coordinates resolvers but hides cost. piq surfaces cost as the core abstraction.

**Relationships:** GraphQL treats them as first-class. piq leaves them to you.

**Cost model:** GraphQL hides it behind resolvers. piq makes it explicit via namespaces.

**N+1:** GraphQL makes it the resolver's problem (DataLoader, etc.). piq makes it visible to you.

**Query language:** GraphQL has a custom DSL. piq uses fluent TypeScript with full type inference.

## Comparison to DynamoDB

Like DynamoDB, piq rewards designing your access patterns into your data structure upfront. The query harvests structure created at write time.

**Where the analogy holds:**

- Design access patterns upfront
- Encode frequently-filtered fields where they're cheap to access
- No joins at the query layer—denormalize or structure for single-collection queries

**Where it diverges:**

- DynamoDB benefits from colocation (same partition = same node)
- piq's benefit is *layer locality*—which layer encodes which data determines cost, not physical proximity

## License

MIT
