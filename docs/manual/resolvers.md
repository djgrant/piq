---
title: Resolvers
description: How resolvers provide data to piq queries
---

# Resolvers

Resolvers are piq's data access layer. 

A resolver defines where to locate records, which fields can be used to filter results, and how to materialise results.

## Resolver Contract

Every resolver exposes three schemas:

- **`scanParams`**: path-derived parameters that narrow the candidate set before any files are read.
- **`filterParams`**: fields, usually frontmatter, that filters test after candidates are loaded.
- **`result`**: the full data shape the resolver can produce, organized into namespaces such as `params`, `frontmatter`, and `body`.

`piq` uses these schemas to type query methods and select paths. The resolver receives the final query spec and decides how to satisfy it. `piq` does not perform joins or hidden planning.

A custom resolver applies `scan` and `filter` in its own code. `piq` checks that they are [valid](./query-pipeline.md#invalid-constraints) before it calls the resolver, but does not notice when the resolver ignores one. Throw an error for each [operator](./query-pipeline.md#constraint-operators) that your resolver does not support. Take care with `not`, which also matches records that lack the field. In SQL, `NOT LIKE` leaves those records out.

### Groups in a custom resolver

`scan` and `filter` are either an object of fields or a [group](./query-pipeline.md#groups). TypeScript does not let a resolver read a field before it has checked which of them it received, because a resolver that ignores a group would return the wrong rows. `isGroup` from `piqit` checks this:

```typescript
async resolve({ scan, select }) {
  if (isGroup(scan)) throw new Error('This resolver does not support groups')
  return fetchPosts({ year: scan?.year, select })
}
```

To support groups, call the same function for each item, as an item can be a group too:

```typescript
import { isGroup, type Constraints, type FilterConditions } from 'piqit'

function matches(filter: FilterConditions<Post>, post: Post): boolean {
  if (!isGroup(filter)) return matchesFields(filter, post)
  return filter.any
    ? filter.any.some((item) => matches(item, post))
    : filter.all.every((item) => matches(item, post))
}

// Tests each constraint of the object
function matchesFields(fields: Constraints<Post>, post: Post): boolean
```

When a query calls `filter()` several times for different fields, the resolver receives one object with all of the fields. It receives an `all` group when several calls test the same field, or when one of them is a group and there are other constraints beside it. `scan()` works the same way.

### Offset and limit in a custom resolver

piq sorts the rows that a resolver returns, and then applies the offset and the limit. A resolver can therefore ignore `sort` and `limit`.

The resolver does not receive the offset, and must not apply it. For a query with an offset, the `limit` in the spec is the sum of the offset and the limit. `.offset(100).limit(50)` gives the resolver a `limit` of 150, and piq then leaves out the first 100 rows. A limit of 0 stays 0.

A resolver can use `limit` to stop early, but only when it has already applied every filter and the sort.

## Execution Model

Each query should follow a `scan() -> filter() -> select() -> exec()` chain. 

Joining two queries is typically a design smell, and inicates that the resolver is not modelling the data effectively.

Resolves are simple executors. They do not have a query planner. Efficiency comes from well designed schemas.

## `fileMarkdown`

`fileMarkdown` reads Markdown files from disk with a native engine. It derives scan parameters from path placeholders, parses YAML frontmatter, and optionally renders Markdown to HTML.

```typescript
const posts = fileMarkdown({
  base: 'content/posts',
  path: '{year}/{slug}.md',
  frontmatter: z.object({
    title: z.string(),
    status: z.enum(['draft', 'published']),
  }),
  body: { html: true, headings: true },
})
```

- Runs in Node.js and Bun. Reading happens on other threads, so it does not block the event loop.
- Scan values come from path placeholders. Exact, case-sensitive scan values limit which directories are listed; other [operators](./query-pipeline.md#constraint-operators) are checked against each matched path without opening the file.
- Filter checks frontmatter fields with the same operators.
- `file.path` selects each record's source path (the configured `base` joined to the matched file), for citing or opening the file. Materialised only when selected.

Use `fileMarkdown` in servers, scripts and builds.

### Path Pattern Syntax

Patterns support three constructs:

| Construct | Meaning |
| --- | --- |
| `{param}` | Named placeholder, matched non-greedily within a path segment |
| `{param:\\d+}` | Placeholder with an inline regex constraint |
| `<...>` | Optional segment; its params become optional |

Optional segments handle collections where filenames vary in structure. A pattern such as:

```typescript
path: '{date}< {time}> - {from} - {subject} [{id}].md'
```

matches both `2024-01-05 - alice - Kickoff notes [abc123].md` and `2024-01-05 09-30-00 - alice - Kickoff notes [abc123].md`. When the segment is absent, its params are omitted from the extracted values.

- Scanning on a param inside an optional segment only matches files that include the segment, unless the filter is `not` or `{ exists: false }`.
- Characters that are special in globs, such as the square brackets around `[{id}]`, have no special meaning.
- Optional segments cannot be nested.

## `staticContent`

`staticContent` wraps a pre-compiled dataset in memory. It performs no filesystem or network I/O.

```typescript
const postsResolver = staticContent(precompiledPosts)
```

- No filesystem dependency.
- Works in edge runtimes, Cloudflare Workers, and browserless environments.
- Scan checks each item's `params` and filter checks its `frontmatter`, with the same [operators](./query-pipeline.md#constraint-operators) and [groups](./query-pipeline.md#groups) as `fileMarkdown`.
- Scan compares params as text, so `params: { year: 2024 }` works the same as `params: { year: '2024' }`.
- Store dates in `frontmatter` as text, such as `'2026-10-05'`. A real `Date` object only matches `not` and `exists`.

Use `staticContent` when filesystem access is unavailable, usually by building a dataset with `fileMarkdown` at build time and importing it into an edge runtime.
