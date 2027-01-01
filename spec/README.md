# The piq spec

piq's engine and command are written in Rust. Other languages describe collections to it, and run queries through it. This directory defines what all of these must agree on, in forms that any language can read.

| Path | Defines | Run by |
| --- | --- | --- |
| `engine/*.json` | How queries behave | The Rust engine, directly and through the TypeScript, Python and Swift APIs |
| `engine/records/cases.json` | How queries behave on the [records of a custom resolver](#custom-resolvers) | The Rust engine, directly and through the TypeScript, Python and Swift APIs |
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
| `keys` | `"name"` names row values by their last path segment, or by the whole field name for a wildcard. The default is the full path |
| `rows` | Expected rows |
| `error` | Expected failure, instead of `rows`. `error.file` is the file it must name |

Some rules apply to every case:

- Documents that tie on every sort key are ordered by file path. Without a `sort`, all rows are.
- Frontmatter starts and ends with `---` on a line of its own. Spaces and tabs after the dashes are part of the fence. A key such as `---draft` does not end the block.
- Frontmatter is YAML. Valid YAML gives the values of the YAML 1.2 core schema, with these differences: anchors, aliases and tags are text, infinity is text, every number form of JavaScript's `Number()` is a number, and a top-level key with no value is missing. Text that is not valid YAML, such as `title: @sveltejs/kit`, is a string.
- Missing and null values sort last in both directions.
- In a document query, a field that a document lacks is absent from the row. A field that is null is `null`.
- An unquoted scalar key uses its YAML value as the field name. Numbers and booleans use JavaScript's string form and null becomes the empty name. Quote a key to keep its spelling, as in `"007": value`.
- A repeated frontmatter key keeps its first value. This also applies when different spellings give the same name, such as `007` and `7`.
- Numbers sort before all other values, which sort as text. Text sorts by UTF-16 code unit, as JavaScript compares it.
- `scan` and `filter` follow the rules in [Filters](#filters) and [Groups](#groups), and `search` those in [Search](#search).
- `limitBy` follows the rules in [Per-group limits](#per-group-limits), and `offset` and `limit` those in [Offset and limit](#offset-and-limit).
- A param never matches a name that starts with a dot, even when a scan asks for that name. The pattern itself can contain the dot.
- Accented letters in paths can be one character, or a letter and an accent. Both forms match each other, and params are always returned in the first form (NFC). `file.path` is unchanged.
- `$BASE` in an expected value stands for the collection's base.
- `file.path` uses `/` on every platform, including Windows.
- A file that is deleted while a query runs is left out, as if it was never there.
- Symbolic links to files and directories are followed. Broken links are left out.
- A query with a `limit` or an `offset` may not read every file, so cases must not depend on whether a malformed file causes an error in such a query.

### Filters

`scan` tests params and `filter` tests frontmatter fields. Each of them is an object from a name to a filter, or a [group](#groups). Every filter in an object has to match. An object without names places no constraint.

A filter is a plain value (text, number, boolean or null), which means `equals`, or an object with exactly one of these tests. A range counts as one test, and can have a lower bound (`gt` or `gte`), an upper bound (`lt` or `lte`) or both.

| Test | Value | Matches |
| --- | --- | --- |
| `equals` | Text, number, boolean or null | The same value |
| `contains` | Text | Text that contains it. The empty text is in every text |
| `word` | Text | Text that contains it as a [whole word or phrase](#whole-words) |
| `in` | A list of the values that `equals` takes | What `equals` would match for any of them. An empty list matches nothing |
| `gt`, `gte`, `lt`, `lte` | Number or text | `gt` matches values after the bound, and `lt` values before it. `gte` and `lte` also match the bound itself |
| `not` | A plain value or any filter object, also another `not` | Exactly what that filter does not match |
| `exists` | `true` or `false` | `true` matches when there is a value, and `false` when there is not |

**Invalid filters are errors**, even when no file matches the query. Everything that the table does not allow is invalid:

- An unknown name, two tests, or no test.
- A list or an object as a value to equal. This also applies inside `in` and `not`.
- A `word` that is empty, or that only has whitespace as defined by JavaScript's `trim()`.
- A range with two lower bounds (`gt` and `gte`) or two upper bounds (`lt` and `lte`), or with a number for one bound and text for the other. A range where no value fits between the bounds is valid, and matches nothing.
- `ignoreCase` beside `not`, `exists` or a range, even when it is `false`, or with a value that is not a boolean.

**Types are not converted** in a `filter`. `equals` does not match the number 10 to the text `"10"`. `contains` and `word` only match text. Ranges compare numbers with numbers, and text with text by UTF-16 code unit, and never match other values.

**`ignoreCase: true`** works beside `equals`, `contains`, `word` and `in`. It puts both texts in lower case, as JavaScript's `toLowerCase()` does, and then compares them. It does not affect other values.

**A missing field** only matches `exists: false` and some uses of `not`. A field that is null also matches `equals: null`, and does not match a range.

**A list** matches when any of its items does:

- An item that is a list or an object never matches.
- One item has to be within both bounds of a range. The list `[1, 9]` does not match `{ "gt": 3, "lt": 6 }`.
- `not` reverses the result for the whole list. `{ "not": "sam" }` does not match `[sam, alex]`, and matches an empty list.
- `exists` tests the list itself. It is `false` when the field is missing, null or an empty list, and `true` for everything else, such as empty text, an empty object and `[null]`.

**An object** only matches `exists: true` and some uses of `not`.

#### Params

Params are always text, or missing when the path lacks an optional segment. A scan therefore differs from a filter in these ways:

- `equals` and `in` compare numbers and booleans as the text that JavaScript's `String()` gives. `2024` matches the param `2024`, and does not match `02024`.
- When a bound is a number, the param is read as a number, in the same forms as frontmatter numbers. `9`, `09` and `0x9` are all less than 10. A param in any other form does not match, which includes the empty text, text with spaces around a number, and infinity. Text bounds compare with the param as text.
- A scan that is `null` or `{ "equals": null }` places no constraint. It also returns files that lack the param.
- Inside `in` and `not`, null is a value that no param has. `{ "not": null }` matches every file, and `{ "in": [null] }` matches none.
- Accents in every text of the filter are put in NFC first, as params are. A `filter` does not do this.
- A scan on a param that the pattern does not have is an error, whatever its filter is. `staticContent` has no pattern, so it treats the param as missing from every item.

Scans are tested before files are opened. A file that a scan rules out is never opened. An engine may also skip a directory when its name gives params that the scan rules out, but the rows must be the same as when it lists every directory.

#### Whole words

`word` looks for the text exactly as written, including its spaces and punctuation. Both the start and the end of the text it finds must be at a word boundary. When one occurrence is not, later ones still count, including those that overlap it.

The start and the end of the whole text are boundaries. Between two characters (code points, not UTF-16 code units) there is a boundary unless both of them:

- are a letter or a number, which are the Unicode categories `L` and `N`
- and are not in a script that is written without spaces, which are those with `Han`, `Hiragana`, `Katakana` or `Thai` in their `Script_Extensions`

A combining mark, which is the category `M`, belongs to the nearest character before it that is not a mark. It counts as that character. A mark at the start of the text is not a letter or a number.

| Text | `word` | Matches | Why |
| --- | --- | --- | --- |
| `party art` | `art` | Yes | The second occurrence is a word |
| `snake_art` | `art` | Yes | `_` is not a letter or a number |
| `art2` | `art` | No | `2` is a number |
| `日本語` | `本` | Yes | Any position beside a Han character is a boundary |
| `日本art` | `art` | Yes | The same, as one of the two characters is enough |
| `❤️Sale` | `Sale` | Yes | The emoji ends with a mark (U+FE0F), which belongs to the heart |
| `a+` | `+` | Yes | Positions beside punctuation are always boundaries |

With `ignoreCase`, the boundaries are those of the texts in lower case.

### Groups

A group combines objects of filters. `scan` and `filter` can each be a group:

```json
{
  "scan": { "all": [{ "year": { "gte": 2024 } }, { "year": { "not": 2025 } }] },
  "filter": { "any": [
    { "from": { "contains": "acme" } },
    { "from": "sam", "subject": { "word": "invoice" } }
  ] }
}
```

| Group | Matches |
| --- | --- |
| `any` | When at least one item matches |
| `all` | When every item matches |

Each item is an object of filters, or another group. In a `scan`, every name in the group is a param. In a `filter`, every name is a frontmatter field.

**An object is a group when the value of `any` or `all` is a list.** With any other value, these names are a param or a field like every other name, because a filter is never a list. `{ "any": "x" }` and `{ "any": { "in": ["x"] } }` test a field that is called `any`.

**Each item tests a list in a field by itself**, so different items of the group can match different values in that list. `{ "all": [{ "n": { "gt": 3 } }, { "n": { "lt": 6 } }] }` matches the list `[1, 9]`, and `{ "n": { "gt": 3, "lt": 6 } }` does not.

**Invalid groups are errors**, even when no file matches the query:

- A group without items.
- A group with any other key. This includes `any` beside `all`, whatever their values are.
- An item that is not an object, such as text, null or a list.
- An item of `any` that places no constraint, as it would make the group match everything. This is an empty object or, in a `scan`, an object in which every filter is `null` or `{ "equals": null }`, with or without `ignoreCase`. It is also an `all` in which no item places a constraint. An object with another filter beside the null is valid. So is `{ "not": null }`, although it matches every file. As an item of `all`, such an object is valid and has no effect.
- An invalid filter in any item, also when the other items already decide the result. In a `scan`, this includes a param that the pattern does not have, even when its filter is null.

Files that a group in `scan` rules out are never opened.

#### Repeated filters

An API or a command can let people add to `scan` or `filter` several times. All of these calls have to match, as if they were the items of an `all` group. A later call never replaces an earlier one, also when both test the same name. A call can be an object of filters or a group.

- For a list in a field, each call can match a different item. Two calls with one bound each are two filters, and not one range.
- A query only has one `scan` and one `filter`. When every call is an object of filters and no name repeats, the calls become one object. Otherwise, they become an `all` group.

Combining must not hide an error. For example, adding an item to an `all` group without items would make it valid.

### Search

`search` finds documents that contain every word of a text:

```json
{
  "filter": { "from": { "contains": "acme" } },
  "search": "door code",
  "select": ["file.path"]
}
```

It is a part of the query beside `scan` and `filter`. A document has to match all three. A search cannot be in a group, and has no `not`. `search` is always text. Leave it out for a query without a search, because null is an error.

**Words and phrases.** The text of a search is split into terms. Each term is a word or a phrase:

- A double quote (`"`, U+0022) starts a phrase, and the next double quote ends it. Whitespace at the ends of a phrase is ignored, so `"door code "` is the same as `"door code"`.
- Outside quotes, whitespace as defined by JavaScript's `trim()` separates words. A double quote also ends the word before it, so `a"b c"d` has the terms `a`, `b c` and `d`.
- Every other character is part of a word, including punctuation, single quotes and curly quotes. There is no way to search for a double quote.

**A document matches when it contains every term.** The terms can be in any order, and each of them can be in a different place. A term matches a text in the same way as `{ "word": term, "ignoreCase": true }` does, with the [rules for whole words](#whole-words). Each term is put in lower case by itself.

**Whitespace in a phrase** is the only difference from `word`. Each run of whitespace in a phrase matches any run of whitespace in the text, because lines in Markdown and emails are often wrapped. `"door code"` therefore matches `door`, a line break and `code`, and a phrase with a line break matches a space. Whitespace is what JavaScript's `trim()` removes. Both texts are put in lower case before their whitespace is compared.

**The places** are these texts of a document:

| Place | Texts |
| --- | --- |
| `params` | Every param, as a scan tests it. The term is put in NFC for params, and only for params |
| `frontmatter` | Every field that is text, and every item that is text in a field that is a list |
| `body.raw` | The whole body as it is written |

- The document's own fields count, also when the collection does not list them, or does not expose the body.
- Numbers, booleans, objects and lists inside lists in frontmatter are not searched. A param is always text, so `2024` finds the param `2024`, and does not find the frontmatter number 2024.
- The names of fields, `file.path` and other parts of the body, such as `body.html`, are not searched.
- A phrase has to be in one text. It cannot start in one field or list item and continue in another.

| Search | Text | Matches | Why |
| --- | --- | --- | --- |
| `door code` | `The **door** code` | Yes | Both words are in the text |
| `"door code"` | `The **door** code` | No | Formatting is part of the text, so it splits the phrase |
| `"door code"` | `door`, a line break, `code` | Yes | A space matches any run of whitespace |
| `"door code"` | `doorcode` | No | The phrase needs whitespace |
| `code,` | `The code` | No | The comma is part of the word |
| `"door code"` | `Door code.` | Yes | Case is ignored, and punctuation ends a word |

**Invalid searches are errors**, even when no file matches the query:

- A value that is not text, which includes null.
- A text without any terms, such as an empty text or only whitespace.
- A phrase that is empty or only has whitespace, also beside other terms.
- A double quote that is not closed.

**Repeated searches** all have to match, as repeated filters do. An API or a command that lets people search several times joins the texts with a space between them, because a query only has one `search`. Joining must not hide an error. A text without any terms, or with an odd number of double quotes, is an error by itself, so it must not be joined with another text.

**Files** are only opened when they are left after the scan. A search opens all of those, unless the query has enough rows for its limit. It also finds plain Markdown. When only the search needs the frontmatter, a file without a frontmatter block has no fields. It stays an error when the filter, the selection, the sort or a group field needs the frontmatter. Frontmatter that is malformed or not closed is always an error in a search, also when the params contain every term.

### Summaries

```json
{
  "select": [],
  "groupBy": ["sender=params.from_address"],
  "aggregates": ["count", {"min":"first=params.date"}, {"max":"params.date"}],
  "having": {"count":{"gt":10}},
  "sort": [{"path":"count","direction":"desc"}],
  "limit": 10
}
```

A nonempty `groupBy` or `aggregates` requests a summary. Reject nonempty `select` and any `limitBy`. Apply scan, filter and search, group and aggregate all matches, apply `having`, sort, then apply offset and limit. Return flat rows for either key mode. With a zero limit, engines may skip reading records after validating the query. The example has fields `sender`, `count`, `first` and `max_date`.

- Group by the exact combination of field values using the equality rules below. A missing value becomes null. Without aggregates return distinct combinations. Without grouping start with a single group even for empty input.
- `count` includes every document. Field aggregates skip missing and null values. `min` and `max` compare scalars in sort order. Reject lists and objects. Break scalar ties by ascending JSON text. `sum` and `avg` accept only finite numbers. Add the exact binary values and round once to binary64 after any division. Overflow is an error. With no values `count` and `sum` return zero, the rest null.
- Group and aggregate paths must be concrete. The default name is the last segment for a group and `op_segment` for a field aggregate. Use `{"countAs":"articles"}` to name a count. The prefix `name=` renames a field in `groupBy`, an aggregate or `select`. An alias is nonempty and contains no dot or equals sign. Duplicate output names are errors. An equals sign after a dot belongs to the field path.
- `having` requires aggregates. It follows filter rules and can only refer to aggregate output names. Sort by group paths or aggregate output names. Append the group paths in ascending order and declaration order to every sort, even an empty sort. Break any remaining ties by the canonical JSON of the key tuple, with zero normalised and object fields ordered by UTF-16 name.
- The resolver receives the input fields, no source limit and no summary sort. A generator receives the whole summary query and returns flat summary rows in `rows`. Unknown query keys are errors.

### Per-group limits

`limitBy` contains a nonempty `fields` array and a positive integer `limit`. Keep up to that many documents per value, in the order of the sort. This query returns the latest release of each package:

```json
{
  "sort": [{ "path": "frontmatter.date", "direction": "desc" }],
  "limitBy": {"fields":["params.package"],"limit":1},
  "select": ["params.version"]
}
```

With several paths, the limit applies to each combination of values. The fields do not have to be selected.

**Two values are the same** when they have the same type and are equal. Types are not converted, so the number 1 and the text `"1"` are different.

- A field that is missing and a field that is null have the same value. Only the first document without the field is therefore returned. Empty text, an empty list and an empty object are other values.
- Text is compared exactly, including case and the form of its accents. Params from a path always have the same form.
- Numbers are compared as numbers, so `10` and `1e1` are the same, and so are `0` and `-0`.
- Lists are the same when they have the same items in the same order. An item that is null is a value.
- Objects are the same when they have the same fields with the same values, in any order. Inside an object, a field that is null is different from a field that is missing.

**These are errors**, even when no file matches the query:

- A query with a per-group limit and no `sort`, as it would not be clear which row is the first.
- A path that ends in `.*`, or that is not a namespace and a name.
- A param that the pattern does not have, and any other path that cannot exist, as every row would have the same value. `staticContent` has no pattern, so it treats such a param as missing from every item. The engine cannot know which frontmatter fields exist. Only the `piq` command checks their names, when the collection lists them.
- A missing or empty fields list, an invalid path, or a missing, non-integer or non-positive per-group limit.

**Files.** When the sort keys and the group fields all come from the path, the engine opens no other file for a value once it has reached the per-group limit. With a limit, it also stops when it has enough rows. Otherwise it opens every file that the scan keeps, unless the first sort key comes from the path and the query has a limit.

### Offset and limit

`offset` is the number of rows to leave out from the start, and `limit` is the largest number of rows to return. Both are integers of 0 or more, and any other number or type is an error. Both are optional, and each works without the other. Null means the same as leaving them out.

A document query does these steps in this order:

1. Apply `scan`, `filter` and `search`.
2. Sort, with the file path to order rows that tie.
3. Apply the [per-group limit](#per-group-limits), if any.
4. Leave out the first `offset` rows.
5. Return the first `limit` of the rows that remain.

An offset past the last row returns no rows, and is not an error. A limit of 0 always returns no rows.

The sum of the offset and the limit can be larger than the largest integer of a language, so adding them must not overflow. Cases use values up to 2<sup>53</sup> − 1.

With both, the engine stops once it has enough rows for the two together. It does not read the bodies of the rows that it leaves out, unless the query sorts by the body or has to search them. Without a filter or a search, and when every sort key comes from the path, it does not open their files either.

### Custom resolvers

A custom resolver is code that fetches records from somewhere other than Markdown files, such as a database. **The resolver fetches the records, and piq does the rest.** The cases are in `engine/records/cases.json`:

```json
{
  "name": "a resolver receives the sum of the offset and the limit",
  "fields": ["params.id", "frontmatter.n"],
  "records": [
    { "params": { "id": "a" }, "frontmatter": { "n": 2 } },
    { "params": { "id": "b" }, "frontmatter": { "n": 1 } }
  ],
  "query": { "sort": [{ "path": "frontmatter.n" }], "offset": 1, "limit": 2, "select": ["params.id"] },
  "resolver": { "fields": ["params.id", "frontmatter.n"], "limit": 3 },
  "rows": [{ "params.id": "a" }]
}
```

| Field | Meaning |
| --- | --- |
| `fields` | Every field that the resolver has |
| `searches` | `true` when the resolver [does its own search](#searching-records). The default is `false` |
| `records` | What the resolver returns. A case with an `error` only has them when they cause the error |
| `resolver` | Optional. The `fields` and the `limit` that piq must give to the resolver. The order of the fields does not matter to a resolver |
| `keys`, `rows`, `error` | The same as for files |

A query runs in this order:

1. Piq checks the query. When a case has an `error` and no `records`, the error has to occur here, before the resolver is called.
2. The resolver receives the query, with the list of fields that it uses and without its offset. It returns every record that might match. It can return others too.
3. Piq applies the steps in [Offset and limit](#offset-and-limit) to the records, also when the resolver has already filtered or sorted them. It only leaves out the search, and only when the resolver [does its own search](#searching-records). It then selects.

**Fields.** The resolver lists the full path of each of its fields, such as `frontmatter.from`. The namespaces are `params`, `frontmatter`, `body` and `file`. A path that ends in `.*` is an error in this list.

- A query that uses any other field is an error, in `select`, `scan`, `filter`, `sort` or `limitBy`. This includes a scan for null, and a wildcard for a namespace without fields.
- Only a whole namespace has a wildcard, such as `frontmatter.*`. `frontmatter.a.*` is an unknown field.
- A wildcard in `select` stands for the fields in the list. Values that the resolver does not list are ignored.
- The resolver receives each field that the query selects, filters, sorts by or groups by once, with wildcards expanded. It also receives every field that piq [searches](#searching-records).

**Limit.** The resolver receives the sum of the offset and the limit. 0 stays 0. It receives no limit when the query has none, when the sum is larger than 2<sup>53</sup> − 1, when piq has to search the records, or for [per-group limits](#per-group-limits) and [summaries](#summaries). In these cases, the resolver cannot know how many of its records piq leaves out. To keep the rule simple, this includes a limit of 0. A resolver can only stop at the limit when it has applied every filter and the sort exactly as piq does, and its own search if it has one.

**Per-group limits.** The resolver does not receive `limitBy`. It only receives these fields in its list of fields, and piq limits how many records it keeps for each value.

**Records.** A record groups its values by namespace. A namespace can be missing or null when the record has no values in it.

- Records that tie on every sort key keep the order in which the resolver returned them. Without a `sort`, all records do. Their `file.path` does not affect this.
- Values are returned as the resolver gave them. Params can be numbers or booleans, and their accents keep their form.
- A scan tests a param as the text that JavaScript's `String()` gives, in NFC. A param that is null counts as missing. A `sort` uses the value itself, so params that are numbers sort as numbers. Per-group limits also use the value itself.

#### Searching records

A resolver declares whether it does its own search, such as Gmail's. This is a property of the resolver, `searches`, which is false by default. Piq therefore knows who searches before it calls the resolver:

| | Piq searches (`searches` is false) | The resolver searches (`searches` is true) |
| --- | --- | --- |
| `fields` for the resolver | Those that the query selects, filters, sorts by or groups by, and every field in the resolver's list that piq searches | Those that the query selects, filters, sorts by or groups by |
| `limit` for the resolver | None | The sum of the offset and the limit, or none with per-group limits or summaries |
| `body.raw` | The resolver has to list it, and the records need it | Only needed when the query uses it |

The property has no effect on a query without a search. An invalid search is an error in both cases.

**The resolver receives the text** of the `search` as the query has it, after repeated searches are joined. When piq searches, the resolver can ignore the text.

**When piq searches,** it looks in the fields that the resolver lists in `params` and `frontmatter`, and in `body.raw`. The rules are those in [Search](#search). A param that is a number or a boolean is searched as the text that a scan tests.

Piq would miss matches in records without a body, so these are errors:

- The resolver does not list `body.raw`. This error occurs before the resolver is called.
- A record that matches the scan and the filter has no text in `body.raw`. This includes null, and records in which the other fields contain every term. Empty text is valid, and is what a resolver returns for a document without a body.

**When the resolver searches,** its search can follow other rules. Piq does not search the records, as it cannot check the result of another search. It still applies the scan, the filter, the sort, the offset and the limit.

`staticContent` searches its items by the same rules. It has no list of fields, so it searches every param and every frontmatter field of an item, and each item that matches the scan and the filter needs text in `body.raw`.

### Other tests

Cases only cover what someone thought of, so other tests run random queries on random documents, or check what rows cannot show:

| Test | Checks |
| --- | --- |
| `crates/piq-core/tests/random` | The engine returns the same rows as `reference.rs`, a short second engine without any of the shortcuts. An offset and a limit return a part of the full result, also with group fields. Scans, filters and searches only remove rows. Records give the same rows as the reference, in any order, with only the fields that the query needs, and when the resolver stops at its limit or does its own search. Damaged files and invalid patterns never cause a crash |
| `crates/piq-core/tests/random/paths.rs` | Generated patterns and scans find the same files and params as matching every path against a regular expression, including when a param spans directories |
| `crates/piq-core/src/models.rs` | For each example, every combination of matching scan constraints still reaches the file, and every sequence of short reads finds the same closing fence |
| `crates/piq-core/tests/random/frontmatter.rs` | A query for one field agrees with the full parser on damaged YAML. Keys starting with three dashes stay in the frontmatter. [libFuzzer runs the same checks](../crates/README.md#testing-the-engine) |
| `crates/piq-core/tests/random/main.rs` | Reading a generated integer in binary, octal or hexadecimal gives exactly the same bits as converting it directly to a double |
| `crates/piq-core/tests/work.rs` | Queries list, open and read no more files than they need |
| `crates/piq-core/tests/live.rs` | Queries work while other programs add and delete files |
| `crates/piq-cli/tests/random.rs` | A saved config is never out of date |
| `sdks/typescript/tests/yaml.test.ts` | Frontmatter has the same values as in the `yaml` package |
| `sdks/typescript/tests/random.test.ts` | `staticContent` and custom resolvers, which match in TypeScript, return the same rows as the Rust engine |

`pok test` runs a few hundred cases. To run thousands, use `pok test random` locally or start the [Random tests workflow](../.github/workflows/random-tests.yml) manually on GitHub. **When a random test finds a bug in a query, add a case to `engine/`.** The Rust tests print failures in that format.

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

`scan` and `filter` can be [groups](#groups). `limit` is null when the query does not have one. When the query has a [search](#search), `search` is its text. Otherwise the key is missing. The same applies to `limitBy`, which is the [per-group limit](#per-group-limits).

The generator must follow the same rules as the engine. An invalid filter, group or search is an error, and so is a key in `query` that the generator does not know, as ignoring it would return the wrong rows. For document queries the generator must apply the scan, the filter, the search, the sort, per-group limits and the limit, in this order. It then has to write documents to `PIQ_OUTPUT` with their values grouped by namespace:

```json
{ "rows": [{ "params": { "id": "docs" } }] }
```

piq shows what the generator prints, on stderr. A generator has to print the warnings of a resolver, as the answer only has rows.

The generator does not receive the query's `offset`. For `--offset 100 --limit 50`, piq sends a `limit` of 150, and then leaves out the first 100 rows of the answer itself. A limit of 0 stays 0, and `limit` is null when the sum is too large for an integer. piq works this way because the `piq` command can be newer than the generator's library, and an older library would ignore an offset.

### Choosing a generator

| Config | Generator |
| --- | --- |
| `piq.config.ts`, `piq.config.js` | `config/generate.js` in `piqit`, run with Bun, or with Node.js when Bun is not installed |
| `piq.config.swift` | The config itself, run by Swift's interpreter with the library in `sdks/swift` |
| `piq.config.py` | `piqit._generate` in the [selected Python environment](../docs/manual/cli.md#python-configs) |
| `piq.json` with `collections` | None |
| `piq.json` with `generator` | Any command, such as `{ "generator": { "command": ["python3", "collections.py"] } }` |

piq uses the nearest config. In the same directory, the order above decides.

### Adding a language

1. Write a library that turns the language's own types into `fields`, and writes the manifest.
2. Record inputs for the config's source files. Give authors a way to read environment variables and files that records those too.
3. To run it without a `generator` command, add a module to `crates/piq-config/src/generator`.
4. Add a project to `projects/` that describes the same `notes` collection, and compare it in `crates/piq-cli/tests/languages.rs`.
