# The piq spec

piq has parts written in Rust, TypeScript and Swift. This directory holds what they must agree on, in forms that any language can read.

| Path | Defines | Run by |
| --- | --- | --- |
| `engine/*.json` | How queries behave | The Rust engine and the TypeScript `fileMarkdown` resolver |
| `cli/cases.json` | What the `piq` command prints | The native CLI and the Bun CLI |
| `projects/` | One project, described in each supported language | The native CLI |

Add a case here when you change how a query or command behaves. Tests that live with one implementation should only cover what is specific to it.

## Engine cases

Each case creates some files, runs a query, and lists the rows it must return:

```json
{
  "name": "exact scan narrows to one value",
  "files": { "2024/a.md": "", "2025/b.md": "" },
  "collection": { "path": "{year}/{slug}.md" },
  "query": { "scan": { "year": "2024" }, "select": ["params.slug"] },
  "rows": [{ "params.slug": "a" }]
}
```

| Field | Meaning |
| --- | --- |
| `files` | File contents by path, relative to the collection's base |
| `filesBase64` | The same, for contents that are not valid UTF-8 |
| `missingBase` | The base directory is not created |
| `collection` | The collection, without its `base` |
| `keys` | `"name"` names row values by their last path segment. The default is the full path |
| `rows` | Expected rows |
| `error` | Expected failure, instead of `rows`. `error.file` is the file it must name |

Some rules apply to every case:

- Rows are compared in order when the query has a `sort`. Otherwise their order is not specified.
- Rows that tie on every sort key are ordered by file path.
- Missing and null values sort last in both directions.
- A field that a document lacks is absent from the row. A field that is null is `null`.
- A repeated frontmatter key keeps its first value.
- Strings sort by UTF-16 code unit, as JavaScript compares them.
- `$BASE` in an expected value stands for the collection's base.
- A query with a `limit` may stop before it reads a malformed file, so cases must not depend on whether that file causes an error.

## Config manifests

A project can describe its collections with a program, which piq calls a generator. The generator writes a manifest, and piq reads nothing else from it. Any language can therefore describe a project.

piq runs the generator in the config's directory with two environment variables:

- `PIQ_CONFIG` is the path of the config file.
- `PIQ_OUTPUT` is the path where the generator must write its manifest.

```json
{
  "version": 1,
  "inputs": [
    { "type": "file", "path": "/work/mail/piq.config.ts" },
    { "type": "env", "name": "MAIL_DIR" }
  ],
  "collections": {
    "mail": {
      "base": "/mail/work",
      "path": "{date} - {subject}.md",
      "fields": ["subject", "kind"],
      "body": ["raw"]
    },
    "links": { "host": "Its resolver runs in JavaScript" }
  }
}
```

**`inputs` must list everything that could change the manifest.** piq saves the manifest and reuses it until an input changes, so a missing input means that piq keeps using old settings.

- A `file` input can be a directory, which changes when an entry is added or removed. It can also be a path that does not exist yet.
- piq adds the config file itself when the list is not empty.
- With no `inputs`, piq runs the generator every time.
- `"uncacheable": "reason"` has the same effect, for a generator that knows it depends on something that inputs cannot describe.

In a collection, `fields` and `body` are optional. A relative `base` starts at the config's directory. A collection with `host` can only be queried by the generator's own language, and its value explains why.

### Choosing a generator

piq uses the nearest `piq.config.ts`, `piq.config.js` or `piq.json`. For the first two, it runs the generator in `@piqit/cli` with Bun.

`piq.json` holds either the collections themselves or a command to run:

```json
{ "generator": { "command": ["swift", "run", "--quiet", "piq-config"] } }
```

### Adding a language

1. Write a library that turns the language's own types into `fields`, and writes the manifest.
2. Record inputs for the config's source files. Give authors a way to read environment variables and files that records those too.
3. Add a project to `projects/` that describes the same `notes` collection, and compare it in `crates/piq-cli/tests/languages.rs`.
