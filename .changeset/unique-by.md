---
"piqit": minor
---

`uniqueBy()` keeps only the first row for each value of a field, in the order of the sort. This returns the latest release of each package:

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
