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
- A custom resolver can receive a group as `spec.scan` or `spec.filter`. Reading a field from them, such as `spec.scan.year`, is now a type error until you check for a group with `isGroup` from `piqit`. Calls for different fields still arrive as one plain object.
- For a query with an offset, the `limit` that a custom resolver receives is the sum of the offset and the limit. The resolver must not apply the offset, as piq does that afterwards.
