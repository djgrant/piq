---
title: CLI
description: Query collections from the command line
---

# CLI

`piq` is a command for querying collections from the command line. It exists so that agents and scripts can pull specific fields from a document collection on demand, instead of maintaining index files or improvising extraction scripts.

The native command can query files directly. It starts the appropriate runtime to load a config written in TypeScript, JavaScript, Swift or Python, and to query custom resolvers. It caches collection definitions between runs.

Run `piq skill` to print the bundled agent skill. This command does not require a `piq.config.ts`, so the skill can be loaded before working in a configured project.

## Setup

On macOS or Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/djgrant/piq/main/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/djgrant/piq/main/install.ps1 | iex
```

The script checks the download and puts `piq` in `~/.local/bin`, or in `%LOCALAPPDATA%\piq\bin` on Windows. Set `PIQ_INSTALL_DIR` to choose another directory, and `PIQ_VERSION` to choose a version other than the latest. The downloads are also on [GitHub Releases](https://github.com/djgrant/piq/releases).

`piq` runs on macOS, on Linux with glibc 2.34 or later, and on 64-bit Windows.

Then add the packages that a TypeScript config imports to your project:

```bash
npm install piqit zod
```

Declare collections in a `piq.config.ts` at the root of your project. The CLI finds the nearest config by walking up from the working directory, and resolves relative `base` paths against the config's directory.

```typescript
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
        status: z.enum(['draft', 'published']).describe('draft or published'),
      }),
    }),
  },
})
```

### Values From Outside the Config

`piq` loads a TypeScript config once and saves the collections in your user cache directory. It loads the config again when the config, a local file it imports, or the lockfile changes.

`piq` cannot see other things that the config depends on, such as environment variables. Declare them as `inputs`:

```typescript
import { defineConfig, env } from 'piqit/config'

export default defineConfig({
  inputs: { mailDir: env('MAIL_DIR') },
  load: ({ mailDir }) => ({
    collections: {
      mail: fileMarkdown({ base: mailDir ?? 'mail', path: '{date} - {subject}.md', frontmatter }),
    },
  }),
})
```

- `env(name)` is a variable's value, or `undefined` when it is not set.
- `file(path)` is the text of a file, relative to the config.
- A config that reads `process.env` directly still works, but it is loaded for every command.
- `--no-cache` loads the config again.

### Python Configs

Install the Python SDK in your project's environment. In `piq.config.py`, assign the collections to `config`.

```python
import os

from piqit import Collection, define_config, env

posts = Collection(
    base=os.getenv("POSTS_DIR", "content/posts"),
    path="{year}/{slug}.md",
    fields=["title", "status"],
)
config = define_config(posts=posts, inputs=[env("POSTS_DIR")])
```

Run `piq posts --select params.slug,frontmatter.title` from the project. Relative paths start at the config's directory. You can also register a `Resolver` with `define_config`. Each query against that resolver starts Python.

The CLI searches upwards for the nearest config. Within a directory it checks `piq.config.ts`, `piq.config.js`, `piq.config.swift`, `piq.config.py`, then `piq.json`. Use `--config path/to/piq.config.py` to choose explicitly.

Set `PIQ_PYTHON` to an interpreter path to override automatic selection. Otherwise the CLI uses the active `VIRTUAL_ENV`, then `.venv` beside the config, then `python3` on PATH (`python.exe` on Windows).

The CLI tracks the config and imported modules under the project directory. Declare other dependencies with `inputs`. Import `env` and `file` from `piqit` and pass entries such as `env("POSTS_DIR")` or `file("settings.toml")`. Read the values yourself in the config. If you leave out a dependency, the CLI may reuse stale settings. Use `--no-cache` to force a fresh load.

### Other Config Languages

A project can use `piq.json` or `piq.config.swift` instead. These do not need Node.js or Bun.

```json
{
  "collections": {
    "posts": {
      "base": "content/posts",
      "path": "{year}/{slug}.md",
      "fields": ["title", "status"]
    }
  }
}
```

```swift
import PiqConfig

struct Post: Decodable {
    let title: String
    let status: String
}

Piq.configure { inputs in
    [
        "posts": try .markdown(
            base: inputs.env("POSTS_DIR") ?? "content/posts",
            path: "{year}/{slug}.md",
            frontmatter: Post.self
        )
    ]
}
```

In `piq.json`, a field can be an object that says more about it. Only `name` is required:

```json
{ "name": "status", "type": "string", "optional": true, "description": "draft or published" }
```

`type` is `string`, `number`, `boolean`, `array` or `object`. Leave it out for other values, such as dates. These details appear in `piq <collection> --schema`. `piq` does not check documents against them.

A Swift config gets types and optional fields from the struct. Pass descriptions to `.markdown` by field name, such as `descriptions: ["status": "draft or published"]`.

A Swift config needs the Swift toolchain. It must be a single file, and enums used as field types must be `CaseIterable`.

## Discovering Collections

`piq` with no arguments lists collections and their queryable fields. `piq <collection> --schema` shows one collection.

```
$ piq posts --schema
posts
  scan:   year, slug
  filter: title, status
  select: params.year, params.slug, frontmatter.title, frontmatter.status, file.path

fields:
  title   string
  status  string  draft or published
```

Filter fields are listed when the frontmatter schema is a Zod object; other schemas fall back to `frontmatter.*`.

Types and descriptions need Zod 4.2 or later. The descriptions come from `.describe()`, such as `z.enum(['draft', 'published']).describe('draft or published')`.

## Querying

Flags mirror the query builder stages directly.

```bash
piq posts \
  --scan year=2024 \
  --filter status=published \
  --sort params.slug:desc \
  --limit 5 \
  --select params.slug,frontmatter.title
```

| Flag | Builder equivalent | Notes |
| --- | --- | --- |
| `--scan k[:op]=v` | `.scan({ k: ... })` | Repeatable; see [Operators](#operators) |
| `--filter k[:op]=v` | `.filter({ k: ... })` | Repeatable; see [Operators](#operators) |
| `--search text` | `.search('text')` | Repeatable; see [Text Search](#text-search) |
| `--select a,b` | `.select('a', 'b')` | Required for document queries |
| `--select file.path` | `.select('file.path')` | Source path of each record |
| `--sort path:desc` | `.sort('path', 'desc')` | Repeatable; direction defaults to `asc` |
| `--group-by a,b` | `.groupBy('a', 'b')` | Repeatable, see [Summaries](#summaries) |
| `--count` | `.count()` | Count matching documents |
| `--min path`, `--max path` | `.min(path)`, `.max(path)` | Smallest and largest scalar values |
| `--sum path`, `--avg path` | `.sum(path)`, `.avg(path)` | Sum and arithmetic mean |
| `--having count:gt=10` | `.having({ count: { gt: 10 } })` | Filter aggregate results |
| `--limit-by a,b:3` | `.limitBy(['a', 'b'], 3)` | Requires `--sort`, see [Per-group limits](#per-group-limits) |
| `--offset n` | `.offset(n)` | Leaves out the first `n` rows, after sort and limit-by |
| `--limit n` | `.limit(n)` | Applied after sort, limit-by and offset |

`--scan` and `--filter` also take a [JSON object](#json-objects-and-groups).

### Operators

`--scan` and `--filter` take a constraint in the form `field:op=value`. Without an operator, `field=value` is an exact match.

| Flag | Builder equivalent |
| --- | --- |
| `--filter status=draft` | `.filter({ status: 'draft' })` |
| `--filter status:eq=draft` | `.filter({ status: 'draft' })` |
| `--filter status:ieq=Draft` | `.filter({ status: { equals: 'Draft', ignoreCase: true } })` |
| `--filter title:contains=Release` | `.filter({ title: { contains: 'Release' } })` |
| `--filter title:icontains=release` | `.filter({ title: { contains: 'release', ignoreCase: true } })` |
| `--filter title:word=art` | `.filter({ title: { word: 'art' } })` |
| `--filter title:iword=art` | `.filter({ title: { word: 'art', ignoreCase: true } })` |
| `--filter status:in=draft,review` | `.filter({ status: { in: ['draft', 'review'] } })` |
| `--filter status:iin=Draft,Review` | `.filter({ status: { in: ['Draft', 'Review'], ignoreCase: true } })` |
| `--filter priority:gt=2` | `.filter({ priority: { gt: 2 } })` |
| `--filter priority:gte=2` | `.filter({ priority: { gte: 2 } })` |
| `--filter priority:lt=2` | `.filter({ priority: { lt: 2 } })` |
| `--filter priority:lte=2` | `.filter({ priority: { lte: 2 } })` |
| `--filter tags:exists=true` | `.filter({ tags: { exists: true } })` |
| `--filter status:not=draft` | `.filter({ status: { not: 'draft' } })` |
| `--filter title:not:contains=Release` | `.filter({ title: { not: { contains: 'Release' } } })` |

- `word` matches a whole word or phrase, so `art` does not match `party`.
- `exists=false` matches documents where the field is missing, null or an empty list.
- `not` goes in front of any other operator. It also matches documents without the field.

Every `--scan` and `--filter` has to match, also when several of them test the same field. This query finds messages from October 1 up to and including December 15:

```bash
piq messages \
  --filter date:gte=2026-10-01 \
  --filter date:lt=2026-12-16 \
  --select file.path
```

When a field is a list, a different item can match each flag. `--filter tags=alpha --filter tags=beta` therefore finds documents with both tags.

Each operator applies to one flag only. For example, this search ignores case for the sender and subject, which come from the file name, but matches the `labels` frontmatter field exactly:

```bash
piq messages \
  --scan from:ieq=alice@example.com \
  --scan subject:icontains=kickoff \
  --filter labels:contains=inbox \
  --select params.subject,file.path
```

The operators only use letters, `:` and `=`, so constraints do not need shell quoting unless the value contains spaces or other characters the shell interprets.

Values are parsed as follows:

- `--filter` converts `eq`, `ieq`, `in` and `iin` values of `true`, `false`, `null` and numbers to JSON values, so `--filter priority=3` matches the number `3`.
- `--scan` keeps these values as strings, because params are always text. A param that the collection's path does not have is an error, which lists the valid ones.
- `gt`, `gte`, `lt` and `lte` values that are plain decimal numbers, such as `10` or `-1.5`, become numbers in both flags. Other bounds are text.
- A bound that is a number does not match a date such as `2026-10-05`, in `--filter` or in `--scan`. `date:gte=2026` therefore matches none of these dates, and `date:not:gte=2026` matches every document. Use a full date instead, such as `date:gte=2026-01-01`, or write the bound as text in [JSON](#json-objects-and-groups).
- `in` and `iin` take values separated by commas, and remove the spaces around each value. When a value contains a comma, use a JSON list in quotes, such as `--filter 'from:in=["Smith, Sam", "Alex"]'`. A value that starts with `[` is always read as a JSON list.
- `gt`, `gte`, `lt`, `lte`, `in` and `iin` need a value. `--filter "date:gte=$SINCE"` is therefore an error when `SINCE` is not set, instead of a query that matches every date. Use `in=[]` for an empty list.
- `exists` takes `true` or `false`.
- `contains`, `icontains`, `word` and `iword` values stay strings.
- The value is everything after the first `=`, so it may contain `=` and `:`.

### JSON Objects and Groups

A `--scan` or `--filter` that starts with `{` is a JSON object, in the same form as the query builder takes. Put it in single quotes, so that the shell does not change it.

Use a group to find documents that match only some of the filters. This query finds messages from Acme, and messages with “invoice” in the subject:

```bash
piq messages \
  --filter '{ "any": [
    { "from": { "contains": "acme" } },
    { "subject": { "word": "invoice", "ignoreCase": true } }
  ] }' \
  --select file.path
```

| JSON | Matches |
| --- | --- |
| `{ "from": "sam", "status": "draft" }` | When every field in the object matches |
| `{ "any": [...] }` | When at least one item in the list matches |
| `{ "all": [...] }` | When every item in the list matches |

Each item is an object of fields or another group. A group without items is an error. You can combine JSON with other flags, and all of them have to match.

The tests have the names from the query builder, which are `equals`, `contains`, `word`, `in`, `gt`, `gte`, `lt`, `lte`, `exists` and `not`. The short names for ignoring case, such as `icontains`, do not work in JSON. Write `"ignoreCase": true` beside the test instead.

JSON can also express some filters on a single field that `field:op=value` cannot:

| Filter | Example |
| --- | --- |
| A range that a single item of a list has to match | `{ "scores": { "gt": 3, "lt": 6 } }` |
| Everything outside a range | `{ "date": { "not": { "gte": "2026-10-01", "lt": "2026-12-16" } } }` |
| A text bound that looks like a number | `{ "date": { "gte": "2026" } }` |
| Text that looks like another type | `{ "version": "2" }` |

- `--filter scores:gt=3 --filter scores:lt=6` matches the list `[1, 9]`, because 9 matches the first flag and 1 matches the second. The range in the table does not match this list.
- Values in JSON are not converted, so `"2"` is text and `2` is a number. Params are always text, but a `--scan` still matches the number `2024` with the param `2024`.
- Write each name only once in an object. A repeated name is an error. Use `all` to test a field twice.

### Text Search

`--search` finds documents that contain every word, in any order:

```bash
piq messages --search 'door code' --select file.path
```

It looks in the body, in every path param and in every frontmatter field that is text or a list of text. Each word can be in a different place. This query therefore finds an email from Acme that mentions a door in its subject and a code in its body:

```bash
piq messages --search 'acme door code' --select file.path
```

Double quotes find a phrase. The shell removes the outer quotes, so put the double quotes inside single quotes:

| Flag | Finds |
| --- | --- |
| `--search 'door code'` | Documents with both words |
| `--search "door code"` | The same, as the shell removes these quotes |
| `--search '"door code"'` | Documents with the phrase |
| `--search '"door code" acme'` | Documents with the phrase and the word |

- A search ignores case and finds whole words, so `art` does not find `party`. The `iword` operator has the same rules for a word.
- Punctuation is part of a word. `code,` only finds text with the comma.
- A space in a phrase matches any spaces and line breaks, so `"door code"` also finds a phrase that is wrapped over two lines.
- Only straight double quotes (`"`) find a phrase. Curly quotes (`“` and `”`), which phones and Macs often type, are part of the word beside them.
- Formatting splits a phrase, so `"door code"` does not find `The **door** code`. Search for the words without quotes to find this too.
- Numbers in frontmatter are not searched. Use `--filter` for those.
- Files without frontmatter are searched too. They are still an error when the query also uses a frontmatter field in another place, such as the filter or the sort. A file that starts with a `---` line and has no closing one is always an error.
- `--scan`, `--filter` and every `--search` all have to match. A search is slower than a scan or a filter, as it has to read whole documents. Add a `--scan` to read fewer files.
- A search without any words, an empty phrase and a double quote that is not closed are errors.

### Summaries

```bash
piq emails --count --raw
piq emails --group-by params.from_address
piq emails --group-by params.from_address,params.date --count

piq emails --group-by sender=params.from_address \
  --count --min first=params.date --max last=params.date \
  --having count:gt=10 --sort count:desc --limit 10
```

The last query returns up to ten senders. A row looks like this.

```json
{"sender":"alice@example.com","count":42,"first":"2026-01-04","last":"2026-12-19"}
```

Use `--group-by` alone for distinct values. Use aggregates alone for a single summary of all matches. Leave out `--select` and `--limit-by` in both cases.

Use `name=path` to rename a group field, a field aggregate or a selected document field. Give each output a different name. Sort by the original group path or by the aggregate output name. Groups sort by ascending group fields by default and on ties.

`--having` takes the same operators and JSON groups as `--filter`, on aggregate names only. Use JSON for text that looks numeric, such as `--max params.year --having '{"max_year":{"gte":"2025"}}'`. File path parameters are text. A summary applies `--having` before sorting, offset and limit.

See [Summaries](./query-pipeline.md#summaries) for types, empty results and cost.

### Per-group limits

Use `--limit-by path:n` to keep up to `n` documents per value in sort order. Give a positive integer and use one flag for all the paths.

```bash
piq emails --sort params.date:desc --limit-by params.from_address:3 --select file.path
piq releases --sort frontmatter.date:desc --limit-by params.package,frontmatter.status:1 \
  --select params.package,params.version,frontmatter.status
```

Filters apply before the per-group limit. The returned documents keep their global sort order. `--offset` and `--limit` apply afterwards. Missing and null values share a group. Lists and objects are compared as whole values. See [Per-group limits](./query-pipeline.md#per-group-limits).

### Errors

An unknown operator is an error that lists the valid operators. `--filter title~=release` from earlier versions is an error that suggests `--filter title:contains=release`.

## Output

When a resolver exposes its schema, piq checks paths in selections, sorts, per-group limits, group keys and aggregates. For an unknown path, the error lists the valid paths.

Warnings from a [custom resolver](./resolvers.md#warnings-and-errors) print to stderr, apart from the rows.

Rows print as JSON lines by default, one object per line, so results pipe cleanly into `jq` or another process. `--json` prints a single array. `--table` prints aligned columns for reading in a terminal. `--raw` and `--raw0` print bare values.

```
$ piq posts --select params.slug,frontmatter.status --table
slug         status
----         ------
first-note   published
second-note  draft
```

### Raw Values

`--raw` prints each value as plain text, one per line, so results pipe straight into line-based tools instead of going through `jq`.

```
$ piq posts --scan year=2024 --select file.path --raw
content/posts/2024/hello-world.md
content/posts/2024/tables-in-markdown.md
```

```bash
piq posts --scan year=2024 --select file.path --raw | xargs grep -l "TODO"
```

`--raw0` is the same output with a NUL byte after each value instead of a newline. File names can contain newlines and spaces, but never a NUL byte, so this is the safe separator for paths. `xargs -0`, and the output of `find -print0`, `grep -Z`, and `rg -0`, use the same convention.

```bash
piq posts --scan year=2024 --select file.path --raw0 | xargs -0 grep -l "TODO"
```

Both flags follow the same rules:

- Return exactly one column. For documents, select a single path such as `file.path`. For summaries, use a single group key or aggregate such as `--count`. Raw output has no field names, so two values in one row could not be told apart. A wildcard path that expands to several values is an error too.
- The value must be a string, a number, or a boolean. An object or array is an error; use `--json` for those.
- `null` prints as an empty value.
- `--raw`, `--raw0`, `--json`, and `--table` cannot be combined.

## Use With Agents

Print the complete bundled agent skill:

```bash
piq skill
```

Or add a single line to your agent instructions:

> Query this repo's document collections with `piq`. Run `piq` to list collections and `piq <name> --schema` to see fields.

The agent selects only the fields it needs, which keeps large document bodies out of its context.
