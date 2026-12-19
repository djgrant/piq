# The piq spec

piq's engine and command are written in Rust. Other languages describe collections to it, and run queries through it. This directory defines what all of these must agree on, in forms that any language can read.

| Path | Defines | Run by |
| --- | --- | --- |
| `engine/*.json` | How queries behave | The Rust engine, directly and through the TypeScript and Swift APIs |
| `cli/cases.json` | What the `piq` command prints | The native command |
| `projects/` | One project, described in each supported language | The native command |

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

- Rows that tie on every sort key are ordered by file path. Without a `sort`, all rows are.
- Frontmatter is YAML. Valid YAML gives the values of the YAML 1.2 core schema, with these differences: anchors, aliases and tags are text, infinity is text, every number form of JavaScript's `Number()` is a number, and a top-level key with no value is missing. Text that is not valid YAML, such as `title: @sveltejs/kit`, is a string.
- Missing and null values sort last in both directions.
- A field that a document lacks is absent from the row. A field that is null is `null`.
- A repeated frontmatter key keeps its first value.
- Numbers sort before all other values, which sort as text. Text sorts by UTF-16 code unit, as JavaScript compares it.
- A param never matches a name that starts with a dot, even when a scan asks for that name. The pattern itself can contain the dot.
- Accented letters in paths can be one character, or a letter and an accent. Both forms match each other, and params are always returned in the first form (NFC). `file.path` is unchanged.
- `$BASE` in an expected value stands for the collection's base.
- `file.path` uses `/` on every platform, including Windows.
- A file that is deleted while a query runs is left out, as if it was never there.
- Symbolic links to files and directories are followed. Broken links are left out.
- A query with a `limit` may stop before it reads a malformed file, so cases must not depend on whether that file causes an error.

### Other tests

Cases only cover what someone thought of, so other tests run random queries on random documents, or check what rows cannot show:

| Test | Checks |
| --- | --- |
| `crates/piq-core/tests/random` | The engine returns the same rows as `reference.rs`, a short second engine without any of the shortcuts. A limit returns the first rows of the full result. Scans and filters only remove rows. Damaged files and invalid patterns never cause a crash |
| `crates/piq-core/tests/work.rs` | Queries list, open and read no more files than they need |
| `crates/piq-core/tests/live.rs` | Queries work while other programs add and delete files |
| `crates/piq-cli/tests/random.rs` | A saved config is never out of date |
| `sdks/typescript/tests/yaml.test.ts` | Frontmatter has the same values as in the `yaml` package |
| `sdks/typescript/tests/random.test.ts` | `staticContent`, which matches in TypeScript, returns the same rows as the Rust engine |

`pok test` runs a few hundred cases. `pok test random` runs thousands, and so does CI every night. **When a random test finds a bug in a query, add a case to `engine/`.** The Rust tests print failures in that format.

Random text still misses what people really write. `pok test documents <directory>` compares the frontmatter of your own Markdown files with the `yaml` package, and lists each difference.

A change to the rules above needs the same change in `reference.rs`. Keep that file simple enough to check by reading, and do not share code with the engine.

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
      "fields": [{ "name": "subject", "type": "string" }, "kind"],
      "body": ["raw"]
    },
    "links": { "host": "Its resolver runs in JavaScript", "select": ["params.id"] }
  }
}
```

**`inputs` must list everything that could change the manifest.** piq saves the manifest and reuses it until an input changes, so a missing input means that piq keeps using old settings.

- A `file` input can be a directory, which changes when an entry is added or removed. It can also be a path that does not exist yet.
- piq adds the config file itself when the list is not empty.
- With no `inputs`, piq runs the generator every time.
- `"uncacheable": "reason"` has the same effect, for a generator that knows it depends on something that inputs cannot describe.

In a collection, `fields` and `body` are optional. Each field is a name, or an object with a `name` and any of these details:

- `type` is `string`, `number`, `boolean`, `array` or `object`. Leave it out when the type is not known or is something else, such as a date.
- `optional` is `true` when documents may leave the field out.
- `description` says what the field means.

piq shows the details in `--schema`. They do not affect queries, and piq does not check documents against them.

A relative `base` starts at the config's directory.

### Collections that only the generator can query

A collection with `host` has its own code for running queries, such as a custom TypeScript resolver. The value of `host` explains why the engine cannot query it. Optional `scan`, `filter` and `select` lists say which names its queries may use. The `filter` list has the same form as `fields`.

To query such a collection, piq runs the generator again with `PIQ_QUERY` set:

```json
{
  "collection": "links",
  "query": {
    "scan": {},
    "filter": { "url": { "contains": "docs" } },
    "select": ["params.id"],
    "sort": [{ "path": "params.id", "direction": "asc" }],
    "limit": null
  }
}
```

The generator must filter, sort and limit, and then write documents to `PIQ_OUTPUT` with their values grouped by namespace:

```json
{ "rows": [{ "params": { "id": "docs" } }] }
```

### Choosing a generator

| Config | Generator |
| --- | --- |
| `piq.config.ts`, `piq.config.js` | `config/generate.js` in `piqit`, run with Bun, or with Node.js when Bun is not installed |
| `piq.config.swift` | The config itself, run by Swift's interpreter with the library in `sdks/swift` |
| `piq.json` with `collections` | None |
| `piq.json` with `generator` | Any command, such as `{ "generator": { "command": ["python3", "collections.py"] } }` |

piq uses the nearest config. In the same directory, the order above decides.

### Adding a language

1. Write a library that turns the language's own types into `fields`, and writes the manifest.
2. Record inputs for the config's source files. Give authors a way to read environment variables and files that records those too.
3. To run it without a `generator` command, add a module to `crates/piq-config/src/generator`.
4. Add a project to `projects/` that describes the same `notes` collection, and compare it in `crates/piq-cli/tests/languages.rs`.
