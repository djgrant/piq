---
"piqit": minor
---

The Swift library can return unique rows. `unique(by:)` keeps the first row for each value of a field, in the order of the sort. This returns the latest release of each package:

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
