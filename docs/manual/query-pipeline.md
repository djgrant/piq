---
title: Query Pipeline
description: How piq's layered query chain works
---

# Query Pipeline

`piq` executes queries in ordered stages. Each stage narrows or reshapes the result set, and the chain shows which work happens before execution.

## Cost Model

The query builder uses these stages:

1. `scan()` narrows the candidate set with path-derived parameters. This is the cheapest stage.
2. `filter()` checks resolved data such as frontmatter fields. This stage requires loading candidates.
3. `search()` looks for words in the whole document. This stage also reads the body of every candidate.
4. `select()` declares which fields to extract and which namespaces to materialize.
5. `exec()` or `stream()` executes the query and returns rows.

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

`scan()` and `filter()` take the same kinds of constraint. A plain value, such as `'published'`, matches exactly that value. An object matches in other ways:

| Constraint | Matches |
| --- | --- |
| `{ equals: 'published' }` | The same as the plain value |
| `{ in: ['draft', 'review'] }` | Any of the values |
| `{ contains: 'note' }` | Text that includes `note`, such as `keynotes` |
| `{ word: 'art' }` | Text that includes the whole word, so `modern art` but not `party` |
| `{ gte: 2, lt: 5 }` | Values from 2 up to, but not including, 5 |
| `{ exists: true }` | Fields that have a value. `false` matches fields that are missing, null or an empty list |
| `{ not: 'draft' }` | Everything that the value or object inside it does not match |

An object has exactly one of these tests. For example, this collection stores email messages:

```typescript
const messages = fileMarkdown({
  base: 'mail',
  path: '{year}/{date} - {from} - {subject}.md',
  frontmatter: z.object({
    to: z.array(z.string()),
    size: z.number(),
    attachments: z.array(z.string()).optional(),
  }),
})
```

This query finds large messages with attachments that arrived in the autumn and were not sent by a machine:

```typescript
.scan({
  date: { gte: '2026-09-01', lt: '2026-12-01' },
  from: { not: { contains: 'noreply' } },
})
.filter({
  size: { gt: 1_000_000 },
  attachments: { exists: true },
})
```

TypeScript only accepts constraints that suit the field. `size` is a number, so `{ contains: '1' }` is a compile-time error.

### Ignoring case

Matching is case-sensitive. Add `ignoreCase: true` beside `equals`, `in`, `contains` or `word` to compare text without regard to case:

```typescript
.scan({
  from: { equals: 'alice@example.com', ignoreCase: true },  // matches Alice@Example.com
  subject: { word: 'kickoff' },                             // still case-sensitive
})
```

To use it with `not`, put it inside: `{ not: { contains: 'noreply', ignoreCase: true } }`.

### Ranges

`gt` and `gte` set a lower bound, and `lt` and `lte` set an upper bound. `gte` and `lte` include the bound itself. A range can have one lower bound, one upper bound, or both.

Numbers compare with numbers, and text compares with text in the order that `sort()` uses. This order suits dates that start with the year, such as `2026-10-01`.

piq does not convert frontmatter to match its schema, so dates stay as text. Filter a `z.date()` field with text too:

```typescript
.filter({ sent: { gte: '2026-10-01' } })
```

In text order, `2026-10-05T09:00` comes after `2026-10-05`, because longer text comes after the text that it starts with. `{ lte: '2026-10-05' }` therefore leaves out messages that were sent during October 5. To include that day, use `lt` with the next day:

```typescript
.filter({ sent: { gte: '2026-10-01', lt: '2026-10-06' } })
```

A bound that is `undefined` is an error. When a bound is optional, choose between two ranges:

```typescript
.filter({ sent: end === undefined ? { gte: start } : { gte: start, lt: end } })
```

### Missing fields

`not` is the exact opposite of the constraint inside it, so it also matches documents that lack the field. `{ status: { not: 'draft' } }` returns documents without a `status`.

### Lists

A constraint matches a list when it matches any of the items. With `to: [sam, alex]` in the frontmatter:

| Constraint on `to` | Matches | Why |
| --- | --- | --- |
| `'sam'` | Yes | One of the items is equal |
| `{ contains: 'al' }` | Yes | `alex` includes it |
| `{ not: 'sam' }` | No | `'sam'` matches the list, and `not` is the opposite |

A single item has to be within both bounds of a range. `[1, 9]` does not match `{ gt: 3, lt: 6 }`.

### Whole words

`word` takes a word or a phrase. The text that it finds cannot have a letter or a number directly before or after it. Punctuation does end a word, so `{ word: 'art' }` matches `art-house` and `snake_art`.

Chinese, Japanese and Thai are written without spaces, so a word can start or end beside any character in these scripts.

### Groups

When `filter()` receives several fields, all of them have to match. Use a group to find documents that match only some of the constraints. This query finds messages from Acme, and messages with “invoice” in the subject:

```typescript
.scan({
  any: [
    { from: { contains: 'acme' } },
    { subject: { word: 'invoice', ignoreCase: true } },
  ],
})
```

| Group | Matches |
| --- | --- |
| `{ any: [...] }` | When at least one item in the list matches |
| `{ all: [...] }` | When every item in the list matches |

Each item is an object of fields, or another group. When an item has several fields, all of them have to match. This filter finds large messages, and messages to Sam that have an attachment:

```typescript
.filter({
  any: [
    { size: { gt: 1_000_000 } },
    { to: 'sam', attachments: { exists: true } },
  ],
})
```

- A group in `scan()` only contains params, and a group in `filter()` only contains frontmatter fields. `fileMarkdown` does not open the files that a group in `scan()` rules out.
- A field can also be called `any` or `all`. piq only reads these names as a group when their value is a list, so `{ any: 'x' }` tests a field.
- A group cannot have other keys. To add a constraint that always has to match, call `filter()` again.

### Repeated calls

You can call `scan()` and `filter()` several times, and all of the calls have to match. This is useful when a part of the query is optional. Each method returns a new query and leaves the original as it was, so assign the result:

```typescript
let query = piq.from(messages).filter({ to: 'sam' })
if (onlyLarge) query = query.filter({ size: { gt: 1_000_000 } })
```

Calls on the same field also all have to match. A later call never replaces an earlier one:

```typescript
.filter({ to: 'sam' })
.filter({ to: 'alex' })  // messages to both Sam and Alex
```

For a list such as `to`, each call can match a different item. `.filter({ n: { gt: 3 } }).filter({ n: { lt: 6 } })` therefore matches the list `[1, 9]`, although the range `{ n: { gt: 3, lt: 6 } }` does not.

Several queries can start from the same one, as they do not affect each other:

```typescript
const toSam = piq.from(messages).filter({ to: 'sam' })
const large = toSam.filter({ size: { gt: 1_000_000 } })
const withFiles = toSam.filter({ attachments: { exists: true } })  // also finds small messages
```

### Constraints in `scan()`

`fileMarkdown` checks scans against path params without opening any files. When a param is in a directory's name, piq tests the name before it lists the directory. A directory that the scan rules out is not listed, and this works with every constraint:

```typescript
// Path: '{mailbox}/{date}/{slug}.md'
.scan({
  mailbox: { contains: 'inbox', ignoreCase: true },
  date: { gte: '2024-03-01', lt: '2024-04-01' },
})
```

This query lists the base, and each mailbox whose name contains `inbox`. In those mailboxes, it lists only the date directories in March 2024.

Params in a file's name are tested on each file after its directory is listed.

An optional part of the path, in `<` and `>`, changes which directory names piq can test. For example, a path that matches `<{lang}/>{year}/{slug}.md` can start with a language or a year. piq only knows which one it is when it has the whole path. It therefore only tests the names of the directories before the first optional part:

| Path | Directory names that piq tests |
| --- | --- |
| `{year}/{month}/{slug}.md` | `{year}` and `{month}` |
| `{year}/<{month}/>{slug}.md` | `{year}` |
| `{year}/{date}< {time}>/{slug}.md` | `{year}` |
| `<{lang}/>{year}/{slug}.md` | None |

A directory name that piq does not test can still be ruled out by an exact, case-sensitive value, such as `{ month: '01' }` or `{ month: { equals: '01' } }`. With any other constraint, piq lists the directory and tests the path of each file in it.

A param's own regex can also prevent these tests. When the regex can match `/`, as in `{folder:.+}/<{year}/>{slug}.md`, `{folder}` can take the place of the optional directory. piq then tests no directory names for that path. Write `{folder:[^/]+}` to avoid this.

Path params are always text. When a bound is a number, piq reads the param as a number:

```typescript
.scan({ year: { gte: 2024 } })    // compares numbers, so 9 is less than 10
.scan({ year: { gte: '2024' } })  // compares text, so '9' is greater than '10'
```

### Invalid constraints

An invalid constraint throws an error when the query runs, even if the collection is empty. Examples are an unknown name such as `{ contain: 'x' }`, two tests in the same object, and a range with a number and text as its bounds. Without this check, a typo would return the wrong rows.

`undefined` is also an error as a filter, a test or a bound, because ignoring it would return documents that the filter should leave out. In `scan()`, a whole constraint that is `undefined` is ignored.

The conditions have to be a plain object. A `Map` or an instance of a class is an error.

A group without items is an error, so check that a list which your code creates is not empty. An item of `any` without a constraint, such as `{}`, is an error too, because it would make the group match everything.

With `fileMarkdown`, a scan on a param that the path pattern does not have is an error too. `staticContent` has no path pattern, so it treats the param as missing from every item.

piq checks constraints before it calls a [custom resolver](./resolvers.md#custom-resolvers), so the resolver only receives valid ones. A query that uses a field which the resolver does not list is an error too.

## Text Search

`search()` finds documents that contain every word of a text, in any order. This query finds the messages from Acme that mention a door code:

```typescript
.scan({ from: { contains: 'acme' } })
.search('door code')
```

A search looks in these places, and each word can be in a different one:

- Every param.
- Every frontmatter field that is text or a list of text.
- The body as it is written. You do not have to select the body, or expose it with the `body` option of `fileMarkdown`.

Double quotes find a phrase, which is words beside each other in the same order:

| Search | Text | Matches | Why |
| --- | --- | --- | --- |
| `'door code'` | `The code for the door` | Yes | Both words are in the text |
| `'"door code"'` | `The code for the door` | No | The phrase is not in the text |
| `'"door code"'` | `door`, a line break, `code` | Yes | A space in a phrase matches any spaces and line breaks |
| `'"door code"'` | `Door code.` | Yes | A search ignores case, and punctuation ends a word |
| `'door'` | `Two doors` | No | A search finds [whole words](#whole-words), like the `word` constraint |
| `'code,'` | `The code` | No | Punctuation in the search is part of the word |

**Formatting can split a phrase.** `"door code"` does not match `The **door** code`, because the body is searched as it is written. Search for the words without quotes to find this document too.

- `scan()`, `filter()` and `search()` all have to match. A search cannot be in a group.
- Repeated `search()` calls all have to match too.
- Only straight double quotes (`"`) find a phrase. Phones and Macs often type curly quotes (`“` and `”`), which are part of the word beside them, so replace them in text that a person types.
- Numbers and booleans in frontmatter are not searched. Use `filter()` for those.
- Files without frontmatter are searched too. They are still an error when the query also uses a frontmatter field in another place, such as the filter or the sort. A file that starts with a `---` line and has no closing one is always an error.
- piq has no search index, and does not rank the results. Use `sort()` to order them.

### Cost of a search

`fileMarkdown` reads every file that is left after the scan, so add a `scan()` to read fewer files. A search can also [stop early](#stopping-early). This query reads the newest messages until it has found 10:

```typescript
.search('door code')
.sort('params.date', 'desc')
.limit(10)
```

On 10,000 messages of 2,000 bytes and an Apple M1 Pro, a search of every message took 130 ms, and the latest 10 matches took 9 ms. The files were in the operating system's cache.

### Invalid searches

These searches throw an error when the query runs:

- A text without any words, such as `''`.
- A phrase without any words, such as `'""'`.
- A double quote that is not closed, such as `'5" pipe'`.

Text that a person types can have any of these mistakes. This code searches for its words, and ignores the quotes:

```typescript
const words = input.replaceAll('"', ' ').trim()
if (words) query = query.search(words)
```

## Sorting, Offset and Limit

`sort()` orders results by a concrete dot-path. After sorting, `offset()` leaves out rows from the start, and then `limit()` caps the row count.

```typescript
// The five most recent published posts
.filter({ status: 'published' })
.sort('params.date', 'desc')
.limit(5)
.select('params.slug', 'frontmatter.title')
```

- Direction is `'asc'` by default.
- Chain `sort()` calls for multi-key sorts; earlier keys take precedence.
- A sort key does not need to appear in the select. The row only has the fields that you select.
- Wildcard paths such as `frontmatter.*` are not valid sort keys.
- Numbers come first and compare numerically. Everything else compares as strings. Missing and null values sort last in both directions.
- With `fileMarkdown`, rows that tie on every sort key come back in file path order. With other resolvers, they keep the order of the records.

### Pages of rows

Use `offset()` and `limit()` together to return one page of the results:

```typescript
// The third page of 50 posts
.sort('params.date', 'desc')
.offset(100)
.limit(50)
```

An offset past the last row returns no rows. `single()` returns the first row after the offset.

### Stopping early

`fileMarkdown` can stop before it has read every file when the query has a `limit()` and its first sort key is a `params` field or `file.path`. It reads files in sort order and stops once it has enough rows for the offset and the limit together. `single()` counts as a limit of one.

```typescript
// Opens only the newest files, until it finds an invoice
.filter({ kind: 'invoice' })
.sort('params.date', 'desc')
.limit(1)
```

When the first sort key is a whole directory name, `fileMarkdown` also stops listing directories once the limit is met. With files stored as `{year}/{date} - {slug}.md`, sorting by `params.year` and then `params.date` lists only the newest years. Sorting by `params.date` alone lists every year, because the resolver does not know that the two are related.

With a `limit()`, `fileMarkdown` does not read the bodies of the rows that an offset leaves out, unless the query sorts by the body or has to search them.

When a query has no `filter()` or `search()`, and only sorts by `params` and `file.path`, `fileMarkdown` does not open the files of these rows at all. This is also true without a `limit()`, but not when [`limitBy()`](#per-group-limits) uses a field in the document.

If the first sort key is a frontmatter field, every file that matches the scan must be read.

A file with malformed frontmatter causes an error only if the query reads it. A query that stops early can therefore succeed even though a later file is malformed.

## Summaries

Count messages from each sender and show the ten most frequent senders who sent more than ten messages.

```typescript
const senders = await piq.from(emails)
  .groupBy('params.from_address')
  .count()
  .min({ first: 'params.date' })
  .max({ last: 'params.date' })
  .having({ count: { gt: 10 } })
  .sort('count', 'desc')
  .limit(10)
  .exec()
```

Each row contains `from_address`, `count`, `first` and `last`. Without aliases, the last two fields would be `min_date` and `max_date`. Use `.groupBy({ sender: 'params.from_address' })` to rename the group field too. Duplicate output names are errors.

- `groupBy('params.from_address', 'params.date')` returns each distinct pair. This gives daily groups when the date field contains a calendar date. Timestamps group by their exact value.
- `count()` counts all matching documents. With no grouping, `await piq.from(emails).count().exec()` returns an array such as `[{ count: 1280 }]`.
- `min(path)` and `max(path)` use scalar sort order. `sum(path)` and `avg(path)` require numbers. File path parameters are text.
- All field aggregates skip missing and null values. With no values, `sum` returns zero and the others return null. With no matching documents, a grouped query returns an empty array.
- Use `scan`, `filter` and `search` to decide which documents to include. Use `having` with filter operators on aggregate names to decide which groups to keep.
- Sort by a group path or an aggregate output name. Group paths in ascending order break ties and give the default order. Offset and limit apply to the resulting summaries.
- Leave out `select` and `limitBy`. Use [per-group limits](#per-group-limits) when you want the original documents.

A summary examines all matches even with a positive limit. With `--limit 0`, the filesystem engine validates the query and returns no rows without reading documents. Counting by path opens no files when every field comes from the path and the query has no filter or search. piq updates a running result for each group.

## Per-group limits

`limitBy(path, n)` keeps up to `n` rows per value. Use a positive integer. The sort decides which row is the first. Take this collection of releases, with files stored as `{package}/{version}.md`:

| `params.package` | `params.version` | `frontmatter.date` | `frontmatter.status` |
| --- | --- | --- | --- |
| `cli` | `1.0.0-beta.1` | `2026-03-10` | `beta` |
| `core` | `1.1.0` | `2026-03-02` | `stable` |
| `core` | `2.0.0-beta.1` | `2026-02-20` | `beta` |
| `cli` | `0.9.0` | `2026-02-01` | `stable` |

This query returns the latest release of each package:

```typescript
.sort('frontmatter.date', 'desc')
.limitBy('params.package', 1)
.select('params.package', 'params.version')
// { package: 'cli', version: '1.0.0-beta.1' }
// { package: 'core', version: '1.1.0' }
```

- The rows stay in the order of the sort.
- The query needs a `sort()`, and is an error without one. Rows that tie in the sort are in file path order, so add another sort key if a different one of them should be kept.
- Text sorts by its characters, so version `1.9.0` sorts after `1.10.0`. Sort by a date to find the latest release.
- With a limit of one, `limitBy()` keeps the first row for each combination of their values. `.limitBy(['params.package', 'frontmatter.status'], 1)` returns the latest stable release and the latest beta of each package. Use one array for multiple fields.
- You do not have to select the fields.
- Wildcards such as `params.*` are an error, and so is a param that the path pattern does not have. `staticContent` has no path pattern, so it treats the param as missing from every item.
- Values have to be equal, including their type and case. Lists are equal when they have the same items in the same order, so `limitBy()` does not look at each item of a list.
- In `staticContent` and custom resolvers, an object such as a `URL` is compared by its text. A `Map`, a `Set` or an instance of a class without its own `toString()` is an error.

### Order of the steps

It does not matter where you call `limitBy()` in the chain. piq always applies these steps in this order:

1. `scan()`, `filter()` and `search()`
2. `sort()`
3. `limitBy()`
4. `offset()` and `limit()`

With a per-group limit of one, `.limit(10)` returns 10 packages.

**The filter runs before `limitBy()`, so it changes which row is the first.** This query returns the latest beta of each package. `core` is in the result, although its latest release is stable:

```typescript
.filter({ status: 'beta' })
.sort('frontmatter.date', 'desc')
.limitBy('params.package', 1)
// cli 1.0.0-beta.1, core 2.0.0-beta.1
```

To find the packages whose latest release is a beta, filter the rows that the query returns:

```typescript
const latest = await piq
  .from(releases)
  .sort('frontmatter.date', 'desc')
  .limitBy('params.package', 1)
  .select('params.package', 'params.version', 'frontmatter.status')
  .exec()

const betas = latest.filter((release) => release.status === 'beta')
// cli 1.0.0-beta.1
```

Do not use `limit()` in this query, because it would apply before your own filter.

### Documents without the field

Documents where the field is missing or null all have the same value, as in SQL. Only the first of them is kept. Use `exists` to leave them out:

```typescript
// The latest message of each thread, without messages that are not in a thread
.filter({ thread: { exists: true } })
.sort('frontmatter.date', 'desc')
.limitBy('frontmatter.thread', 1)
```

`{ exists: true }` also leaves out documents where the field is an empty list. For a param in an optional part of the path, use `exists` in `scan()`.

### Cost of per-group limits

The number of files that `fileMarkdown` opens depends on where the fields come from:

| Sort and group fields | Files that it opens |
| --- | --- |
| All of them are `params` or `file.path` | Up to the requested number of files per value. When a filter or a search rejects the file, it opens more files of that value, in groups that get larger, until enough files match. With a `limit()`, it stops when it has enough rows |
| The first sort key is a param, and another field is in the document | Every file that is left after the scan. With a `limit()`, it [stops early](#stopping-early) |
| The first sort key is in the document | Every file that is left after the scan |

In the last two cases, a query without a `limit()` that selects a body opens the files of the remaining rows a second time, to read their bodies.

Put the field and the date in the path if you often need the latest document of each group, such as `{package}/{date} {version}.md`.

These are the times to find the latest message of each group in 10,000 messages of 2,000 bytes, on an Apple M1 Pro. The group is a param, and the files were in the operating system's cache:

| Query | Sort by params | Sort by frontmatter |
| --- | --- | --- |
| Latest message from each of 6 senders | 6 files, 11 ms | 10,000 files, 111 ms |
| Latest message of each of 1,826 days | 1,826 files, 32 ms | 10,000 files, 112 ms |
| Latest message of each of the latest 10 days, with `.limit(10)` | 10 files, 11 ms | 10,000 files, 119 ms |

The queries in the first column also select the subject from the frontmatter. Without it, the query for the senders does not open any files. About 7 ms of each query is for listing the files and matching their paths.

## Execution Notes

- Document queries require `select()` before `exec()`.
- Repeated `scan()`, `filter()` and `search()` calls all have to match, even those on the same field.
- `result()` returns `{ rows, warnings }`, where `warnings` is a list of messages from a [custom resolver](./resolvers.md#warnings-and-errors). `exec()` returns only the rows.
- `single().exec()` returns the first row after the offset, or `undefined`.
- `single().execOrThrow()` throws if zero rows are returned.
