---
"piqit": minor
---

`scan()` and `filter()` take groups. `any` matches when at least one item does, and `all` when every item does:

```ts
.filter({ any: [{ from: { contains: 'acme' } }, { subject: { word: 'invoice' } }] })
```

`offset(50)` leaves out the first 50 rows, after sorting and before the limit.

The `piq` command has `--offset`, and its `--scan` and `--filter` flags also take a JSON object, which can be a group. The Swift library has `.offset(50)`, and groups such as `.filter(.any(.field("from", .contains("acme")), .field("to", .contains("acme"))))`.

Breaking changes:

- In TypeScript, `scan()`, `filter()`, `sort()`, `offset()` and `limit()` return a new query, as `select()` does, and no longer change the query that you call them on. Code that ignores the result, such as `if (recent) query.filter(...)`, now has no effect. Write `query = query.filter(...)` instead.
- When `scan()` or `filter()` is called again for the same field, both calls have to match. Before, the second call replaced the first. This also applies to repeated `--scan` and `--filter` flags, and to Swift.
- With `--filter scores:gt=3 --filter scores:lt=6`, a different item of a list can match each flag. Before, the two flags were one range that a single item had to match. For such a range, use `--filter '{ "scores": { "gt": 3, "lt": 6 } }'`.
- An object with a list under `any` or `all` is a group. Filters on fields with these names still work, as a filter is never a list.
- `filter(undefined)`, `filter(null)` and `scan(null)` are errors. So is anything else that is not a plain object, such as a `Map`. They were ignored before.
- In Swift, `Constraint` is no longer `Encodable`.

For authors of custom resolvers:

A custom resolver applies `scan` and `filter` in its own code, and piq does not notice when it ignores one. TypeScript reports the first change below, but plain JavaScript does not. Check your resolver before you update, or it can return the wrong rows.

- **Groups:** `spec.scan` and `spec.filter` can be a group, so `spec.scan.year` is a type error until you check with `isGroup` from `piqit`. Throw an error if your resolver does not support groups: `if (isGroup(spec.scan)) throw new Error('Groups are not supported')`.
- **Repeated calls:** calls for different fields still arrive as one plain object. Calls for the same field arrive as an `all` group.
- **New filters:** a constraint can also have `in`, `not`, `exists`, `word`, `gt`, `gte`, `lt` or `lte`. Support them, or throw an error for those that you do not support. `not` also matches records without the field, which `NOT LIKE` in SQL leaves out.
- **Lists:** each filter matches a list when it matches any of the items.
- **Offset:** the resolver does not receive the offset and must not apply it. piq leaves out the first rows afterwards, so the `limit` in the spec is the sum of the offset and the limit.
- **The `piq` command:** update `piqit` in your project together with the command. Earlier versions of `piqit` do not know groups or the new filters.

[Custom resolvers](https://github.com/djgrant/piq/blob/main/docs/manual/resolvers.md#groups-in-a-custom-resolver) has examples.
