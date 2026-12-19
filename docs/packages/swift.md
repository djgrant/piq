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

The methods mean the same as in the [query pipeline](../manual/query-pipeline.md). When you call `scan` or `filter` several times, every call has to match, even when they test the same name.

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

## Install

`Piq` works on ARM and x86-64 processors:

| System | Needs |
| --- | --- |
| macOS | macOS 11 |
| Linux | Swift 6.2 and glibc 2.34 |
| Linux, with the Static Linux SDK | Swift 6.2, and a version of `Piq` after 1.0.0-rc.2 |

Swift's [Static Linux SDK](https://www.swift.org/documentation/articles/static-linux-getting-started.html) builds apps that contain their own C library, which is called musl. These apps also run on systems without glibc, such as Alpine:

```bash
swift build --swift-sdk x86_64-swift-linux-musl   # or aarch64-swift-linux-musl
```

Version 1 is a release candidate, so ask for an exact version:

```swift
dependencies: [
    .package(url: "https://github.com/djgrant/piq.git", exact: "1.0.0-rc.2")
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

A query throws `PiqError` when it is not valid, or when it cannot read a file. `error.file` is the path of that file.

## `PiqConfig`

`PiqConfig` is a separate library for a [`piq.config.swift`](../manual/cli.md#other-config-languages), which describes collections to the `piq` command. Apps do not need it.
