/**
 * Compares frontmatter values with the `yaml` package, on random values in
 * many styles and on random pieces of syntax.
 *
 * `PIQ_RANDOM_CASES` sets how many cases to run.
 */

import { expect, test } from "bun:test"
import * as fc from "fast-check"
import { parseFrontmatter } from "piqit/resolvers"
import { Document, isAlias, isCollection, isMap, isScalar, parseDocument, visit } from "yaml"

const numRuns = Number(process.env.PIQ_RANDOM_CASES ?? 500)
const timeout = 60 * 60 * 1000

/** A key with no value is missing at the top level, where YAML has null. */
function withoutEmpty(value: Record<string, unknown>, text: string) {
  const ours = parseFrontmatter(`---\n${text}\n---\n`) as Record<string, unknown>
  for (const key of Object.keys(value)) {
    if (value[key] === null && !(key in ours)) delete value[key]
  }
  return { ours, theirs: value }
}

test("uses the same field names as yaml for scalar keys", () => {
  for (const key of ["~", "null", "Null", "TRUE", "False", "007", "-0", "0x10", "0o17", "1e2", "2.50", "?id"]) {
    const quoted = JSON.stringify(key)
    const text = [
      `${key}: top`,
      `block:\n  ? ${key}\n  : explicit`,
      `map: { ${key} : plain }`,
      `pairs: [${key} : plain, ? ${quoted} : quoted]`,
      `quoted:\n  ${quoted}: literal`,
    ].join("\n")
    const document = parseDocument(text)
    expect(document.errors, text).toEqual([])
    const { ours, theirs } = withoutEmpty(document.toJS(), text)
    expect(ours, text).toEqual(theirs)
  }
})

const word = fc.constantFrom(
  "a", "b c", "true", "null", "~", "12", "1e3", "-", "- x", "a: b", "a:b", "#x", "x #y", "it's", '"',
  "'", "\\", "\\n", "[x]", "{y}", "x, y", "|", ">-", "@x", "%", "`", "&a", "*b", "!c", "?", "? d", "",
  " ", "  z", "\n", "\n\n", "\t", "é", "🎉", ":", "---", "2024-01-05", "long words ".repeat(12)
)
const string = fc.array(word, { maxLength: 4 }).map((words) => words.join(""))
const { value } = fc.letrec((tie) => ({
  value: fc.oneof(
    { depthSize: "small", withCrossShrink: true },
    string,
    fc.constantFrom(null, true, false, 0, -1.5, 42),
    fc.array(tie("value"), { maxLength: 3 }),
    fc.dictionary(string.filter((key) => key !== ""), tie("value"), { maxKeys: 3 })
  ),
}))

test("agrees with the yaml package on any value", () => {
  fc.assert(
    fc.property(
      fc.dictionary(fc.constantFrom("a", "b-c", "d e", "'f'"), value, { maxKeys: 4 }),
      fc.record({
        indent: fc.constantFrom(2, 4),
        indentSeq: fc.boolean(),
        lineWidth: fc.constantFrom(0, 20, 80),
        flow: fc.boolean(),
        defaultStringType: fc.constantFrom(
          "PLAIN", "QUOTE_DOUBLE", "QUOTE_SINGLE", "BLOCK_LITERAL", "BLOCK_FOLDED"
        ),
      }),
      (fields, { flow, ...style }) => {
        const document = new Document(fields, { aliasDuplicateObjects: false })
        for (const { value } of isMap(document.contents) ? document.contents.items : []) {
          if (isCollection(value)) value.flow = flow
        }
        const text = document.toString(style as object)
        // A line of dashes would end the frontmatter
        fc.pre(!/^---[ \t]*$/m.test(text))
        // The package does not write every value in a form that keeps it
        const written = parseDocument(text, { logLevel: "silent" })
        // It can also split an emoji over two lines
        fc.pre(written.errors.length === 0 && text.isWellFormed())
        // It writes a lone `?` or `:` in a list without quotes
        fc.pre(!/^\s*[?:]$/m.test(text))
        // It reads a blank line after an escaped line break as a space
        fc.pre(!/\\\n\s*\n/.test(text))
        const { ours, theirs } = withoutEmpty(written.toJS(), text.replace(/\n$/, ""))
        expect(ours, text).toEqual(theirs)
      }
    ),
    { numRuns }
  )
}, timeout)

const piece = fc.constantFrom(
  "\n", "\n", "\n  ", "\n  ", "\n    ", "\n- ", "\n  - ", "a", "b", "a: ", "b: ", "c:", "- ", "[", "]",
  "{", "}", ", ", ",", '"', "'", "|", ">", "|-", ">+", "#", " # ", " ", ":", "\\n", "''", "1", "true"
)

/** Reports syntax that piq reads as text, or has its own rule for. */
function isUnsupported(document: ReturnType<typeof parseDocument>): boolean {
  let found = false
  visit(document, (_, node) => {
    if (isAlias(node)) found = true
    if ((isScalar(node) || isCollection(node)) && (node.anchor || node.tag)) found = true
    if (node && typeof node === "object" && "key" in node && !isScalar(node.key)) found = true
  })
  return found
}

test("agrees with the yaml package on any valid text", () => {
  fc.assert(
    fc.property(fc.array(piece, { maxLength: 14 }), (pieces) => {
      const text = `a: ${pieces.join("")}`
      // Unlike YAML, piq reads `key:value` without a space
      fc.pre(!/^[\w-]+:[^\s]/m.test(text))
      // The yaml package drops a colon that starts a line, instead of reporting it
      fc.pre(!/(^\s*|[[\]{},]\s*):/m.test(text))
      // It also drops spaces that `|1` says are text
      fc.pre(!(/[|>][-+]?\d/.test(text) && /^ +$/m.test(text)))
      // It accepts text without an indent, which YAML does not allow in a map
      fc.pre(text.split("\n").every((line) => /^($|[ #[\]{}]|- |-$|[\w-]+:( |$))/.test(line)))
      fc.pre(!(/["']/.test(text) && /^[#[\]{}]/m.test(text)))
      fc.pre(/^a:\s*[[{]/.test(text) || !/^[[\]{}]/m.test(text))
      const document = parseDocument(`${text}\n`, { uniqueKeys: true, logLevel: "silent" })
      fc.pre(document.errors.length === 0 && document.warnings.length === 0)
      fc.pre(!isUnsupported(document))
      const { ours, theirs } = withoutEmpty(document.toJS(), text)
      expect(ours, text).toEqual(theirs)
    }),
    { numRuns, maxSkipsPerRun: 1000 }
  )
}, timeout)
