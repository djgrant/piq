---
"piqit": minor
---

`search()` finds documents that contain every word of a text, in any order. Double quotes find an exact phrase:

```ts
const rows = await piq
  .from(messages)
  .filter({ from: { contains: 'acme' } })
  .search('"door code" office')
  .select('file.path')
  .exec()
```

It looks in the params, in the frontmatter fields that are text or a list of text, and in the body as it is written. Each word can be in a different place. It finds whole words and ignores case.

A search with a sort on params and a limit stops reading files when it has enough rows.

The `piq` command has it too, as `--search '"door code" office'`.

With `staticContent`, every item that is searched needs its text in `body.raw`. Export the items with `body: { raw: true }` in `fileMarkdown`. A search of an item without it is an error.

For authors of custom resolvers:

- **To let piq search the records:** add `body.raw` to `fields`, and return the text of each record in it. Return empty text for a record without a body. You do not have to change a resolver that people do not search. A search of records without `body.raw` is an error.
- **To use your own search:** the resolver receives the text in `query.search`. Return `searched: true` beside `records`, and piq does not search them again.
- **Fields:** with a search, `query.fields` also has every field that piq searches. `query.fieldsWithoutSearch` leaves out those that only the search needs, which is enough when you return `searched: true`.
- **The limit:** a resolver that stops at `query.limit` must also apply the search before it stops. Check this before you update, as it can otherwise return too few rows.

[Search in a custom resolver](https://github.com/djgrant/piq/blob/main/docs/manual/resolvers.md#search-in-a-custom-resolver) has examples.
