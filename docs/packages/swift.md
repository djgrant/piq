---
title: Swift
description: The Swift package
---

# Swift

The `Piq` library runs queries inside a Swift program. It contains the Rust engine, so people who use your app do not have to install anything.

```swift
import Piq

struct Post: Decodable {
    let slug: String
    let title: String
    let summary: String?
}

let posts = DocumentCollection(base: "content/posts", path: "{year}/{slug}.md")

let recent = try await posts.query()
    .scan("year", .equals("2026"))
    .filter("status", .equals("published"))
    .sort("params.slug", .descending)
    .limit(10)
    .select("params.slug", "frontmatter.title", "frontmatter.summary")
    .rows(as: Post.self)
```

The methods mean the same as in the [query pipeline](../manual/query-pipeline.md). When you call `scan`, `filter` or `search` several times, every call has to match, even when they test the same name.

## Filters

`scan` and `filter` take a `Constraint`:

| Constraint | Matches |
| --- | --- |
| `.equals("draft")`, `.equals(3)` | The same value |
| `.in(["draft", "review"])` | Any of the values |
| `.contains("release")` | Text that contains this text |
| `.contains(word: "art")` | Text that contains this whole word or phrase, so not `party` |
| `.greaterThan(3)`, `.atLeast(3)` | Values after the bound. `atLeast` includes the bound |
| `.lessThan(3)`, `.atMost(3)` | Values before the bound. `atMost` includes the bound |
| `.exists()` | Any value except null and an empty list |
| `.exists(false)` | A missing field, null or an empty list |
| `.not(.contains("noreply"))` | Everything that the other constraint does not match |

A range can have a lower and an upper bound. For example, this query finds messages from October 1 up to and including December 15, and leaves out automatic senders:

```swift
let messages = try await mail.query()
    .filter("date", .atLeast("2026-10-01", lessThan: "2026-12-16"))
    .filter("from", .not(.contains("noreply", ignoringCase: true)))
    .select("file.path", "frontmatter.subject")
    .rows(as: Message.self)
```

- Two calls with one bound each also work, such as `.atLeast("2026-10-01")` and then `.lessThan("2026-12-16")`. For a field with a list, a different item can match each call. A range with both bounds has to match a single item.
- The bounds of a range are both numbers or both text. Other combinations do not compile.
- A `scan` on a param that the path does not have is an error.
- Number bounds only match numbers, and text bounds only match text. Params are always text, but a number bound reads them as numbers, so `.scan("year", .atLeast(2024))` works.
- `ignoringCase: true` works with text in `equals`, `in` and `contains`.
- A list matches when any of its items does. `.not(.equals("sam"))` therefore does not match the list `[sam, alex]`.
- `not` also matches documents without the field.

## Groups

A query has to match all of its calls to `scan` and `filter`. Use a group to find documents that match only some of the constraints. This query finds messages from Acme, and messages with “invoice” in the subject:

```swift
let messages = try await mail.query()
    .filter(
        .any(
            .field("from", .contains("acme")),
            .field("subject", .contains(word: "invoice"))))
    .select("file.path", "frontmatter.subject")
    .rows(as: Message.self)
```

`scan` and `filter` take these as a `Condition`:

| Condition | Matches |
| --- | --- |
| `.field("from", .contains("acme"))` | When the constraint matches the field, or the param in a `scan` |
| `.any(a, b)` | When at least one of the conditions matches |
| `.all(a, b)` | When every condition matches |

Groups can contain other groups. This filter finds messages from Acme, and messages from Sam that have an attachment:

```swift
.filter(
    .any(
        .field("from", .contains("acme")),
        .all(
            .field("from", .equals("sam")),
            .field("attachments", .exists()))))
```

`any` and `all` also take an array, such as `.any(senders.map { .field("from", .contains($0)) })`. A group without conditions is an error, so check that an array like this has items.

## Text search

`search` finds documents that contain every word of a text, in any order. Put double quotes around a phrase:

```swift
let messages = try await mail.query()
    .filter("from", .contains("acme"))
    .search("\"door code\" berlin")
    .sort("params.date", .descending)
    .limit(10)
    .select("file.path", "frontmatter.subject")
    .rows(as: Message.self)
```

- It matches whole words, and always ignores case.
- It looks in the body as it is written, in `params`, and in the text and lists of text in the frontmatter. The words can be in different places, but a phrase has to be in one of them.
- A space in a phrase matches any spaces and line breaks, so `"door code"` also matches where a line is wrapped. Formatting can split a phrase, so it does not match `The **door** code`.
- Only straight double quotes find a phrase. iOS and macOS often type curly quotes (`“` and `”`), which are part of the word beside them, so replace them in text that a person types.
- Files without frontmatter are searched too. They are still an error when the query also uses a frontmatter field in another place, such as the filter or the sort. A file that starts with a `---` line and has no closing one is always an error.
- A document has to match the scan, the filter and the search. A search cannot be in a group.
- A search without any words is an error, and so is a double quote that is not closed. When a person types the text, catch the `PiqError` and show its message.

Piq has no index, so a search reads every file that the scan keeps. A query with a limit stops earlier if it has no sort, or only sorts by `params`.

## Summaries

```swift
let rows = try await emails.query()
    .groupBy("params.from_address", as: "sender")
    .count()
    .min("params.date", as: "first")
    .max("params.date", as: "last")
    .having("count", .greaterThan(10))
    .sort("count", .descending)
    .limit(10)
    .rows(as: [String: DocumentValue].self)
```

Use `groupBy(["params.from_address", "params.date"])` for distinct pairs. `sum` and `avg` take numeric fields and also support `as:`. For document queries use `select("file.path", as: "source")` to rename a field. See [Summaries](../manual/query-pipeline.md#summaries).

## Per-group limits

`limitBy(path, n)` keeps up to `n` rows for each value of a field, in the order of the sort. This query returns the latest release of each package:

```swift
struct Release: Decodable {
    let package: String
    let version: String
}

let releases = DocumentCollection(base: "releases", path: "{package}/{version}.md")

let latest = try await releases.query()
    .sort("frontmatter.date", .descending)
    .limitBy("params.package", 1)
    .select("params.package", "params.version")
    .rows(as: Release.self)
```

- The query needs a `sort`. Without one, it throws an error.
- `.limitBy(["params.package", "frontmatter.status"], 1)` keeps the first row for each combination of values.
- You do not have to select the fields.
- It applies after every scan, filter and search, and before the offset and the limit, wherever you call it. `.limit(10)` therefore returns 10 packages.
- Documents where the field is missing or null all have the same value, so only the first of them is kept. Add a filter such as `.filter("thread", .exists())` to leave them out.
- Piq does not know which fields the frontmatter has. With a typo in the name of a frontmatter field, every document lacks the field, and the query returns a single row. A param that the path does not have is an error.

A filter applies first, so it changes which row is kept. `.filter("status", .equals("beta"))` with the query above returns the latest beta of each package, also when the package has a newer stable release. To find the packages whose latest release is a beta, select `frontmatter.status` and filter the array that the query returns.

When the sort and the group fields all come from the path, piq opens far fewer files. See [Cost of per-group limits](../manual/query-pipeline.md#cost-of-per-group-limits).

## Pages of rows

`offset` leaves out rows from the start, after sorting and before the limit. This query returns the third page of 50 messages:

```swift
let page = try await mail.query()
    .sort("frontmatter.date", .descending)
    .offset(100)
    .limit(50)
    .select("file.path", "frontmatter.subject")
    .rows(as: Message.self)
```

An offset past the last row returns no rows. `first(as:)` returns the first row after the offset.

## Custom resolvers

A resolver fetches the records for a query. `DocumentCollection` reads them from Markdown files. Write your own resolver to query records from somewhere else, such as a database or an API:

```swift
struct MailResolver: Resolver {
    let database: MailDatabase
    let fields = [
        "params.id", "frontmatter.from", "frontmatter.subject", "frontmatter.date",
    ]

    func resolve(_ query: ResolverQuery) async throws -> Resolved {
        let (emails, failed) = try await database.emails()
        let records = emails.map { email in
            ResolverRecord(
                params: ["id": .string(email.id)],
                frontmatter: [
                    "from": .string(email.from),
                    "subject": .string(email.subject),
                    "date": .string(email.date),
                ])
        }
        let warnings = failed > 0 ? ["\(failed) emails could not be loaded"] : []
        return Resolved(records: records, warnings: warnings)
    }
}
```

`query()` has the same methods as for files:

```swift
let result = try await MailResolver(database: database).query()
    .filter("from", .contains("acme"))
    .sort("frontmatter.date", .descending)
    .limit(10)
    .select("params.id", "frontmatter.subject")
    .result(as: Message.self)

result.rows       // [Message]
result.warnings   // ["3 emails could not be loaded"]
```

**The resolver fetches the records, and piq does the rest.** Piq applies every scan, filter and search, sorts, applies the [per-group limits](#per-group-limits), applies the offset and the limit, and selects. The resolver above is therefore complete, although it does not look at the query.

- `fields` lists the full path of every field that the resolver has. A query that uses another field, such as `frontmatter.form`, is an error. Piq finds it before it calls the resolver.
- A record groups its values in `params`, `frontmatter`, `body` and `file`. `scan` tests `params`, and `filter` tests `frontmatter`. Leave out a value that the record does not have.
- Records that tie in the sort keep the order in which the resolver returned them. So do all records when the query has no sort.
- A [search](#search-the-text-of-records) needs the text of each record in `body.raw`.
- `rows(as:)` and `first(as:)` work too, but do not return the warnings.
- An error from `resolve` fails the query, and the caller receives the same error.

### Fetch fewer records

`ResolverQuery` describes the query, so that the resolver can pass parts of it to the database:

| Property | Contains |
| --- | --- |
| `fields` | The fields that the query selects, filters, sorts by or groups by, and those that piq [searches](#search-the-text-of-records). Piq ignores the other values of a record |
| `scan`, `filter` | A list of `Condition`, with one for each call. All of them have to match |
| `search` | The text to search for, or nil. Several calls to `search` are joined with spaces |
| `sort` | The path and direction of each sort key |
| `limit` | The sum of the query's offset and limit, or nil when it needs every record. It is always nil when piq searches the records, and when the query uses `limitBy` or a summary |

This resolver lets the database search for the sender, and leaves every other condition to piq:

```swift
func resolve(_ query: ResolverQuery) async throws -> Resolved {
    var sender: String?
    for condition in query.filter {
        if case .field("from", let constraint) = condition,
            case .contains(let text, ignoringCase: false) = constraint.test
        {
            sender = text
        }
    }
    // Without a sender, this returns every email
    let emails = try await database.emails(fromContaining: sender)
    return Resolved(records: emails.map(record))
}
```

A resolver can return too many records, because piq applies the conditions again. **It must never leave out a record that might match**, because piq cannot notice that. These mistakes leave out records:

- **`not` in SQL.** `NOT LIKE` leaves out rows where the column is null. Piq's `not` matches them, so add `OR sender IS NULL`.
- **A looser test inside `not`.** `LIKE` in SQLite ignores the case of the letters A to Z, so it finds more than `.contains("acme")` does. `NOT LIKE` then finds less than `.not(.contains("acme"))` does. Only pass on a `not` when the database applies the test inside it exactly as piq does.
- **`ignoringCase: true` in SQLite.** Piq ignores the case of every letter, but `LIKE` and `lower()` in SQLite do not go beyond A to Z. `LIKE '%émile%'` therefore leaves out `Émile`, which `.contains("émile", ignoringCase: true)` matches. Leave these constraints to piq.
- **Accents in a scan.** Unicode can store `é` as one character, or as `e` and an accent. A scan treats both forms as the same text, because piq converts them to the first form, NFC. `WHERE id = ?` in a database only finds the form that it receives. Store params in NFC and pass `text.precomposedStringWithCanonicalMapping` from Foundation to the database, or leave the scan to piq.
- **New kinds of filters.** Later versions of piq may add cases to `Condition` and `Constraint.Test`. Give a `switch` over them a `default` that leaves the condition to piq, and so fetches more records.
- **Part of an `any` group.** When the database cannot test one of the conditions in the group, leave the whole group to piq. You can ignore a condition of an `all` group, or a whole item of `query.filter`.
- **Types in a scan.** Scans compare params as text, so `.scan("year", .equals(2026))` also matches the text `2026`. A scan that has to equal `nil` matches every record.
- **The limit.** Only stop at `query.limit` when the database has applied every condition and the sort exactly as piq does, and your own search if the resolver has one. Otherwise piq can leave out some of those records, and has too few rows.
- **The offset.** Piq applies it. The resolver does not receive it, and has to return the records that it leaves out too. For `.offset(100).limit(50)`, the limit is 150.

### Search the text of records

Piq can search the records, or the resolver can do it.

**Piq searches** by default. It then needs the text of each record, so add `body.raw` to `fields` and to the records:

```swift
ResolverRecord(
    params: ["id": .string(email.id)],
    frontmatter: ["subject": .string(email.subject)],
    body: ["raw": .string(email.plainText)])
```

- Use plain text, because formatting such as HTML tags can split a phrase.
- Use an empty text for a record without a body. A search fails when a record that matches the scan and the filter has no `body.raw`, or when the resolver does not list this field. Piq would otherwise miss matches.
- Only fetch bodies when `query.fields` contains `body.raw`.
- A limit does not make this search faster, because piq receives every record that the resolver returns. Use the scan and the filter to fetch fewer records.

**The resolver searches** when its `searches` property is true. Use this when the database has a search of its own:

```swift
struct MailResolver: Resolver {
    let database: MailDatabase
    let fields = ["params.id", "frontmatter.from", "frontmatter.subject"]
    let searches = true

    func resolve(_ query: ResolverQuery) async throws -> Resolved {
        // Without a search, this returns every email
        let emails = try await database.emails(matching: query.search)
        return Resolved(records: emails.map(record))
    }
}
```

- The resolver has to apply every search, because piq does not search its records. Piq still applies the scan, the filter, the sort, the group fields, the offset and the limit.
- The database can follow other rules than piq, such as finding `codes` for `code`. Piq cannot check its results, so a record that it leaves out is missing from the rows.
- `query.search` can contain phrases in double quotes. Convert the text if the database writes them in another way.
- `query.fields` only contains `body.raw` when the query uses it outside the search, such as in `select`. The resolver does not need this field for a search.
- If an app needs both kinds of search, declare `let searches: Bool` and set it when you create the resolver, such as `MailResolver(database: database, searches: false)`. Add `body.raw` to its `fields`, and only pass `query.search` to the database when `searches` is true.

### Test a resolver

Create a `ResolverQuery` to test which records the resolver fetches. Every argument has a default:

```swift
let query = ResolverQuery(filter: [.field("from", .contains("acme"))])
let resolved = try await MailResolver(database: testDatabase).resolve(query)
XCTAssertEqual(resolved.records.count, 2)
```

## Install

`Piq` works on ARM and x86-64 processors:

| System | Needs |
| --- | --- |
| macOS | macOS 11 |
| Linux | Swift 6.2 and glibc 2.34 |
| Linux, with the Static Linux SDK | Swift 6.2 |

Swift's [Static Linux SDK](https://www.swift.org/documentation/articles/static-linux-getting-started.html) builds apps that contain their own C library, which is called musl. These apps also run on systems without glibc, such as Alpine:

```bash
swift build --swift-sdk x86_64-swift-linux-musl   # or aarch64-swift-linux-musl
```

Add the package to your `Package.swift`:

```swift
dependencies: [
    .package(url: "https://github.com/djgrant/piq.git", from: "1.0.0")
],
targets: [
    .target(name: "MyApp", dependencies: [.product(name: "Piq", package: "piq")])
]
```

## Rows

- Each property gets the value with the same name, which is the last part of the selected path. `frontmatter.title` decodes to `title`.
- Make a property optional if some documents lack the field. Otherwise a document without it causes a `DecodingError`.
- Decode to `[String: DocumentValue]` to read fields that you do not know in advance.

Two paths can end in the same name, which is an error. So is a wildcard such as `frontmatter.*` beside a path from another namespace, as a document could have a field with the same name. Name rows by path to select both:

```swift
struct Row: Decodable {
    let file: String
    let document: String

    enum CodingKeys: String, CodingKey {
        case file = "params.slug"
        case document = "frontmatter.slug"
    }
}

let rows = try await query.rows(as: Row.self, keys: .path)
```

## Errors

A query throws `PiqError` when it is not valid, or when it cannot read a file. `error.file` is the path of that file. Errors from a [custom resolver](#custom-resolvers) are not changed.

## `PiqConfig`

`PiqConfig` is a separate library for a [`piq.config.swift`](../manual/cli.md#other-config-languages), which describes collections to the `piq` command. Apps do not need it.
