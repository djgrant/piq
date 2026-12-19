---
"piqit": minor
---

The Swift library has custom resolvers, which query records from a database, an API or any other place. A resolver lists its fields and fetches the records, and piq filters, sorts and selects:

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
