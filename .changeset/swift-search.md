---
"piqit": minor
---

The Swift library has text search. `search()` finds documents that contain every word of a text, and double quotes find a phrase:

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
