/**
 * Compares the Blood port with `piq-bench` on the queries of `bench`.
 *
 * Usage: `bun spikes/blood/bench.ts [threads] [rounds]`. Zero threads means the
 * default of each engine.
 */

import { execFileSync } from "node:child_process"
import path from "node:path"
import { MAIL_PATTERN, mailCorpus } from "../../bench/src/corpus"
import { queries } from "../../bench/src/queries"

const threads = process.argv[2] ?? "1"
const rounds = Number(process.argv[3] ?? 9)
const binaries = [
  path.join(import.meta.dirname, "../../target/release/piq-bench"),
  path.join(import.meta.dirname, "build/bench"),
]

const dir = await mailCorpus(10_000, 2_000)
const cases = Object.entries(queries).map(([name, query]) => ({ name, pattern: MAIL_PATTERN, query: query as object }))
cases.push(
  {
    name: "summary per kind",
    pattern: MAIL_PATTERN,
    query: { groupBy: ["frontmatter.kind"], aggregates: ["count", { avg: "frontmatter.size" }] },
  },
  {
    name: "paths only, one year, regex",
    pattern: MAIL_PATTERN.replace("{id}", "{id:[a-z0-9]+}"),
    query: queries["paths only, one year"],
  }
)

/** Returns the faster of two runs. The run before them also starts the threads. */
function run(binary: string, { name, pattern, query }: (typeof cases)[number]) {
  const args = ["query", dir, pattern, JSON.stringify(query), threads, "3"]
  const result = JSON.parse(execFileSync(binary, args, { encoding: "utf8" }))
  return { name, rows: result.rows as number, ms: Math.min(...result.samples.slice(1)) }
}

const samples = cases.map(() => binaries.map(() => [] as number[]))
// Every round runs all queries, so that a short burst of load on the machine does
// not only slow down one of them
for (let round = 0; round < rounds; round++) {
  cases.forEach((item, i) => {
    const order = round % 2 ? [0, 1] : [1, 0]
    const rows = order.map((which) => {
      const result = run(binaries[which], item)
      samples[i][which].push(result.ms)
      return result.rows
    })
    if (rows[0] !== rows[1]) throw new Error(`Different numbers of rows: ${item.name}`)
    // The system can delete the files of a cached archive and keep its directories
    if (rows[0] === 0 && !item.name.includes("no match")) throw new Error(`No rows: ${item.name}`)
  })
}

const median = (values: number[]) => values.toSorted((a, b) => a - b)[values.length >> 1]
console.log("| Query | Rust, fastest ms | Blood, fastest ms | Blood / Rust, median of pairs |\n|---|--:|--:|--:|")
cases.forEach(({ name }, i) => {
  const [rust, blood] = samples[i]
  const ratio = median(blood.map((ms, round) => ms / rust[round]))
  console.log(`| ${name} | ${Math.min(...rust).toFixed(1)} | ${Math.min(...blood).toFixed(1)} | ${ratio.toFixed(2)} |`)
})
