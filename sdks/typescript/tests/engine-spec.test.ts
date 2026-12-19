/**
 * Runs the shared cases in `spec/engine` through the TypeScript API, which runs the
 * Rust engine. The filter cases also run through `staticContent`, which matches in
 * TypeScript.
 * See spec/README.md for the case format.
 */

import { afterAll, beforeAll, describe, expect, test } from "bun:test"
import { mkdir, mkdtemp, readdir, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"
import { from, staticContent, type StandardSchema } from "piqit"
import { fileMarkdown, parseFrontmatter, DocumentError, type BodyOptions } from "piqit/resolvers"

interface EngineCase {
  name: string
  files: Record<string, string>
  filesBase64?: Record<string, string>
  missingBase?: boolean
  collection: { path: string; body?: Array<keyof BodyOptions> }
  keys?: "path" | "name"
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

const casesDir = path.resolve(import.meta.dir, "../../../spec/engine")
const anySchema: StandardSchema<Record<string, unknown>> = {
  "~standard": {
    version: 1,
    vendor: "spec",
    validate: (value) => ({ value: value as Record<string, unknown> }),
  },
}

let root: string
beforeAll(async () => {
  root = await mkdtemp(path.join(tmpdir(), "piq-spec-"))
})
afterAll(() => rm(root, { recursive: true, force: true }))

async function writeFiles(base: string, testCase: EngineCase): Promise<void> {
  if (testCase.missingBase) return
  await mkdir(base, { recursive: true })
  const contents = [
    ...Object.entries(testCase.files),
    ...Object.entries(testCase.filesBase64 ?? {}).map(
      ([file, data]) => [file, new Uint8Array(Buffer.from(data, "base64"))] as const
    ),
  ]
  for (const [file, data] of contents) {
    const target = path.join(base, file)
    await mkdir(path.dirname(target), { recursive: true })
    await writeFile(target, data)
  }
}

function createResolver(base: string, { collection }: EngineCase) {
  return fileMarkdown({
    base,
    path: collection.path,
    frontmatter: anySchema,
    body: Object.fromEntries((collection.body ?? []).map((part) => [part, true])),
  })
}

function runQuery(resolver: any, { keys, query }: EngineCase): Promise<unknown[]> {
  // The cases are plain data, so the builder's static types do not apply
  let builder = from(resolver) as any
  if (query.scan) builder = builder.scan(query.scan)
  if (query.filter) builder = builder.filter(query.filter)
  for (const { path, direction } of query.sort ?? []) builder = builder.sort(path, direction)
  if (query.limit !== undefined) builder = builder.limit(query.limit)
  // Aliasing each path to itself gives rows keyed by the full path
  return keys === "name"
    ? builder.select(...query.select).exec()
    : builder.select(Object.fromEntries(query.select.map((p) => [p, p]))).exec()
}

/** Drops undefined fields, which JSON cases express as absent */
const toJson = (rows: unknown[]) => JSON.parse(JSON.stringify(rows)) as unknown[]
const asSet = (rows: unknown[]) => rows.map((row) => JSON.stringify(row)).sort()

for (const file of (await readdir(casesDir)).filter((name) => name.endsWith(".json")).sort()) {
  const cases = (await Bun.file(path.join(casesDir, file)).json()) as EngineCase[]

  describe(`spec/engine/${file}`, () => {
    cases.forEach((testCase, index) => {
      test(testCase.name, async () => {
        const base = path.join(root, file, String(index))
        await writeFiles(base, testCase)

        if (testCase.error) {
          // Some errors are thrown while the resolver is being created
          const error = await Promise.try(() =>
            runQuery(createResolver(base, testCase), testCase)
          ).then(
            () => undefined,
            (reason: unknown) => reason
          )
          expect(error).toBeInstanceOf(Error)
          if (testCase.error.file) {
            expect(error).toBeInstanceOf(DocumentError)
            expect((error as DocumentError).filePath).toEndWith(testCase.error.file)
          }
          return
        }

        const rows = toJson(await runQuery(createResolver(base, testCase), testCase))
        const expected = JSON.parse(
          JSON.stringify(testCase.rows).replaceAll("$BASE", base.replaceAll(path.sep, "/"))
        ) as unknown[]
        if (testCase.query.sort) expect(rows).toEqual(expected)
        else expect(asSet(rows)).toEqual(asSet(expected))
      })
    })
  })
}

describe("spec/engine/filters.json with staticContent", async () => {
  const cases = (await Bun.file(path.join(casesDir, "filters.json")).json()) as EngineCase[]

  cases.forEach((testCase, index) => {
    test(testCase.name, async () => {
      if (testCase.error) {
        await expect(runQuery(staticContent([]), testCase)).rejects.toThrow()
        return
      }
      const base = path.join(root, "static", String(index))
      await writeFiles(base, testCase)
      // Read separately, as some cases have files without frontmatter
      const exported = await createResolver(base, testCase).resolve({
        select: ["params.*", "file.path"],
      })
      const documents = exported.map(({ params, file }) => {
        const name = path.relative(base, file!.path).replaceAll(path.sep, "/")
        return { params, file, frontmatter: parseFrontmatter(testCase.files[name]) ?? {} }
      })
      const rows = toJson(await runQuery(staticContent(documents), testCase))
      expect(asSet(rows)).toEqual(asSet(testCase.rows!))
    })
  })
})
