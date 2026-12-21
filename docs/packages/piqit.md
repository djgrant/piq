---
title: piqit
description: The TypeScript package
---

# `piqit`

`piqit` exports the query builder, result-shaping utilities, `staticContent`, and the types behind select-path inference. [`piqit/resolvers`](#piqitresolvers) and [`piqit/config`](#piqitconfig) need Node.js or Bun.

## Install

```bash
npm install piqit
```

## Exports

```typescript
import {
  piq,
  from,
  QueryBuilder,
  SingleQueryBuilder,
  undot,
  undotWithAliases,
  undotAll,
  undotAllWithAliases,
  expandWildcards,
  isGroup,
} from 'piqit'
```

Also exports type contracts/utilities including:

- `StandardSchema`, `Infer`
- `Resolver`, `ResolverQuery`, `Resolved`, `QueryResult`
- `BuiltInResolver`, `QuerySpec`, `AnyResolver`
- `FilterConditions`, `ScanConditions`, `Group`
- `Constraints`, `ScanConstraints`, `ConstraintOperator`
- `SelectablePaths`, `HasCollision`, `Undot`, `UndotWithAliases`

## Primary API

```typescript
import { piq } from 'piqit'

const rows = await piq
  .from(postsResolver)
  .scan({ year: '2024' })
  .filter({ status: 'published' })
  .select('params.slug', 'frontmatter.title')
  .exec()
```

## Execution Notes

- `select()` is required for document queries before execution.
- `scan()` and `filter()` take values or [operators](../manual/query-pipeline.md#constraint-operators) such as `{ contains: 'text' }`, and [groups](../manual/query-pipeline.md#groups) such as `{ any: [{ status: 'draft' }, { title: 'Hello' }] }`.
- `search(text)` finds documents that contain every word of a text. Double quotes find a phrase, as in `search('"door code" acme')`. See [Text Search](../manual/query-pipeline.md#text-search).
- Repeated `scan()`, `filter()` and `search()` calls all have to match, even those on the same field.
- `sort(path, direction?)` orders rows. Then `offset(n)` leaves out the first rows, and `limit(n)` caps the rest.
- [Summaries](../manual/query-pipeline.md#summaries) use `groupBy`, `count`, `min`, `max`, `sum`, `avg` and `having`.
- `limitBy(pathOrPaths, n)` keeps up to `n` rows for each combination of values, after the sort and before the offset and the limit. The query needs a `sort()`. See [Per-group limits](../manual/query-pipeline.md#per-group-limits).
- `single()` wraps a query for access to the first row after the offset (`exec`, `execOrThrow`).
- `result()` returns `{ rows, warnings }`. `exec()` returns only the rows.
- `stream()` currently emits from an already-resolved result array.

## Custom resolvers

`Resolver<TRecord>` is the type of a [custom resolver](../manual/resolvers.md#custom-resolvers), which fetches records from a place such as a database. piq then filters, searches and sorts them, applies the per-group limits, and selects. `TRecord` is the type of a record, such as `{ params: { id: string }; frontmatter: { title: string } }`.

| Property | Value |
| --- | --- |
| `fields` | The path of every field that the records can have, such as `frontmatter.title` |
| `searches` | Optional. `true` when `resolve` applies the `search` of a query itself. The default is `false` |
| `resolve(query)` | Returns a promise of `{ records, warnings? }`. `query` is a `ResolverQuery<TRecord>` with `fields`, `scan`, `filter`, `search`, `sort` and `limit` |

Without `searches: true`, piq searches the records. `fields` then needs `body.raw`, and each record needs text in it. See [Search in a custom resolver](../manual/resolvers.md#search-in-a-custom-resolver).

`limit` is `undefined` when a query uses `limitBy()` or a summary, or when piq searches the records. See [Offset and limit in a custom resolver](../manual/resolvers.md#offset-and-limit-in-a-custom-resolver).

`fileMarkdown` and `staticContent` return a `BuiltInResolver`. You can call its `resolve()` yourself, with a `QuerySpec` such as `{ select: ['params.*'] }`, to get rows that keep their namespaces.

## `isGroup`

`isGroup(conditions)` tells a custom resolver whether the `scan` or `filter` that it received is a group. See [Groups in a custom resolver](../manual/resolvers.md#groups-in-a-custom-resolver).

## `staticContent`

```typescript
import { piq, staticContent } from 'piqit'

const postsResolver = staticContent(precompiledPosts)
```

- Queries data in memory, so it works in edge runtimes such as Cloudflare Workers.
- A search needs text in the `body.raw` of every item.
- `staticResolver` is an alias.

## `piqit/resolvers`

```typescript
import { fileMarkdown, parseFrontmatter, parseMarkdownBody, DocumentError } from 'piqit/resolvers'
```

### `fileMarkdown`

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

- Runs in Node.js and Bun, on macOS, Linux (glibc) and 64-bit Windows.
- Scan values come from path placeholders.
- Filters test frontmatter fields.

### Parsers

For resolvers that get Markdown from somewhere other than files:

- `parseFrontmatter(text)` returns the fields, or `null` when there is no frontmatter.
- `parseMarkdownBody(text, { raw, html, headings })` returns the requested parts.
- `DocumentError` is thrown when a document is malformed. `filePath` names the file, if there is one.

## `piqit/config`

```typescript
import { defineConfig, env, file, findConfig, loadConfig } from 'piqit/config'
import type { PiqConfig, AnyResolver } from 'piqit/config'
```

Describes a project's collections for the [`piq` command](../manual/cli.md). It needs Node.js 22.18 or later, or Bun.

- `defineConfig(config)` – types a `piq.config.ts`.
- `env(name)`, `file(path)` – declare values that a config depends on. See [Values From Outside the Config](../manual/cli.md#values-from-outside-the-config).
- `findConfig(startDir)` – returns the nearest `piq.config.ts` or `piq.config.js`, searching upwards from a directory, or `null`.
- `loadConfig(path)` – imports a config file, and checks that it default-exports a `collections` object.
