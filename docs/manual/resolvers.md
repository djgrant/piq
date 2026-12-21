---
title: Resolvers
description: How resolvers provide data to piq queries
---

# Resolvers

A resolver fetches the records for a query. piq has two resolvers:

- [`fileMarkdown`](#filemarkdown) reads Markdown files.
- [`staticContent`](#staticcontent) queries data in memory.

You can write a [custom resolver](#custom-resolvers) for records in any other place, such as a database or an API.

## Records

A record groups its values into namespaces. This is an email message:

```typescript
{
  params: { id: '42' },
  frontmatter: { from: 'sam@acme.com', subject: 'Invoice', date: '2026-10-05' },
}
```

| Namespace | Values |
| --- | --- |
| `params` | What `scan()` tests. `fileMarkdown` takes them from the file path |
| `frontmatter` | What `filter()` tests |
| `body` | The content, such as `body.html`. [`search()`](./query-pipeline.md#text-search) looks in `body.raw` |
| `file` | Where the record came from, such as `file.path` |

A query refers to a value by its path, such as `frontmatter.from`.

## Custom resolvers

**The resolver fetches the records, and piq does the rest.** This resolver reads messages from a database:

```typescript
import { piq, type Resolver } from 'piqit'

interface MailRecord {
  params: { id: string }
  frontmatter: { from: string; subject: string; date: string }
}

const mail: Resolver<MailRecord> = {
  fields: ['params.id', 'frontmatter.from', 'frontmatter.subject', 'frontmatter.date'],

  async resolve() {
    const rows = await db.all('SELECT id, sender, subject, date FROM emails')
    return {
      records: rows.map((row) => ({
        params: { id: row.id },
        frontmatter: { from: row.sender, subject: row.subject, date: row.date },
      })),
    }
  },
}
```

- `MailRecord` gives TypeScript the type of a record, for the query and for `resolve`. If you already have a Zod schema of the record, use `Resolver<z.infer<typeof schema>>`. piq does not check the records against the type when a query runs.
- `fields` lists the path of every field that the records can have, because types do not exist when a query runs. A query that uses any other field is an error, and `frontmatter.*` selects the fields in this list. TypeScript reports a path that is not in `MailRecord`, but not a field that is missing from the list.
- `resolve` returns the records.

The resolver ignores the query here, but every query still returns the right rows. piq applies the scan, the filter and the search to the records, sorts them, keeps the [unique rows](./query-pipeline.md#unique-rows), applies the offset and the limit, and selects:

```typescript
const rows = await piq
  .from(mail)
  .filter({ from: { contains: 'acme' } })
  .sort('frontmatter.date', 'desc')
  .limit(10)
  .select('frontmatter.subject')
  .exec()
```

Filters do not convert types, and they compare dates as text. Return dates as text such as `'2026-10-05'`, because a `Date` object only matches `not` and `exists`.

### Fetching fewer records

Reading the whole table is slow when it is large. `resolve` receives the query, so that the database can do some of the work:

| Property | Value |
| --- | --- |
| `fields` | The path of each field that the query selects, filters, sorts by or passes to `uniqueBy()`, and of each field that piq [searches](#search-in-a-custom-resolver). Each record needs all of them |
| `scan`, `filter` | The [constraints](./query-pipeline.md#constraint-operators), or an empty object when there are none |
| `search` | The text to [search](#search-in-a-custom-resolver) for, or `undefined` |
| `sort` | A list of `{ path, direction }`, which is empty when the query does not sort |
| `limit` | The number of rows that the query needs, or `undefined`. It is always `undefined` when piq searches the records, and when the query uses `uniqueBy()` |

This version lets the database find the messages from one address:

```typescript
async resolve({ filter }) {
  const from = isGroup(filter) ? undefined : filter.from
  const rows =
    typeof from === 'string'
      ? await db.all('SELECT id, sender, subject, date FROM emails WHERE sender = ?', from)
      : await db.all('SELECT id, sender, subject, date FROM emails')
  // The rest is the same
}
```

The resolver only reads the form of the filter that it knows, which is a plain value for `from`. It fetches every message for any other filter, and piq then filters them.

**The resolver can return too many records, but must never leave out one that might match.** piq cannot notice a missing record. These mistakes are easy to make:

- **`not` in SQL.** `sender NOT LIKE '%acme%'` leaves out the rows where `sender` is null. `{ not: { contains: 'acme' } }` matches them. Add `OR sender IS NULL`.
- **A looser test inside `not`.** `LIKE` in SQLite ignores the case of the letters A to Z, so it finds more than `{ contains: 'acme' }` does. `NOT LIKE` then leaves out `ACME`, which `{ not: { contains: 'acme' } }` matches. Only pass on a `not` when the database applies the test inside it exactly as piq does.
- **Part of an `any` group.** When the database cannot test one of the items, leave the whole group to piq. You can ignore an item of an `all` group.
- **`ignoreCase` in SQLite.** piq ignores the case of every letter, but `LIKE` and `lower()` in SQLite only ignore the case of the letters A to Z. `LIKE '%émile%'` therefore leaves out `Émile`, which `{ contains: 'émile', ignoreCase: true }` matches. Leave constraints with `ignoreCase` to piq.
- **Accents in a scan.** Unicode can store `é` as one character, or as `e` and an accent. A scan treats both forms as the same text, because piq converts them to the first form, NFC. `WHERE id = ?` in a database only finds the form that it receives. Store params in NFC and pass `text.normalize('NFC')` to the database, or leave the scan to piq.
- **Missing fields.** When the query uses a field in `fields` that a record does not return, piq treats the value as missing.
- **The limit.** See below.

### Groups in a custom resolver

`scan` and `filter` can be a [group](./query-pipeline.md#groups), such as `{ any: [...] }`. TypeScript does not let a resolver read a field before it has checked for a group with `isGroup`, which `piqit` exports.

A resolver can ignore a group, because piq applies it. When a query calls `filter()` several times, the resolver receives one object if the calls test different fields. If they test the same field, or if one of them is a group, it receives an `all` group with the calls as its items. `scan()` works the same way.

### Search in a custom resolver

A query can [search](./query-pipeline.md#text-search) the records, and either piq or the resolver can do it.

**To let piq search,** return the text of each record in `body.raw`, and add it to `fields`:

```typescript
interface MailRecord {
  params: { id: string }
  frontmatter: { from: string; subject: string; date: string }
  body: { raw: string }
}

const mail: Resolver<MailRecord> = {
  fields: ['params.id', 'frontmatter.from', 'frontmatter.subject', 'frontmatter.date', 'body.raw'],

  async resolve({ fields }) {
    // Bodies are large, so only read them when the query needs them
    const body = fields.includes('body.raw') ? ', body' : ''
    const rows = await db.all(`SELECT id, sender, subject, date${body} FROM emails`)
    return {
      records: rows.map((row) => ({
        params: { id: row.id },
        frontmatter: { from: row.sender, subject: row.subject, date: row.date },
        body: { raw: row.body ?? '' },
      })),
    }
  },
}
```

- piq searches the params, the frontmatter fields and `body.raw`. When the query has a search, the `fields` that `resolve` receives include all of them.
- A search is an error when the resolver does not list `body.raw`. piq finds this before it calls `resolve`.
- A record without text in `body.raw` is an error, because piq would otherwise miss matches. Return empty text for a record that has no body.
- Return plain text if you can. Formatting such as `<b>door</b> code` splits the phrase `"door code"`.

**To use a search of your own,** such as the search of an email service, set `searches: true` on the resolver:

```typescript
const mail: Resolver<MailRecord> = {
  fields: ['params.id', 'frontmatter.from', 'frontmatter.subject', 'frontmatter.date'],
  searches: true, // ← `resolve` has to apply every search

  async resolve({ search, fields }) {
    const emails = search === undefined ? await listEmails(fields) : await searchEmails(search, fields)
    return { records: emails }
  },
}
```

- piq does not search these records, because it cannot check the result of another search. It still applies the scan, the filter, the sort, `uniqueBy()`, the offset and the limit.
- The other search can have different rules, such as finding `doors` for `door`.
- `fields` only includes `body.raw` when the query uses it outside the search, such as in `select()`, so you do not have to fetch bodies that the query does not use. The resolver does not need a `body.raw` field at all.

`searches` applies to every query of a resolver. If an app needs both kinds of search, create a resolver for each of them. A function can create both:

```typescript
const createMail = (searches: boolean): Resolver<MailRecord> => ({
  fields: ['params.id', 'frontmatter.from', 'frontmatter.subject', 'frontmatter.date', 'body.raw'],
  searches,
  async resolve({ search, fields }) {
    // When piq searches, the email service has to return every email
    const text = searches ? search : undefined
    return { records: text === undefined ? await listEmails(fields) : await searchEmails(text, fields) }
  },
})
```

### Offset and limit in a custom resolver

**A resolver must not apply the offset.** piq does this, so the resolver does not receive the offset. Its `limit` is the sum of the offset and the limit. For `.offset(100).limit(50)` it is 150, and piq then leaves out the first 100 rows.

A resolver can ignore `limit`. It can only stop at the limit when it has applied every constraint and the whole sort exactly as piq does, and its own search if it has `searches: true`. Otherwise, the records that it leaves out could be the ones that the query needs. For example, a database that ignores case when it sorts would return the wrong first 10 rows.

**With `uniqueBy()`, `limit` is `undefined`.** piq keeps the first record for each value, and the resolver cannot know how many records piq leaves out. The resolver has to return every record that might match. It does not receive `uniqueBy`, only the fields in `fields`.

Records that tie on every sort key keep the order in which the resolver returned them. Without a sort, all of them do.

### Warnings and errors

A resolver can return warnings with its records, such as when it could not load some of them:

```typescript
return { records, warnings: ['3 emails could not be loaded'] }
```

`exec()` only returns the rows. Use `result()` to get the warnings too:

```typescript
const { rows, warnings } = await piq.from(mail).select('frontmatter.subject').result()
```

An error that `resolve` throws fails the query.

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
- Scan values come from path placeholders. piq does not list a directory when its name gives a param that the scan rules out, with any of the [operators](./query-pipeline.md#constraint-operators). This works for directories [before the first optional part](./query-pipeline.md#constraints-in-scan) of the path. Params in file names are checked against each matched path without opening the file.
- Filter checks frontmatter fields with the same operators.
- [`search()`](./query-pipeline.md#text-search) looks in the params, the frontmatter and the whole body, also when the `body` option does not expose it.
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
- [`search()`](./query-pipeline.md#text-search) looks in each item's `params`, `frontmatter` and `body.raw`. An item without text in `body.raw` is an error, so export it with `body: { raw: true }` in `fileMarkdown`.
- Store dates in `frontmatter` as text, such as `'2026-10-05'`. A real `Date` object only matches `not` and `exists`.

Use `staticContent` when filesystem access is unavailable, usually by building a dataset with `fileMarkdown` at build time and importing it into an edge runtime.
