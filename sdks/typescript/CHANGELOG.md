# piqit

## 2.1.2

### Patch Changes

- 7256365: Publish the npm packages from GitHub Actions, with a provenance statement that links them to their source commit.
- 111ab5d: The macOS Python wheels now identify the CPU their Rust library supports. This prevents pip from installing the Apple Silicon library on an Intel Mac.

## 2.1.1

### Patch Changes

- 32eebf3: Piq now reads YAML mappings that use `? key` followed by `: value`, including mappings inside lists. It also reads empty keys in inline maps and leaves spaces before the colon out of unquoted keys such as `[123 : value]`.

  Unquoted YAML keys now use their scalar values as names. For example, `007` and `7` name the same field, so the first value wins. Quote `"007"` to keep the leading zeros.

  Path patterns with optional directories now find files when a regex uses some or all of the omitted directories. For example, `<archive/>posts/{section:.+}/{slug}.md` finds `posts/a/b/story.md` with `section` set to `a/b`.

- b034f49: - Scans on paths with optional segments now keep matching files when a regex spans directories or another segment spells out a leading dot.
  - A frontmatter key such as `---draft` no longer ends the block. Spaces and tabs after the closing `---` stay out of the body.
  - Piq rounds large binary, octal and hexadecimal integers once, after reading every digit. This fixes incorrect frontmatter values and numeric range matches on paths.
  - When two decimal spellings are equally close to a number, piq now picks the one JavaScript uses. A scan for `1.0000076293945312` used to select `1.0000076293945313.md` instead.

## 2.1.0

### Minor Changes

- db8aa01: Query collections from Python and share them with the CLI through `piq.config.py`.

## 2.0.0

### Major Changes

- 36aa1dd: Add `groupBy`, `count`, `min`, `max`, `sum`, `avg` and `having`. Use `piq emails --group-by params.sender --count --sort count:desc` to see who sent the most messages. Grouping without aggregates returns distinct keys.

  Replace `uniqueBy` with `limitBy`. Migrate `--unique-by params.sender` to `--limit-by params.sender:1`, `.uniqueBy('params.sender')` to `.limitBy('params.sender', 1)` and Swift `.unique(by: "params.sender")` to `.limitBy("params.sender", 1)`. For several fields use a single comma-separated list in the CLI or an array in the SDKs. Increase the limit to keep more documents per group.

  Update generators to accept `limitBy` and the new summary keys. Return flat summary rows. Document queries still return namespaced records. Use `name=path` in the CLI to resolve duplicate output names.

## 1.2.1

### Patch Changes

- 25cebce: A scan can now rule out directories before piq lists them, with every test. Before, only an exact value such as `{ year: '2024' }` did this. A range, `contains`, `in`, `not`, `exists` or a group was tested on the path of each file, so piq listed every directory first.

  With the path `{mailbox}/{date}/{time} {from} - {subject}.md`, this query lists 33 directories instead of 605 in an archive of 1,200 messages, and takes 1.5 ms instead of 8.2 ms:

  ```ts
  const rows = await piq
    .from(mail)
    .scan({
      mailbox: { contains: "inbox", ignoreCase: true },
      date: { gte: "2023-03-01", lt: "2023-04-01" },
    })
    .select("file.path", "frontmatter.subject")
    .exec();
  ```

  This applies to the directories before the first optional segment of the path, such as `{year}` in `{year}/<{month}/>{slug}.md`. The others are listed as before.

  The rows do not change. A query no longer fails when the scan rules out a directory that cannot be read. Queries without a scan on a directory's name list the same directories as before. The `piq` command and the Swift library get the same change.

## 1.2.0

### Minor Changes

- e8f6a12: The Swift library can return unique rows. `unique(by:)` keeps the first row for each value of a field, in the order of the sort. This returns the latest release of each package:

  ```swift
  let latest = try await releases.query()
      .sort("frontmatter.date", .descending)
      .unique(by: "params.package")
      .select("params.package", "params.version")
      .rows(as: Release.self)
  ```

  With several fields, it keeps the first row for each combination of their values. The query needs a sort, and a limit counts the unique rows.

  Custom resolvers in Swift do not have to change. Piq keeps the unique rows of the records that they return. For these queries, `limit` in `ResolverQuery` is nil, as the resolver cannot know how many of its records piq leaves out.

  [Unique rows](https://github.com/djgrant/piq/blob/main/docs/packages/swift.md#unique-rows) has the details.

- e2366ea: `uniqueBy()` keeps only the first row for each value of a field, in the order of the sort. This returns the latest release of each package:

  ```ts
  const rows = await piq
    .from(releases)
    .sort("frontmatter.date", "desc")
    .uniqueBy("params.package")
    .select("params.package", "params.version")
    .exec();
  ```

  With several fields, it keeps the first row for each combination of their values. It runs after the filters, the search and the sort, and before the offset and the limit, so `limit(10)` returns 10 packages. Documents that lack the field, or where it is null, all have the same value, so only the first of them is kept.

  A query with `uniqueBy()` needs a sort. Without one it is an error, as it would not be clear which row is the first.

  When the sort and the unique fields all come from the path, piq opens no other file for a value once it has found the first row.

  The `piq` command has it too, as `--sort frontmatter.date:desc --unique-by params.package`. For a collection with `staticContent` or a custom resolver, the project also needs this version of `piqit`. With an older one, the query is an error.

  Custom resolvers work without changes. piq applies the unique fields to the records. It adds these fields to `query.fields`, and `query.limit` is undefined, because the resolver cannot know how many of its records piq leaves out.

  [Unique rows](https://github.com/djgrant/piq/blob/main/docs/manual/query-pipeline.md#unique-rows) has the rules, and [Offset and limit in a custom resolver](https://github.com/djgrant/piq/blob/main/docs/manual/resolvers.md#offset-and-limit-in-a-custom-resolver) explains what a resolver receives.

## 1.1.0

### Minor Changes

- 5478aea: `search()` finds documents that contain every word of a text, in any order. Double quotes find a phrase, also when it is wrapped over several lines:

  ```ts
  const rows = await piq
    .from(messages)
    .filter({ from: { contains: "acme" } })
    .search('"door code" office')
    .select("file.path")
    .exec();
  ```

  It looks in the params, in the frontmatter fields that are text or a list of text, and in the body as it is written. Each word can be in a different place. It finds whole words and ignores case. Files without frontmatter are searched too.

  A search with a sort on params and a limit stops reading files when it has enough rows.

  The `piq` command has it too, as `--search '"door code" office'`.

  With `staticContent`, every item that is searched needs its text in `body.raw`. Export the items with `body: { raw: true }` in `fileMarkdown`. A search of an item without it is an error.

  For authors of custom resolvers:

  - **To let piq search the records:** add `body.raw` to `fields`, and return the text of each record in it. Return empty text for a record without a body. You do not have to change a resolver that people do not search. A search of records without `body.raw` is an error.
  - **To use your own search:** set `searches: true` on the resolver, and apply the text in `query.search`. piq then does not search the records. The default is `false`.
  - **Fields and the limit:** when piq searches, `query.fields` also has every field that it searches, and `query.limit` is undefined. A resolver that stops at `query.limit` therefore still returns the right rows.

  [Search in a custom resolver](https://github.com/djgrant/piq/blob/main/docs/manual/resolvers.md#search-in-a-custom-resolver) has examples.

- 717700f: The Swift library has text search. `search()` finds documents that contain every word of a text, and double quotes find a phrase:

  ```swift
  let messages = try await mail.query()
      .search("\"door code\" berlin")
      .select("file.path")
      .rows(as: Message.self)
  ```

  For authors of custom resolvers in Swift:

  - By default, piq searches the records. This needs `body.raw` in `fields` and text in each record, and is an error otherwise.
  - To use a search of your own, add `let searches = true` to the resolver and apply `query.search`. Piq then does not search the records.

  [Text search](https://github.com/djgrant/piq/blob/main/docs/packages/swift.md#text-search) and [Search the text of records](https://github.com/djgrant/piq/blob/main/docs/packages/swift.md#search-the-text-of-records) have the details.

### Patch Changes

- c025d75: On Windows, the `piq` command no longer keeps using an old config when an older file of the same size replaces one of the config's inputs while the config loads.

## 1.0.0

### Major Changes

- 34ae387: Queries now run in a native engine, written in Rust.

  - `fileMarkdown` works in Node.js as well as Bun, and reads files on other threads.
  - The `piq` command is a native program. It starts in about 3 ms, and loads a `piq.config.ts` only when it changes. Declare environment variables that a config uses with `inputs` and `env()`.
  - Queries with a limit stop reading files early when the sort starts with path params.
  - `piq <collection> --schema` shows each field's type and description, and whether it is optional. `piq.json` and other generators can give these details in `fields`.
  - Projects can use `piq.json` or `piq.config.swift` instead of a TypeScript config.

  Breaking changes:

  - `@piqit/resolvers` is now part of `piqit`. Import `fileMarkdown` from `piqit/resolvers`, and `staticContent` from `piqit`.
  - `@piqit/cli` is no longer published. Install the `piq` command with the script in the CLI manual, and import `defineConfig` from `piqit/config`.
  - `fileMarkdown` and `piq` need macOS, Linux with glibc, or 64-bit Windows. `staticContent` still runs anywhere.
  - Node.js 22.18 or Bun is needed to load a `piq.config.ts`.
  - The `frontmatterParse` option is removed.
  - `piqit/resolvers` does not have the old exports `compilePattern`, `createParamsSchema`, `slugify`, `extractHeadings`, `markdownToHtml` or the functions that read frontmatter from files. `parseFrontmatter` and `parseMarkdownBody` remain.
  - `FrontmatterParseError` is now `DocumentError`.
  - Missing and null values sort last in both directions.
  - Sorting a field that mixes numbers and strings puts the numbers first.
  - `file.path` uses `/` on Windows too.
  - Symbolic links to files and directories are followed.
  - A repeated frontmatter key keeps its first value.
  - Frontmatter values follow YAML. Maps and nested lists are objects and arrays, where they were text. Comments are removed, escapes in quoted text are replaced, `>` joins lines, and `|` and `>` text ends with a line break.
  - Lists without indent, and `|-` and `>-` text, now work.
  - An undefined value in `filter()` is an error, with `staticContent` too.
  - `staticContent` treats `{ equals: null }` in `scan()` as no constraint, as `fileMarkdown` does.

### Minor Changes

- e25f81e: `scan()` and `filter()` have new filters:

  - `{ gte: '2026-10-01', lt: '2026-12-16' }` matches a range of numbers or text. `gt` and `lte` work too. A param is read as a number when the bound is a number.
  - `{ in: ['a', 'b'] }` matches any of the values.
  - `{ not: 'a' }` and `{ not: { contains: 'a' } }` match everything that the filter inside does not, which includes documents without the field.
  - `{ exists: true }` matches fields that are not missing, null or an empty list.
  - `{ word: 'art' }` matches a whole word or phrase.

  The `piq` command has them too, such as `--filter date:gte=2026-10-01` and `--filter from:not:contains=noreply`. So does the Swift library, such as `.filter("from", .not(.contains("noreply")))`.

  Breaking changes:

  - A scan on a param that the path does not have is an error, in `fileMarkdown`, the `piq` command and Swift. Before, it returned no rows. `staticContent` still treats the param as missing.
  - Every filter matches a list when it matches any of the items, except `not` and `exists`. Before, only `contains` did. `{ not: 'a' }` leaves out every list that contains `a`.
  - A list, an object, a `Date`, `NaN` or infinity as a value to match is an error.
  - An undefined test beside another one, such as `{ equals: 'a', contains: undefined }`, is an error. It was ignored before.
  - Types only accept filters that suit the field. For example, `contains` needs text or a list of text, and a `Date` field takes text, as piq reads dates as text.
  - piq checks filters before it calls a custom resolver, and throws if any of them is invalid.

- 5fb8508: `scan()` and `filter()` take groups. `any` matches when at least one item does, and `all` when every item does:

  ```ts
  .filter({ any: [{ from: { contains: 'acme' } }, { subject: { word: 'invoice' } }] })
  ```

  `offset(50)` leaves out the first 50 rows, after sorting and before the limit.

  The `piq` command has `--offset`, and its `--scan` and `--filter` flags also take a JSON object, which can be a group. The Swift library has `.offset(50)`, and groups such as `.filter(.any(.field("from", .contains("acme")), .field("to", .contains("acme"))))`.

  To find lists with a single item between two bounds, use one range, such as `--filter '{ "scores": { "gt": 3, "lt": 6 } }'`. With two flags or calls, a different item can match each bound.

  Breaking changes:

  - In TypeScript, `scan()`, `filter()`, `sort()`, `offset()` and `limit()` return a new query, as `select()` does, and no longer change the query that you call them on. Code that ignores the result, such as `if (recent) query.filter(...)`, now has no effect. Write `query = query.filter(...)` instead.
  - When `scan()` or `filter()` is called again for the same field, both calls have to match. Before, the second call replaced the first. This also applies to repeated `--scan` and `--filter` flags, and to Swift.
  - An object with a list under `any` or `all` is a group. Filters on fields with these names still work, as a filter is never a list.
  - `filter(undefined)`, `filter(null)` and `scan(null)` are errors. So is anything else that is not a plain object, such as a `Map` or an instance of a class.
  - In Swift, `Constraint` is no longer `Encodable`.

  For authors of custom resolvers:

  A custom resolver applies `scan` and `filter` in its own code, and piq does not notice when it ignores one. Check your resolver before you update, or it can return the wrong rows. TypeScript only reports code that reads a field before it checks for a group. It does not report code that loops over the filter, such as with `Object.entries`, and plain JavaScript reports neither.

  - **Groups:** `spec.scan` and `spec.filter` can be a group, so `spec.scan.year` is a type error until you check with `isGroup` from `piqit`. Throw an error if your resolver does not support groups: `if (isGroup(spec.scan)) throw new Error('Groups are not supported')`.
  - **Repeated calls:** calls for different fields still arrive as one plain object. Calls for the same field arrive as an `all` group, and so does a group with other constraints beside it.
  - **New filters:** a constraint can also have `in`, `not`, `exists`, `word`, `gt`, `gte`, `lt` or `lte`. Support them, or throw an error for those that you do not support. `not` also matches records without the field, which `NOT LIKE` in SQL leaves out.
  - **Lists:** `equals`, `in`, `contains`, `word` and ranges match a list when they match any of the items. `not` is the opposite of the filter inside it, so `{ not: 'a' }` leaves out every list that contains `a`. `{ exists: true }` needs a list with at least one item.
  - **Offset:** the resolver does not receive the offset and must not apply it. piq leaves out the first rows afterwards, so the `limit` in the spec is the sum of the offset and the limit.
  - **The `piq` command:** update `piqit` in your project together with the command. Earlier versions of `piqit` do not know groups or the new filters.

  [Custom resolvers](https://github.com/djgrant/piq/blob/main/docs/manual/resolvers.md#groups-in-a-custom-resolver) has examples.

- 6573e7f: In TypeScript, a custom resolver only has to fetch records. piq applies the scan, the filter, the sort, the offset and the limit, and then selects:

  ```ts
  interface MailRecord {
    params: { id: string };
    frontmatter: { from: string; date: string };
  }

  const mail: Resolver<MailRecord> = {
    fields: ["params.id", "frontmatter.from", "frontmatter.date"],
    resolve: async (query) => ({ records: await fetchEmails(), warnings: [] }),
  };
  ```

  `result()` returns `{ rows, warnings }`, with the warnings of the resolver. `exec()` still returns only the rows. The `piq` command prints the warnings to stderr.

  Breaking changes:

  - `fileMarkdown()` and `staticContent()` return a `BuiltInResolver`, and no longer a `Resolver`. Use `AnyResolver` as the type for both kinds.
  - `ResolverMeta` and the `meta` property of resolvers are gone. `describe()` still describes a `fileMarkdown` collection.
  - The `resolve()` method of `staticContent` returns empty rows for an empty `select`. Before, it returned whole items. Use wildcards such as `params.*` instead.
  - A path has a namespace and a name, and dots after the first one are part of the name. `undot()` no longer reads values inside an object, as with `frontmatter.author.name`. This is how `fileMarkdown` reads paths.
  - A wildcard keeps the dots in names. `frontmatter.*` returns the fields `x.n` and `y.n` under those names. Before, the row had a single field `n`, which was undefined. Selecting `frontmatter.x.n` by itself now works too.

  For authors of custom resolvers:

  A resolver that has not been updated does not compile. In plain JavaScript, its first query is an error.

  - **Use the record type:** `Resolver` takes the type of a whole record in place of three schemas. Write `Resolver<MailRecord>`, or `Resolver<z.infer<typeof record>>` if you have a schema, and remove the `schema` property. `scan()` takes the `params` of this type, and `filter()` the `frontmatter`.
  - **List the fields:** add `fields` with the path of every field that the records can have. A query that uses any other field is an error. `fields` also replaces `meta`.
  - **Return an object:** return `{ records }` in place of a list. You can add `warnings`, which is a list of text.
  - **Return every field in `query.fields`:** this list replaces `select`. It also has the fields that the query filters and sorts by, and it has no wildcards. piq now filters the records itself, so a record without one of these fields counts as a record with a missing value, and the query can return the wrong rows.
  - **Remove your own filters, or keep them to fetch fewer records:** piq applies the whole query again. You can ignore a group or a filter that you do not support, and no longer have to throw an error. Never leave out a record that might match. `not` also matches records without the field, which `NOT LIKE` in SQL leaves out.
  - **Expect empty values:** `scan` and `filter` are an empty object when the query has none, and `sort` is an empty list. They were `undefined` before.
  - **Copies of built-in resolvers:** `{ ...posts, resolve: ... }` is a custom resolver, so it needs `fields` and has to return `{ records }`.

  [Custom resolvers](https://github.com/djgrant/piq/blob/main/docs/manual/resolvers.md#custom-resolvers) has examples.

- 47ecc85: The Swift library has custom resolvers, which query records from a database, an API or any other place. A resolver lists its fields and fetches the records, and piq filters, sorts and selects:

  ```swift
  struct MailResolver: Resolver {
      let fields = ["params.id", "frontmatter.from"]

      func resolve(_ query: ResolverQuery) async throws -> Resolved {
          Resolved(records: try await fetchRecords(), warnings: ["3 emails could not be loaded"])
      }
  }

  let result = try await MailResolver().query()
      .filter("from", .contains("acme"))
      .select("params.id")
      .result(as: Email.self)
  ```

  `result(as:)` returns the rows and the warnings. `rows(as:)` still returns only the rows.

  Breaking change: in Swift, `DocumentQuery` is no longer `Equatable`.

  [Custom resolvers](https://github.com/djgrant/piq/blob/main/docs/packages/swift.md#custom-resolvers) explains how a resolver can use the query to fetch fewer records.

### Patch Changes

- d6d341f: Scans find file names with accents that are saved in either Unicode form, as programs on macOS often save them differently from how people type them. Params are returned in the composed form (NFC).
- bb8b796: A query no longer fails when another program deletes a directory that the query is listing.
- 1dc48f5: Filters on numbers with many digits, such as `1700000059.4987845`, compare the exact number. Before, the last digit could change, so `equals` did not match.

## 1.0.0-rc.3

### Minor Changes

- e25f81e: `scan()` and `filter()` have new filters:

  - `{ gte: '2026-10-01', lt: '2026-12-16' }` matches a range of numbers or text. `gt` and `lte` work too. A param is read as a number when the bound is a number.
  - `{ in: ['a', 'b'] }` matches any of the values.
  - `{ not: 'a' }` and `{ not: { contains: 'a' } }` match everything that the filter inside does not, which includes documents without the field.
  - `{ exists: true }` matches fields that are not missing, null or an empty list.
  - `{ word: 'art' }` matches a whole word or phrase.

  The `piq` command has them too, such as `--filter date:gte=2026-10-01` and `--filter from:not:contains=noreply`. So does the Swift library, such as `.filter("from", .not(.contains("noreply")))`.

  Breaking changes:

  - A scan on a param that the path does not have is an error, in `fileMarkdown`, the `piq` command and Swift. Before, it returned no rows. `staticContent` still treats the param as missing.
  - Every filter matches a list when it matches any of the items, except `not` and `exists`. Before, only `contains` did. `{ not: 'a' }` leaves out every list that contains `a`.
  - A list, an object, a `Date`, `NaN` or infinity as a value to match is an error.
  - An undefined test beside another one, such as `{ equals: 'a', contains: undefined }`, is an error. It was ignored before.
  - Types only accept filters that suit the field. For example, `contains` needs text or a list of text, and a `Date` field takes text, as piq reads dates as text.
  - piq checks filters before it calls a custom resolver, and throws if any of them is invalid.

- 5fb8508: `scan()` and `filter()` take groups. `any` matches when at least one item does, and `all` when every item does:

  ```ts
  .filter({ any: [{ from: { contains: 'acme' } }, { subject: { word: 'invoice' } }] })
  ```

  `offset(50)` leaves out the first 50 rows, after sorting and before the limit.

  The `piq` command has `--offset`, and its `--scan` and `--filter` flags also take a JSON object, which can be a group. The Swift library has `.offset(50)`, and groups such as `.filter(.any(.field("from", .contains("acme")), .field("to", .contains("acme"))))`.

  To find lists with a single item between two bounds, use one range, such as `--filter '{ "scores": { "gt": 3, "lt": 6 } }'`. With two flags or calls, a different item can match each bound.

  Breaking changes:

  - In TypeScript, `scan()`, `filter()`, `sort()`, `offset()` and `limit()` return a new query, as `select()` does, and no longer change the query that you call them on. Code that ignores the result, such as `if (recent) query.filter(...)`, now has no effect. Write `query = query.filter(...)` instead.
  - When `scan()` or `filter()` is called again for the same field, both calls have to match. Before, the second call replaced the first. This also applies to repeated `--scan` and `--filter` flags, and to Swift.
  - An object with a list under `any` or `all` is a group. Filters on fields with these names still work, as a filter is never a list.
  - `filter(undefined)`, `filter(null)` and `scan(null)` are errors. So is anything else that is not a plain object, such as a `Map` or an instance of a class.
  - In Swift, `Constraint` is no longer `Encodable`.

  For authors of custom resolvers:

  A custom resolver applies `scan` and `filter` in its own code, and piq does not notice when it ignores one. Check your resolver before you update, or it can return the wrong rows. TypeScript only reports code that reads a field before it checks for a group. It does not report code that loops over the filter, such as with `Object.entries`, and plain JavaScript reports neither.

  - **Groups:** `spec.scan` and `spec.filter` can be a group, so `spec.scan.year` is a type error until you check with `isGroup` from `piqit`. Throw an error if your resolver does not support groups: `if (isGroup(spec.scan)) throw new Error('Groups are not supported')`.
  - **Repeated calls:** calls for different fields still arrive as one plain object. Calls for the same field arrive as an `all` group, and so does a group with other constraints beside it.
  - **New filters:** a constraint can also have `in`, `not`, `exists`, `word`, `gt`, `gte`, `lt` or `lte`. Support them, or throw an error for those that you do not support. `not` also matches records without the field, which `NOT LIKE` in SQL leaves out.
  - **Lists:** `equals`, `in`, `contains`, `word` and ranges match a list when they match any of the items. `not` is the opposite of the filter inside it, so `{ not: 'a' }` leaves out every list that contains `a`. `{ exists: true }` needs a list with at least one item.
  - **Offset:** the resolver does not receive the offset and must not apply it. piq leaves out the first rows afterwards, so the `limit` in the spec is the sum of the offset and the limit.
  - **The `piq` command:** update `piqit` in your project together with the command. Earlier versions of `piqit` do not know groups or the new filters.

  [Custom resolvers](https://github.com/djgrant/piq/blob/main/docs/manual/resolvers.md#groups-in-a-custom-resolver) has examples.

### Patch Changes

- bb8b796: A query no longer fails when another program deletes a directory that the query is listing.

## 1.0.0-rc.2

### Patch Changes

- d6d341f: Scans find file names with accents that are saved in either Unicode form, as programs on macOS often save them differently from how people type them. Params are returned in the composed form (NFC).

## 1.0.0-rc.1

### Major Changes

- 0c90bf7: Queries now run in a native engine, written in Rust.

  - `fileMarkdown` works in Node.js as well as Bun, and reads files on other threads.
  - The `piq` command is a native program. It starts in about 3 ms, and loads a `piq.config.ts` only when it changes. Declare environment variables that a config uses with `inputs` and `env()`.
  - Queries with a limit stop reading files early when the sort starts with path params.
  - `piq <collection> --schema` shows each field's type and description, and whether it is optional. `piq.json` and other generators can give these details in `fields`.
  - Projects can use `piq.json` or `piq.config.swift` instead of a TypeScript config.

  Breaking changes:

  - `@piqit/resolvers` is now part of `piqit`. Import `fileMarkdown` from `piqit/resolvers`, and `staticContent` from `piqit`.
  - `@piqit/cli` is no longer published. Install the `piq` command with the script in the CLI manual, and import `defineConfig` from `piqit/config`.
  - `fileMarkdown` and `piq` need macOS, Linux with glibc, or 64-bit Windows. `staticContent` still runs anywhere.
  - Node.js 22.18 or Bun is needed to load a `piq.config.ts`.
  - The `frontmatterParse` option is removed.
  - `piqit/resolvers` does not have the old exports `compilePattern`, `createParamsSchema`, `slugify`, `extractHeadings`, `markdownToHtml` or the functions that read frontmatter from files. `parseFrontmatter` and `parseMarkdownBody` remain.
  - `FrontmatterParseError` is now `DocumentError`.
  - Missing and null values sort last in both directions.
  - Sorting a field that mixes numbers and strings puts the numbers first.
  - `file.path` uses `/` on Windows too.
  - Symbolic links to files and directories are followed.
  - A repeated frontmatter key keeps its first value.
  - Frontmatter values follow YAML. Maps and nested lists are objects and arrays, where they were text. Comments are removed, escapes in quoted text are replaced, `>` joins lines, and `|` and `>` text ends with a line break.
  - Lists without indent, and `|-` and `>-` text, now work.
  - An undefined value in `filter()` is an error, with `staticContent` too.
  - `staticContent` treats `{ equals: null }` in `scan()` as no constraint, as `fileMarkdown` does.
