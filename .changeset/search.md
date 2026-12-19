---
"piqit": minor
---

`search()` finds documents that contain every word of a text, in any order. Double quotes find a phrase, also when it is wrapped over several lines:

```ts
const rows = await piq
  .from(messages)
  .filter({ from: { contains: 'acme' } })
  .search('"door code" office')
  .select('file.path')
  .exec()
```

It looks in the params, in the frontmatter fields that are text or a list of text, and in the body as it is written. Each word can be in a different place. It finds whole words and ignores case. Files without frontmatter are searched too.

A search with a sort on params and a limit stops reading files when it has enough rows.

The `piq` command has it too, as `--search '"door code" office'`.

With `staticContent`, every item that is searched needs its text in `body.raw`. Export the items with `body: { raw: true }` in `fileMarkdown`. A search of an item without it is an error.

For authors of custom resolvers:

- **To let piq search the records:** add `body.raw` to `fields`, and return the text of each record in it. Return empty text for a record without a body. You do not have to change a resolver that people do not search. A search of records without `body.raw` is an error.
- **To use your own search:** set `searches: true` on the resolver, and apply the text in `query.search`. piq then does not search the records. The default is `false`.
- **Fields and the limit:** when piq searches, `query.fields` also has every field that it searches, and `query.limit` is undefined. A resolver that stops at `query.limit` therefore still returns the right rows.

[Search in a custom resolver](https://github.com/djgrant/piq/blob/main/docs/manual/resolvers.md#search-in-a-custom-resolver) has examples.
