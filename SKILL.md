---
name: piq
description: Query document collections with the piq CLI and build cost-aware, type-safe TypeScript queries with piqit. Use when discovering or reading a repo's Markdown and other file-backed collections, configuring piq.config.ts, defining resolvers, or writing scan/filter/select queries.
---

# piq

piq reads collections of documents and returns only the fields a query asks for. A collection might be a directory of Markdown posts, notes, or other structured records.

Each collection has a resolver. The resolver knows how to find its records and exposes their data in namespaces. For a Markdown collection, these are typically:

- `params.*` — values taken from the file path, such as a year or slug
- `frontmatter.*` — metadata read from the document
- `body.*` — parsed document content
- `file.path` — the source file path

A query progressively reduces a collection into result rows:

```text
collection → scan by path → filter by document data → select fields → rows
```

Each returned row is a flat object. Selecting `params.slug` and `frontmatter.title`, for example, produces `{ slug, title }`.

This progression also avoids unnecessary work. Path values are already known while finding files, frontmatter requires opening files, and body fields may require parsing or rendering content. Therefore, narrow with `scan` first, use `filter` only where needed, and `select` only the fields the task requires.

## Query a repository as an agent

When a repository has `piq.config.ts`, prefer the `piq` CLI over hand-maintained indexes or broad file reads. Run `piq skill` at any time to print these instructions; it does not require a project config.

```bash
# Discover configured collections and their queryable fields
piq

# Inspect one collection
piq posts --schema

# Select only the fields needed for the task
piq posts \
  --scan year=2024 \
  --filter status=published \
  --select params.slug,frontmatter.title,file.path
```

Follow this workflow:

1. Run `piq` to discover collections.
2. Run `piq <collection> --schema` before constructing a query; do not guess field names.
3. Narrow with `--scan` before `--filter` whenever the schema permits.
4. Select only the fields needed. Include `file.path` when source files must be cited, inspected, or edited.
5. Use the default JSON Lines output for pipelines, `--json` for one array, `--table` for human inspection, and `--raw` or `--raw0` for a single scalar field.

```bash
# Find source files safely, including paths containing whitespace
piq posts --filter status=draft --select file.path --raw0 | xargs -0 grep -l TODO

# Substring match ignoring case (contains is the case-sensitive version)
piq posts --filter title:icontains=release --select params.slug,frontmatter.title --json

# Exact match ignoring case, on a path param
piq messages --scan from:ieq=alice@example.com --select params.subject,file.path

# Sort before limiting
piq posts --sort params.date:desc --limit 5 --select params.slug,frontmatter.title --table
```

`--scan` and `--filter` take `field=value` for an exact match, or `field:op=value` where `op` is one of these:

| Operator | Matches |
| --- | --- |
| `eq`, `contains`, `word` | The same value, text inside the value, or a whole word or phrase |
| `in` | Any value of a list, such as `status:in=draft,review`. Use a JSON list when a value contains a comma |
| `ieq`, `icontains`, `iword`, `iin` | The same, ignoring case |
| `gt`, `gte`, `lt`, `lte` | Numbers or text after or before a bound |
| `exists` | `true` for any value, `false` for a missing field, null or an empty list |
| `not` | What another operator does not match, such as `from:not:contains=noreply`. `status:not=draft` excludes a plain value. Also matches documents without the field |

```bash
# Every flag has to match, so two bounds select the dates between them
piq messages --filter date:gte=2026-10-01 --filter date:lt=2026-12-16 --select file.path

# The second page of 50 rows
piq messages --sort frontmatter.date:desc --offset 50 --limit 50 --select file.path
```

These forms need no shell quoting unless the value has spaces or other characters that the shell interprets.

`--scan` and `--filter` also take a JSON object in single quotes. Use it for groups, where `any` matches when at least one item does, and `all` when every item does. Items are objects of fields or other groups:

```bash
# From Acme, or with "invoice" in the subject
piq messages --select file.path --filter '{ "any": [
  { "from": { "contains": "acme" } },
  { "subject": { "word": "invoice", "ignoreCase": true } }
] }'

# Outside a range of dates
piq messages --select file.path \
  --filter '{ "date": { "not": { "gte": "2026-10-01", "lt": "2026-12-16" } } }'
```

The tests in JSON are `equals`, `contains`, `word`, `in`, `gt`, `gte`, `lt`, `lte`, `exists` and `not`, with `"ignoreCase": true` to ignore case. JSON values are not converted, so `"2"` is text and `2` is a number.

`--scan`, `--filter`, and `--sort` are repeatable. Every `--scan` and `--filter` has to match, even those on the same field. In a field with a list, each flag can match a different item, so `--filter tags=a --filter tags=b` finds documents with both. For a range that a single item has to match, use JSON with both bounds, such as `{ "scores": { "gt": 3, "lt": 6 } }`. `--filter` coerces `eq`, `ieq`, `in` and `iin` values of `true`, `false`, `null`, and numbers. Range bounds that are plain numbers are numbers in both flags, and numbers never match text. Compare dates with a full date, such as `date:gte=2026-01-01`. `date:gte=2026` matches no dates such as `2026-10-05`, and `date:not:gte=2026` matches all of them. Raw output requires exactly one selected scalar path.

**Full docs:** [CLI](https://raw.githubusercontent.com/djgrant/piq/main/docs/manual/cli.md)

## Configure the CLI

Install the `piq` command with the script in the [CLI manual](https://raw.githubusercontent.com/djgrant/piq/main/docs/manual/cli.md), then define collections in `piq.config.ts` at the project root.

```bash
npm install piqit zod
```

```ts
// piq.config.ts
import { defineConfig } from 'piqit/config'
import { fileMarkdown } from 'piqit/resolvers'
import { z } from 'zod'

export default defineConfig({
  collections: {
    posts: fileMarkdown({
      base: 'content/posts',
      path: '{year}/{slug}.md',
      frontmatter: z.object({
        title: z.string(),
        status: z.enum(['draft', 'published']),
      }),
    }),
  },
})
```

The CLI finds the nearest config by walking up from the current directory. Relative resolver bases resolve from the config directory.

## Build a TypeScript query

Install the core query builder and resolver package:

```bash
npm install piqit zod
```

```ts
import { piq } from 'piqit'
import { fileMarkdown } from 'piqit/resolvers'
import { z } from 'zod'

const posts = fileMarkdown({
  base: 'content/posts',
  path: '{year}/{slug}.md',
  frontmatter: z.object({
    title: z.string(),
    status: z.enum(['draft', 'published']),
    tags: z.array(z.string()),
  }),
  body: { raw: true, html: true, headings: true },
})

const rows = await piq
  .from(posts)
  .scan({ year: '2024' })
  .filter({ status: 'published' })
  .sort('params.slug', 'asc')
  .select('params.slug', 'frontmatter.title', 'body.html')
  .exec()
```

Design and write queries in cost order:

- `scan()` uses path-derived parameters and is cheapest. Encode common access dimensions in paths.
- `filter()` resolves candidate data such as frontmatter.
- `scan()` and `filter()` take exact values or operator objects, described below.
- `sort()` orders by a concrete dot-path; repeated sorts form a multi-key sort.
- `offset()` leaves out rows from the start, after sorting. `limit()` then caps the rest.
- `select()` is required and controls both result shape and materialisation work.
- `exec()` returns an array; `stream()` yields rows without collecting all results.

An operator object has exactly one test:

```ts
.filter({
  status: { in: ['draft', 'review'] },
  title: { contains: 'note', ignoreCase: true }, // also for equals, in and word
  summary: { word: 'art' },                      // not "party"
  priority: { gte: 2, lt: 5 },                   // gt, gte, lt, lte
  attachments: { exists: true },                 // not missing, null or empty list
  owner: { not: { contains: 'bot' } },           // a value or any other operator
})
```

- `not` is the exact opposite, so it also matches documents that lack the field.
- A list matches when any of its items does.
- Types are not converted in `filter()`. Dates in frontmatter are text, so compare them with text such as `'2026-10-01'`.
- Path params are text. A number as a bound compares them as numbers: `.scan({ year: { gte: 2024 } })`.
- An invalid constraint, or `undefined` in `filter()`, is an error.

Several fields in an object all have to match. Use a group when only some of them have to:

```ts
// From Acme, or an unpaid invoice
.filter({
  any: [
    { from: { contains: 'acme' } },
    { subject: { word: 'invoice' }, paid: false },
  ],
})
```

- `any` needs one item to match, and `all` needs every item to match. Items are objects of fields or other groups.
- A group cannot have other keys. `scan()` takes groups of params, and `filter()` takes groups of frontmatter fields.
- A group without items is an error, so check lists that your code creates.

Every query method returns a new query and does not change the original, so use the result: `query = query.filter(...)`. Repeated `scan()` and `filter()` calls all have to match, even those on the same field. Each call can match a different item of a list, so `.filter({ tags: 'a' }).filter({ tags: 'b' })` finds documents with both tags.

**Full docs:** [Quick start](https://raw.githubusercontent.com/djgrant/piq/main/docs/manual/quickstart.md) · [Query pipeline](https://raw.githubusercontent.com/djgrant/piq/main/docs/manual/query-pipeline.md) · [Recipes](https://raw.githubusercontent.com/djgrant/piq/main/docs/manual/recipes.md)

## Select fields and shape results

Selected dotted paths produce flat rows keyed by their final segment.

```ts
.select('params.slug', 'frontmatter.title')
// { slug: string, title: string }
```

Use object selection to choose output names or resolve final-segment collisions:

```ts
.select({
  postSlug: 'params.slug',
  postTitle: 'frontmatter.title',
})
```

Use namespace wildcards only when the complete payload is needed:

```ts
.select('params.*', 'frontmatter.*')
```

Do not select two paths with the same final segment in variadic form. piq reports this as a TypeScript error; alias them with object selection instead. A sort path need not be selected, but wildcard paths cannot be sort keys.

## Fetch one result

```ts
const maybePost = await piq
  .from(posts)
  .scan({ year: '2024', slug: 'hello-world' })
  .select('frontmatter.title', 'body.raw')
  .single()
  .exec()

const post = await piq
  .from(posts)
  .scan({ year: '2024', slug: 'hello-world' })
  .select('frontmatter.title', 'body.raw')
  .single()
  .execOrThrow()
```

`single().exec()` returns the first row after the offset, or `undefined`. `single().execOrThrow()` throws when no row exists.

## Choose a resolver

Use `fileMarkdown` for Markdown files in servers, scripts and builds. It exposes:

- `params.*` from `{placeholder}` values in the path, available during scan
- `frontmatter.*` typed by any Standard Schema-compatible schema. Documents are not validated when they are read
- optional `body.raw`, `body.html`, and `body.headings`
- `file.path` for the source path

```ts
const notes = fileMarkdown({
  base: 'notes',
  path: '{date}< {time}> - {subject} [{id}].md',
  frontmatter: z.object({ tags: z.array(z.string()) }),
  body: { raw: true },
})
```

Path patterns support named placeholders (`{slug}`), regex constraints (`{year:\d+}`), and non-nested optional segments (`<...>`).

Write a custom resolver for records in another place, such as a database. The resolver fetches the records, and piq filters, sorts, limits and selects:

```ts
import type { Resolver } from 'piqit'

const params = z.object({ id: z.string() })
const frontmatter = z.object({ from: z.string(), date: z.string() })
const record = z.object({ params, frontmatter })

const mail: Resolver<typeof params, typeof frontmatter, typeof record> = {
  schema: { scanParams: params, filterParams: frontmatter, result: record },
  // Every field that the records can have. Other fields in a query are errors
  fields: ['params.id', 'frontmatter.from', 'frontmatter.date'],
  async resolve(query) {
    const emails = await fetchEmails()
    return {
      records: emails.map(({ id, from, date }) => ({ params: { id }, frontmatter: { from, date } })),
      warnings: [], // optional. result() returns them as { rows, warnings }, and exec() only rows
    }
  },
}
```

- `query` has `fields`, `scan`, `filter`, `sort` and `limit`. Use them to fetch fewer records, or ignore them. Each record needs every field in `query.fields`.
- Never leave out a record that might match. In SQL, `NOT LIKE` leaves out null values, and `not` in piq matches them. In SQLite, `LIKE` and `lower()` only ignore the case of A to Z, so leave `ignoreCase` to piq. Only pass on a `not` when the database applies the test inside it exactly as piq does, and an `any` group when it can test every item.
- `scan` and `filter` can be a group. Check with `isGroup` from `piqit` before you read a field from them.
- Do not apply the offset. `query.limit` already includes it. Only stop at the limit after applying every constraint and the sort exactly as piq does.

Use `staticContent` for precompiled records in edge runtimes, Cloudflare Workers, or other environments without filesystem access:

```ts
import { staticContent } from 'piqit'

const posts = staticContent(precompiledPosts)
```

Compile complete content at build time with `fileMarkdown`, then import it and query through `staticContent` at runtime. Keep dates as text, because filters other than `not` and `exists` do not match `Date` objects.

**Full docs:** [Resolvers](https://raw.githubusercontent.com/djgrant/piq/main/docs/manual/resolvers.md) · [Package reference](https://raw.githubusercontent.com/djgrant/piq/main/docs/packages/piqit.md)

## Model access patterns deliberately

- Put frequently queried, high-cardinality values in the path so `scan()` can narrow without reading documents.
- Keep expensive body fields out of `select()` unless needed.
- Prefer explicit selections over wildcards to limit work and context size.
- Treat a single waterfall between related queries as acceptable, but avoid N+1 query loops; batch or remodel the resolver instead.
- Remember that piq provides no joins, writes, indexes, or hidden query planner. The resolver controls how a declared query is satisfied.
