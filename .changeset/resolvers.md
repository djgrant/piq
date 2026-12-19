---
"piqit": minor
---

In TypeScript, a custom resolver only has to fetch records. piq applies the scan, the filter, the sort, the offset and the limit, and then selects:

```ts
interface MailRecord {
  params: { id: string }
  frontmatter: { from: string; date: string }
}

const mail: Resolver<MailRecord> = {
  fields: ['params.id', 'frontmatter.from', 'frontmatter.date'],
  resolve: async (query) => ({ records: await fetchEmails(), warnings: [] }),
}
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
