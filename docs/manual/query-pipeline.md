---
title: Query Pipeline
description: How piq's layered query chain works
---

# Query Pipeline

`piq` executes queries in ordered stages. Each stage narrows or reshapes the result set, and the chain shows which work happens before execution.

## Cost Model

The query builder uses four stages:

1. `scan()` narrows the candidate set with path-derived parameters. This is the cheapest stage.
2. `filter()` checks resolved data such as frontmatter fields. This stage requires loading candidates.
3. `select()` declares which fields to extract and which namespaces to materialize.
4. `exec()` or `stream()` executes the query and returns rows.

Each stage can increase work. The chain makes that cost visible before the query runs.

## Path-Driven Access Patterns

Path patterns are the first index. Structuring paths around your most common access dimension keeps queries in the cheap `scan` phase.

```typescript
// Path encodes year, so scan narrows without reading files
path: '{year}/{slug}.md'

.scan({ year: '2024' })
```

If frequently-filtered data lives only in frontmatter, every query pays the filter cost across a larger candidate set.

## Flat Results

Select paths are namespaced such as `params.slug` and `frontmatter.title`, but the final row is flattened by the last segment.

```typescript
.select('params.slug', 'frontmatter.title')
// { slug, title }
```

## Key Collision Detection and Aliases

If final segments collide, TypeScript fails the select at compile time.

```typescript
// compile-time error because both selections end in 'title'
.select('params.title', 'frontmatter.title')
```

Fix collisions with aliases:

```typescript
.select({
  routeTitle: 'params.title',
  postTitle: 'frontmatter.title',
})
```

## Constraint Operators

`scan()` and `filter()` take the same kinds of constraint. By default each value is an exact match. An operator object matches in other ways:

| Constraint | Matches |
| --- | --- |
| `'published'` | Values equal to `'published'` |
| `{ equals: 'published' }` | The same as the exact value |
| `{ contains: 'notes' }` | Strings that include `'notes'`, and string arrays where any element includes it |

Matching is case-sensitive. Add `ignoreCase: true` to `equals` or `contains` to compare strings without regard to case. `ignoreCase` has no effect on numbers, booleans or other non-string values.

For example, this collection stores email messages with the sender and subject in the file name:

```typescript
const messages = fileMarkdown({
  base: 'mail',
  path: '{date} - {from} - {subject}.md',
  frontmatter: z.object({ to: z.string(), labels: z.array(z.string()) }),
})
```

A search for messages from Alice about the kickoff should not depend on how the sender or subject was capitalised:

```typescript
.scan({
  from: { equals: 'alice@example.com', ignoreCase: true },  // matches Alice@Example.com
  subject: { contains: 'kickoff', ignoreCase: true },       // matches "Project Kickoff"
})
.filter({ labels: { contains: 'inbox' } })                  // case-sensitive
```

`ignoreCase` applies to one constraint at a time, so `labels` above is still matched case-sensitively.

### Operators in `scan()`

Operators keep `scan()` cheap, because the resolver checks them against path params without opening any files. With `fileMarkdown`, exact values do the most to narrow the search:

- An exact, case-sensitive value (`'2024'` or `{ equals: '2024' }`) limits which directories are listed.
- With any other operator, the resolver lists every path for that segment, then checks the extracted params.

Path params are strings, so `scan()` compares exact values as strings. `.scan({ year: 2024 })` matches the path `2024/hello-world.md`.

### Invalid operators

An object with an unknown key, such as `{ contain: 'x' }`, or with both `equals` and `contains`, throws an error when the query runs. Without this check, a typo would match nothing and the query would return no rows.

## Sorting and Limiting

`sort()` orders results by a concrete dot-path. `limit()` caps the row count after sorting.

```typescript
// The five most recent published posts
.filter({ status: 'published' })
.sort('params.date', 'desc')
.limit(5)
.select('params.slug', 'frontmatter.title')
```

- Direction is `'asc'` by default.
- Chain `sort()` calls for multi-key sorts; earlier keys take precedence.
- A sort key does not need to appear in the select. The resolver materialises it for ordering, then the row is flattened from the select paths alone.
- Wildcard paths such as `frontmatter.*` are not valid sort keys.
- Numbers come first and compare numerically. Everything else compares as strings. Missing and null values sort last in both directions.
- With `fileMarkdown`, rows that tie on every sort key come back in file path order.

### Stopping early

`fileMarkdown` can stop before it has read every file when the query has a `limit()` and its first sort key is a `params` field or `file.path`. It reads files in sort order and stops once the limit is met. `single()` counts as a limit of one.

```typescript
// Opens only the newest files, until it finds an invoice
.filter({ kind: 'invoice' })
.sort('params.date', 'desc')
.limit(1)
```

When the first sort key is a whole directory name, `fileMarkdown` also stops listing directories once the limit is met. With files stored as `{year}/{date} - {slug}.md`, sorting by `params.year` and then `params.date` lists only the newest years. Sorting by `params.date` alone lists every year, because the resolver does not know that the two are related.

If the first sort key is a frontmatter field, every file that matches the scan must be read.

A file with malformed frontmatter causes an error only if the query reads it. A query that stops early can therefore succeed even though a later file is malformed.

## Execution Notes

- `select()` is required before `exec()`. Missing select throws at runtime.
- Repeated `scan()` or `filter()` calls merge constraints; later values win for overlapping keys.
- `single().exec()` returns the first row or `undefined`.
- `single().execOrThrow()` throws if zero rows are returned.
