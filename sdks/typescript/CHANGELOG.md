# piqit

## 1.0.0-rc.2

### Patch Changes

- d6d341f: Scans find file names with accents that are saved in either Unicode form, as programs on macOS often save them differently from how people type them. Params are returned in the composed form (NFC).

## 1.0.0-rc.1

### Major Changes

- 0c90bf7: Queries now run in a native engine, written in Rust.

  - `fileMarkdown` works in Node.js as well as Bun, and reads files on other threads.
  - The `piq` command is a native program. It starts in about 3 ms, and loads a `piq.config.ts` only when it changes. Declare environment variables that a config uses with `inputs` and `env()`.
  - Queries with a limit stop reading files early when the sort starts with path params.
  - `piq <collection> --schema` shows each field's type and description, and whether it is optional. `piq.json` and other generators can give these details in `fields`.
  - Projects can use `piq.json` or `piq.config.swift` instead of a TypeScript config.

  Breaking changes:

  - `@piqit/resolvers` is now part of `piqit`. Import `fileMarkdown` from `piqit/resolvers`, and `staticContent` from `piqit`.
  - `@piqit/cli` is no longer published. Install the `piq` command with the script in the CLI manual, and import `defineConfig` from `piqit/config`.
  - `fileMarkdown` and `piq` need macOS, Linux with glibc, or 64-bit Windows. `staticContent` still runs anywhere.
  - Node.js 22.18 or Bun is needed to load a `piq.config.ts`.
  - The `frontmatterParse` option is removed.
  - `piqit/resolvers` does not have the old exports `compilePattern`, `createParamsSchema`, `slugify`, `extractHeadings`, `markdownToHtml` or the functions that read frontmatter from files. `parseFrontmatter` and `parseMarkdownBody` remain.
  - `FrontmatterParseError` is now `DocumentError`.
  - Missing and null values sort last in both directions.
  - Sorting a field that mixes numbers and strings puts the numbers first.
  - `file.path` uses `/` on Windows too.
  - Symbolic links to files and directories are followed.
  - A repeated frontmatter key keeps its first value.
  - Frontmatter values follow YAML. Maps and nested lists are objects and arrays, where they were text. Comments are removed, escapes in quoted text are replaced, `>` joins lines, and `|` and `>` text ends with a line break.
  - Lists without indent, and `|-` and `>-` text, now work.
  - An undefined value in `filter()` is an error, with `staticContent` too.
  - `staticContent` treats `{ equals: null }` in `scan()` as no constraint, as `fileMarkdown` does.
