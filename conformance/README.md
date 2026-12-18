# Conformance cases

These JSON files define how a piq engine must behave. They contain no TypeScript, so an engine in any language can run the same cases.

Each file holds an array of cases:

| Field | Meaning |
| --- | --- |
| `name` | Unique description of the behaviour |
| `files` | File contents by path, relative to the collection base |
| `filesBase64` | The same, for contents that are not valid UTF-8 text |
| `pattern` | The collection's path pattern |
| `body` | Body parts the collection exposes (optional) |
| `query` | `scan`, `filter`, `select`, `sort` and `limit`, as plain data |
| `rows` | Expected rows, keyed by the full select path |
| `missingBase` | The base directory is not created |
| `requires` | Optional features the case needs, which an engine may not support yet |
| `error` | Expected failure, instead of `rows` |

## Rules

- Rows are compared in order when the query has a `sort`. Otherwise order is unspecified and rows are compared as a set.
- Rows that tie on every sort key are ordered by file path, ascending.
- A field that is missing from a document is absent from the row. A field that is explicitly null is `null`.
- A repeated frontmatter key keeps its first value.
- `$BASE` in an expected value stands for the collection base.
- `error.file` is the file that must be named in the failure. When several files are malformed, the engine may report any of them.
- With an early-terminating `limit`, a malformed file that the query did not need may go unreported. Cases must not depend on this either way.
- Strings sort by UTF-16 code unit, as JavaScript compares them.
