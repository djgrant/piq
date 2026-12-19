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

The methods mean the same as in the [query pipeline](../manual/query-pipeline.md). A second `scan` or `filter` on the same name replaces the first.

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
