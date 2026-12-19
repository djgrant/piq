/**
 * Times queries, and compares them with other ways to get the same answer.
 *
 * Usage: bun src/query.ts [messages=10000] [bodyBytes=2000] [runs=15]
 *
 * Files are in the operating system's cache, so this measures CPU and system
 * call cost rather than disk speed.
 */

import fastGlob from "fast-glob"
import matter from "gray-matter"
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises"
import { availableParallelism, tmpdir } from "node:os"
import path from "node:path"
import { from, type StandardSchema } from "piqit"
import { fileMarkdown } from "piqit/resolvers"
import { MAIL_PATTERN, mailCorpus } from "./corpus.js"
import { printTable, summarise } from "./stats.js"

const [count, bodyBytes, runs] = [10_000, 2_000, 15].map((fallback, i) =>
  Number(process.argv[i + 2] ?? fallback)
)
const root = path.resolve(import.meta.dir, "../..")
const nativeBin = path.join(root, "target/release/piq-bench")
const nativeCli = path.join(root, "target/release/piq")
const base = await mailCorpus(count, bodyBytes)

interface Query {
  scan?: Record<string, unknown>
  filter?: Record<string, unknown>
  search?: string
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
  // Years are directories, so older ones are never listed
  "latest invoice, sorted by year": {
    ...latest("invoice"),
    sort: [{ path: "params.year", direction: "desc" }, ...newest],
  },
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
  "search, no match": { search: "absent", select: ["file.path"] },
  "search, words in every body": { search: "shipping delays", select: ["file.path"] },
  // A phrase costs more than words, as piq also has to join the whitespace in each text
  "search, phrase in most bodies": { search: '"shipping delays"', select: ["file.path"] },
  "search, latest 10": {
    search: "shipping delays",
    sort: newest,
    limit: 10,
    select: ["file.path"],
  },
}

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

async function fromJavaScript(query: Query): Promise<unknown[]> {
  // The queries are plain data, so the builder's static types do not apply
  let builder = from(resolver) as any
  if (query.scan) builder = builder.scan(query.scan)
  if (query.filter) builder = builder.filter(query.filter)
  if (query.search !== undefined) builder = builder.search(query.search)
  for (const { path, direction } of query.sort ?? []) builder = builder.sort(path, direction)
  if (query.limit !== undefined) builder = builder.limit(query.limit)
  return builder.select(Object.fromEntries(query.select.map((p) => [p, p]))).exec()
}

function inProcess(
  query: Query,
  { threads = 0, pattern = MAIL_PATTERN } = {}
): { samples: number[] } & Record<string, number> {
  const result = JSON.parse(
    spawn([nativeBin, "query", base, pattern, JSON.stringify(query), `${threads}`, `${runs + 2}`])
  )
  return { ...result, samples: result.samples.slice(2) }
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

const times = []
const stages = []
for (const [name, query] of Object.entries(queries)) {
  const rows = await fromJavaScript(query)
  const javascript = summarise(await sample(() => fromJavaScript(query)))
  const native = inProcess(query)
  times.push({
    query: name,
    rows: rows.length,
    "Rust ms": summarise(native.samples).median.toFixed(2),
    "from JavaScript ms": javascript.median.toFixed(2),
    "p95 ms": javascript.p95.toFixed(2),
  })
  stages.push({
    query: name,
    listed: native.listed,
    opened: native.opened,
    "list ms": native.listMs.toFixed(2),
    "match ms": native.matchMs.toFixed(2),
    "read ms": native.readMs.toFixed(2),
    "finish ms": native.finishMs.toFixed(2),
  })
}
printTable("Queries", times)
printTable("Where the time goes in Rust (last run)", stages)

const regexPattern = MAIL_PATTERN.replace("{id}", "{id:[a-z0-9]+}")
printTable("Matching paths, with no files opened", [
  { pattern: "plain params", ...format(inProcess({ select: ["params.id"] }).samples) },
  {
    pattern: "one param with a regex",
    ...format(inProcess({ select: ["params.id"] }, { pattern: regexPattern }).samples),
  },
])

const floor = (n: number) =>
  JSON.parse(spawn([nativeBin, "floor", base, String(n), String(runs + 2)])).samples.slice(2)
printTable("Reading the first 8 KB of every file, with no parsing", [
  { program: "native, 1 thread", ...format(floor(1)) },
  { program: "native, 4 threads", ...format(floor(4)) },
  { program: `native, ${threads} threads`, ...format(floor(threads)) },
])

const scaling = []
for (const n of [1, 2, 4, 6, 8, 12]) {
  scaling.push({ threads: n, ...format(inProcess(queries["latest, no match"], { threads: n }).samples) })
}
printTable("Full scan by thread count", scaling)

const project = await mkdtemp(path.join(tmpdir(), "piq-bench-project-"))
await writeFile(
  path.join(project, "piq.json"),
  JSON.stringify({ collections: { mail: { base, path: MAIL_PATTERN } } })
)
const cli = (kind: string, ...sort: string[]) => [
  ...[nativeCli, "mail", "--config", path.join(project, "piq.json"), "--filter", `kind=${kind}`],
  ...[...sort, "params.date:desc", "params.time:desc"].flatMap((key) => ["--sort", key]),
  ...["--limit", "1"],
  ...["--select", "file.path,frontmatter.subject"],
]
printTable("Whole commands, from spawn to exit", [
  { command: "piq, latest invoice", ...format(await sample(() => spawn(cli("invoice")))) },
  {
    command: "piq, latest invoice, sorted by year",
    ...format(await sample(() => spawn(cli("invoice", "params.year:desc")))),
  },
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
