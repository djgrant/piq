/**
 * Runs the language-neutral conformance cases against the TypeScript engine.
 * See conformance/README.md for the case format.
 */

import { afterAll, beforeAll, describe, expect, test } from "bun:test"
import { mkdir, mkdtemp, readdir, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"
import { from, type StandardSchema } from "piqit"
import { fileMarkdown, FrontmatterParseError, type BodyOptions } from "@piqit/resolvers"

interface ConformanceCase {
  name: string
  files: Record<string, string>
  filesBase64?: Record<string, string>
  missingBase?: boolean
  pattern: string
  body?: BodyOptions
  query: {
    scan?: Record<string, unknown>
    filter?: Record<string, unknown>
    select: string[]
    sort?: Array<{ path: string; direction?: "asc" | "desc" }>
    limit?: number
  }
  rows?: Array<Record<string, unknown>>
  error?: { file?: string }
}

const casesDir = path.resolve(import.meta.dir, "../../../conformance")
const anySchema: StandardSchema<Record<string, unknown>> = {
  "~standard": {
    version: 1,
    vendor: "conformance",
    validate: (value) => ({ value: value as Record<string, unknown> }),
  },
}

let root: string
beforeAll(async () => {
  root = await mkdtemp(path.join(tmpdir(), "piq-conformance-"))
})
afterAll(() => rm(root, { recursive: true, force: true }))

async function writeCase(base: string, testCase: ConformanceCase): Promise<void> {
  if (testCase.missingBase) return
  await mkdir(base, { recursive: true })
  const contents = [
    ...Object.entries(testCase.files),
    ...Object.entries(testCase.filesBase64 ?? {}).map(
      ([file, data]) => [file, Buffer.from(data, "base64")] as const
    ),
  ]
  for (const [file, data] of contents) {
    const target = path.join(base, file)
    await mkdir(path.dirname(target), { recursive: true })
    await writeFile(target, data)
  }
}

function runCase(base: string, { pattern, body, query }: ConformanceCase): Promise<unknown[]> {
  const resolver = fileMarkdown({ base, path: pattern, frontmatter: anySchema, body })
  // The cases are plain data, so the builder's static types do not apply
  let builder = from(resolver) as any
  if (query.scan) builder = builder.scan(query.scan)
  if (query.filter) builder = builder.filter(query.filter)
  for (const { path, direction } of query.sort ?? []) builder = builder.sort(path, direction)
  if (query.limit !== undefined) builder = builder.limit(query.limit)
  return builder.select(Object.fromEntries(query.select.map((p) => [p, p]))).exec()
}

/** Drops undefined fields, which JSON cases express as absent */
const toJson = (rows: unknown[]) => JSON.parse(JSON.stringify(rows)) as unknown[]
const asSet = (rows: unknown[]) => rows.map((row) => JSON.stringify(row)).sort()

for (const file of (await readdir(casesDir)).filter((name) => name.endsWith(".json")).sort()) {
  const cases = (await Bun.file(path.join(casesDir, file)).json()) as ConformanceCase[]

  describe(`conformance: ${file}`, () => {
    cases.forEach((testCase, index) => {
      test(testCase.name, async () => {
        const base = path.join(root, file, String(index))
        await writeCase(base, testCase)

        if (testCase.error) {
          const error = await runCase(base, testCase).then(
            () => undefined,
            (reason: unknown) => reason
          )
          expect(error).toBeInstanceOf(Error)
          if (testCase.error.file) {
            expect(error).toBeInstanceOf(FrontmatterParseError)
            expect((error as FrontmatterParseError).filePath).toEndWith(testCase.error.file)
          }
          return
        }

        const rows = toJson(await runCase(base, testCase))
        const expected = JSON.parse(
          JSON.stringify(testCase.rows).replaceAll("$BASE", base)
        ) as unknown[]
        if (testCase.query.sort) expect(rows).toEqual(expected)
        else expect(asSet(rows)).toEqual(asSet(expected))
      })
    })
  })
}
