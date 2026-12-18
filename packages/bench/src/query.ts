/**
 * Compares piq engines with other ways to answer the same query.
 *
 * Usage: bun src/query.ts [messages=10000] [bodyBytes=2000] [runs=15]
 *
 * Files are in the operating system's cache, so this measures CPU and system
 * call cost rather than disk speed.
 */

import { dlopen, CString, ptr } from "bun:ffi"
import fastGlob from "fast-glob"
import matter from "gray-matter"
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises"
import { availableParallelism, tmpdir } from "node:os"
import path from "node:path"
import { from, type StandardSchema } from "piqit"
import { fileMarkdown } from "@piqit/resolvers"
import { MAIL_PATTERN, mailCorpus } from "./corpus.js"
import { printTable, summarise } from "./stats.js"

const [count, bodyBytes, runs] = [10_000, 2_000, 15].map((fallback, i) =>
  Number(process.argv[i + 2] ?? fallback)
)
const root = path.resolve(import.meta.dir, "../../..")
const nativeBin = path.join(root, "target/release/piq-bench")
const nativeCli = path.join(root, "target/release/piq")
const library = path.join(
  root,
  `target/release/libpiq.${process.platform === "darwin" ? "dylib" : "so"}`
)
const base = await mailCorpus(count, bodyBytes)

interface Query {
  scan?: Record<string, unknown>
  filter?: Record<string, unknown>
  select: string[]
  sort?: Array<{ path: string; direction?: "asc" | "desc" }>
  limit?: number
}

const newest = [
  { path: "params.date", direction: "desc" as const },
  { path: "params.time", direction: "desc" as const },
]
const latest = (kind: string): Query => ({
  filter: { kind },
  sort: newest,
  limit: 1,
  select: ["file.path", "frontmatter.subject"],
})
const queries: Record<string, Query> = {
  "latest invoice (1 in 20)": latest("invoice"),
  "latest, only match is oldest": latest("only-oldest"),
  "latest, no match": latest("absent"),
  "paths only, one year": { scan: { year: "2024" }, select: ["params.id"] },
  "all rows, 2 fields": { select: ["frontmatter.subject", "frontmatter.from"] },
  "top 10 by frontmatter": {
    sort: [{ path: "frontmatter.size", direction: "desc" }],
    limit: 10,
    select: ["frontmatter.subject"],
  },
  "latest 10 invoices with bodies": {
    ...latest("invoice"),
    limit: 10,
    select: ["params.id", "body.raw"],
  },
}

// ---------------------------------------------------------------------------
// Engines. Each returns the number of rows, so that answers can be compared.
// ---------------------------------------------------------------------------

const schema: StandardSchema<Record<string, unknown>> = {
  "~standard": {
    version: 1,
    vendor: "bench",
    validate: (value) => ({ value: value as Record<string, unknown> }),
  },
}
const resolver = fileMarkdown({
  base,
  path: MAIL_PATTERN,
  frontmatter: schema,
  body: { raw: true },
})

async function typescript(query: Query): Promise<unknown[]> {
  // The queries are plain data, so the builder's static types do not apply
  let builder = from(resolver) as any
  if (query.scan) builder = builder.scan(query.scan)
  if (query.filter) builder = builder.filter(query.filter)
  for (const { path, direction } of query.sort ?? []) builder = builder.sort(path, direction)
  if (query.limit !== undefined) builder = builder.limit(query.limit)
  return builder.select(Object.fromEntries(query.select.map((p) => [p, p]))).exec()
}

const { symbols } = dlopen(library, {
  piq_query: { args: ["ptr", "usize"], returns: "ptr" },
  piq_free: { args: ["ptr"], returns: "void" },
})
const request = (query: Query) =>
  JSON.stringify({ root: "/", collection: { base, path: MAIL_PATTERN, body: ["raw"] }, query })
const timeNative = (query: Query, threads = 0): { samples: number[] } & Record<string, number> =>
  JSON.parse(
    spawn([nativeBin, "query", base, MAIL_PATTERN, JSON.stringify(query), String(threads), String(runs + 2)])
  )

function nativeFromJs(query: Query): unknown[] {
  const bytes = new TextEncoder().encode(request(query))
  const result = symbols.piq_query(ptr(bytes), bytes.length)!
  const json = new CString(result).toString()
  symbols.piq_free(result)
  const { rows, error } = JSON.parse(json)
  if (error) throw new Error(error.message)
  return rows
}

/** What a script would typically do for the latest-message queries */
async function handwritten(kind: string): Promise<unknown[]> {
  const files = await fastGlob("*/*.md", { cwd: base, absolute: true })
  const found: Array<{ file: string; subject: string }> = []
  let next = 0
  await Promise.all(
    Array.from({ length: 32 }, async () => {
      while (next < files.length) {
        const file = files[next++]
        // Passing options turns off gray-matter's cache, which would
        // otherwise make every run after the first one free
        const { data } = matter(await readFile(file, "utf8"), {})
        if (data.kind === kind) found.push({ file, subject: data.subject })
      }
    })
  )
  return found.sort((a, b) => (path.basename(a.file) < path.basename(b.file) ? 1 : -1)).slice(0, 1)
}

async function sample(run: () => unknown): Promise<number[]> {
  const times: number[] = []
  for (let i = -2; i < runs; i++) {
    const start = Bun.nanoseconds()
    await run()
    if (i >= 0) times.push((Bun.nanoseconds() - start) / 1e6)
  }
  return times
}

function spawn(cmd: string[]): string {
  const result = Bun.spawnSync(cmd, { stdout: "pipe", stderr: "pipe" })
  // ripgrep exits with 1 when it finds no match
  if (result.exitCode !== 0 && !(cmd[0] === "rg" && result.exitCode === 1)) {
    throw new Error(`${cmd[0]}: ${result.stderr.toString()}`)
  }
  return result.stdout.toString()
}

const format = (samples: number[]) => {
  const { median, p95 } = summarise(samples)
  return { "median ms": median.toFixed(2), "p95 ms": p95.toFixed(2) }
}

// ---------------------------------------------------------------------------
// Report
// ---------------------------------------------------------------------------

console.log(`${count} messages, ${bodyBytes} byte bodies, ${runs} runs, files cached`)
const threads = availableParallelism()

const engineRows = []
const stageRows = []
for (const [name, query] of Object.entries(queries)) {
  const expected = await typescript(query)
  const sameRows = (rows: unknown[]) => {
    const key = (list: unknown[]) => {
      const texts = list.map((row) => JSON.stringify(row))
      return (query.sort ? texts : texts.sort()).join("\n")
    }
    return key(rows) === key(expected)
  }
  if (!sameRows(nativeFromJs(query))) throw new Error(`Engines disagree on: ${name}`)

  const ts = await sample(() => typescript(query))
  const ffi = await sample(() => nativeFromJs(query))
  const native = timeNative(query)
  const tsMedian = summarise(ts).median
  const ffiMedian = summarise(ffi).median
  engineRows.push({
    query: name,
    rows: expected.length,
    "TypeScript ms": tsMedian.toFixed(2),
    "Rust ms": summarise(native.samples.slice(2)).median.toFixed(2),
    "Rust from JS ms": ffiMedian.toFixed(2),
    "JS speedup": `${(tsMedian / ffiMedian).toFixed(1)}x`,
  })
  stageRows.push({
    query: name,
    listed: native.listed,
    opened: native.opened,
    "list ms": native.listMs.toFixed(2),
    "match ms": native.matchMs.toFixed(2),
    "read ms": native.readMs.toFixed(2),
    "finish ms": native.finishMs.toFixed(2),
  })
}
printTable("Engines, in process", engineRows)
printTable("Rust engine, where the time goes (last run)", stageRows)

const floor = (n: number) =>
  JSON.parse(spawn([nativeBin, "floor", base, String(n), String(runs + 2)])).samples.slice(2)
printTable("Reading the first 8 KB of every file, with no parsing", [
  { program: "native, 1 thread", ...format(floor(1)) },
  { program: "native, 4 threads", ...format(floor(4)) },
  { program: `native, ${threads} threads`, ...format(floor(threads)) },
])

const scaling = []
for (const n of [1, 2, 4, 6, 8, 12]) {
  scaling.push({ threads: n, ...format(timeNative(queries["latest, no match"], n).samples.slice(2)) })
}
printTable("Rust engine, full scan by thread count", scaling)

const project = await mkdtemp(path.join(tmpdir(), "piq-bench-project-"))
await writeFile(
  path.join(project, "piq.json"),
  JSON.stringify({ collections: { mail: { base, path: MAIL_PATTERN } } })
)
const cli = (kind: string) => [
  ...[nativeCli, "mail", "--config", path.join(project, "piq.json"), "--filter", `kind=${kind}`],
  ...["--sort", "params.date:desc", "--sort", "params.time:desc", "--limit", "1"],
  ...["--select", "file.path,frontmatter.subject"],
]
printTable("Whole commands, from spawn to exit", [
  { command: "piq, latest invoice", ...format(await sample(() => spawn(cli("invoice")))) },
  { command: "piq, only match is oldest", ...format(await sample(() => spawn(cli("only-oldest")))) },
  {
    command: "rg -l, same match (no sort)",
    ...format(await sample(() => spawn(["rg", "-l", "^kind: only-oldest$", base]))),
  },
  {
    command: "rg -l -m1, invoices (no sort)",
    ...format(await sample(() => spawn(["rg", "-l", "-m1", "^kind: invoice$", base]))),
  },
])

printTable("Handwritten script: fast-glob, gray-matter, 32 reads at once", [
  { query: "latest, only match is oldest", ...format(await sample(() => handwritten("only-oldest"))) },
])

await rm(project, { recursive: true })
