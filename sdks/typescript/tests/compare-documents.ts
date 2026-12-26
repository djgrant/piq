/**
 * Lists the frontmatter fields in a directory that piq reads differently from
 * the `yaml` package. Run it with `pok test documents <directory>`.
 *
 * Some differences are intended. See the rules in spec/README.md.
 */

import { isDeepStrictEqual } from "node:util"
import { Glob } from "bun"
import path from "node:path"
import { parseFrontmatter } from "piqit/resolvers"
import { parseDocument } from "yaml"

const directory = path.resolve(process.argv[2] ?? ".")
const counts = { files: 0, withoutFrontmatter: 0, invalid: 0, fields: 0, different: 0 }
const show = (value: unknown) => (JSON.stringify(value) ?? "missing").slice(0, 200)

for await (const file of new Glob("**/*.{md,mdx,markdown}").scan(directory)) {
  counts.files++
  const text = await Bun.file(path.join(directory, file)).text()
  let ours: Record<string, unknown> | null
  try {
    ours = parseFrontmatter(text) as Record<string, unknown> | null
  } catch (error) {
    counts.invalid++
    console.log(`${file}\n  ${(error as Error).message}`)
    continue
  }
  const yaml = /^\ufeff?---[ \t]*\r?\n([^]*?)^---[ \t]*$/m.exec(text)?.[1]
  if (!ours || yaml === undefined) {
    counts.withoutFrontmatter++
    continue
  }
  const document = parseDocument(yaml, { uniqueKeys: false, logLevel: "silent" })
  const theirs = document.toJS() as Record<string, unknown> | null
  if (document.errors.length > 0 || (theirs !== null && typeof theirs !== "object")) {
    counts.invalid++
    console.log(`${file}\n  not valid YAML, piq reads ${show(ours)}`)
    continue
  }
  for (const key of new Set([...Object.keys(ours), ...Object.keys(theirs ?? {})])) {
    counts.fields++
    const [a, b] = [ours[key], theirs?.[key]]
    // A top-level key with no value is missing
    if (isDeepStrictEqual(a, b) || (a === undefined && b === null)) continue
    counts.different++
    console.log(`${file}\n  ${key}\n    piq   ${show(a)}\n    yaml  ${show(b)}`)
  }
}
console.log(counts)
