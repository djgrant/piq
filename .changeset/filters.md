---
"piqit": minor
---

`scan()` and `filter()` have new filters:

- `{ gte: '2026-10-01', lt: '2026-12-16' }` matches a range of numbers or text. `gt` and `lte` work too. A param is read as a number when the bound is a number.
- `{ in: ['a', 'b'] }` matches any of the values.
- `{ not: 'a' }` and `{ not: { contains: 'a' } }` match everything that the filter inside does not, which includes documents without the field.
- `{ exists: true }` matches fields that are not missing, null or an empty list.
- `{ word: 'art' }` matches a whole word or phrase.

The `piq` command has them too, such as `--filter date:gte=2026-10-01` and `--filter from:not:contains=noreply`. So does the Swift library, such as `.filter("from", .not(.contains("noreply")))`.

Breaking changes:

- A scan on a param that the path does not have is an error, in `fileMarkdown`, the `piq` command and Swift. Before, it returned no rows. `staticContent` still treats the param as missing.
- Every filter matches a list when it matches any of the items, except `not` and `exists`. Before, only `contains` did. `{ not: 'a' }` leaves out every list that contains `a`.
- A list, an object, a `Date`, `NaN` or infinity as a value to match is an error.
- An undefined test beside another one, such as `{ equals: 'a', contains: undefined }`, is an error. It was ignored before.
- Types only accept filters that suit the field. For example, `contains` needs text or a list of text, and a `Date` field takes text, as piq reads dates as text.
- piq checks filters before it calls a custom resolver, and throws if any of them is invalid.
