---
"piqit": minor
---

The Swift library has text search. `search()` finds documents that contain every word of a text, and double quotes find an exact phrase:

```swift
let messages = try await mail.query()
    .search("\"door code\" berlin")
    .select("file.path")
    .rows(as: Message.self)
```

For authors of custom resolvers in Swift:

- `ResolverQuery` has the text in `search`. You can ignore it, and piq then searches the records. This needs `body.raw` in `fields` and text in each record, and is an error otherwise.
- To use a search of your own, return `Resolved(records: records, searched: true)`. Piq does not search these records again. They only need the fields in `fieldsWithoutSearch`.

[Text search](https://github.com/djgrant/piq/blob/main/docs/packages/swift.md#text-search) and [Search the text of records](https://github.com/djgrant/piq/blob/main/docs/packages/swift.md#search-the-text-of-records) have the details.
