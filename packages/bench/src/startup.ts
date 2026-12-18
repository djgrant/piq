/**
 * Measures what a `piq` command costs before it reads any documents.
 *
 * Each case is a whole process, timed from spawn to exit. Cases build on each
 * other, so the cost of a step is the difference between two rows.
 */

import path from "node:path"
import { printTable, summarise } from "./stats.js"

const root = path.resolve(import.meta.dir, "..")
const zodProject = path.join(root, "fixtures/zod")
const plainProject = path.join(root, "fixtures/plain")
const cli = path.resolve(root, "../cli/dist/cli.js")
const native = path.resolve(root, "../../target/release/piq")
const query = ["notes", "--select", "frontmatter.title"]
const runs = Number(process.argv[2] ?? 30)

const load = (specifier: string) => ["bun", "-e", `await import(${JSON.stringify(specifier)})`]

const cases: Array<{ name: string; cwd: string; cmd: string[] }> = [
  { name: "spawn floor (/usr/bin/true)", cwd: root, cmd: ["/usr/bin/true"] },
  { name: "rg --version", cwd: root, cmd: ["rg", "--version"] },
  { name: "node, empty program", cwd: root, cmd: ["node", "-e", "0"] },
  { name: "bun, empty program", cwd: root, cmd: ["bun", "-e", "0"] },
  { name: "bun + piqit", cwd: root, cmd: load("piqit") },
  { name: "bun + resolvers", cwd: root, cmd: load("@piqit/resolvers") },
  { name: "bun + zod", cwd: root, cmd: load("zod") },
  { name: "bun + config without zod", cwd: root, cmd: load(path.join(plainProject, "piq.config.ts")) },
  { name: "bun + config with zod", cwd: root, cmd: load(path.join(zodProject, "piq.config.ts")) },
  { name: "Bun CLI --help (no config)", cwd: root, cmd: ["bun", cli, "--help"] },
  { name: "Bun CLI query, no zod", cwd: plainProject, cmd: ["bun", cli, ...query] },
  { name: "Bun CLI query, zod", cwd: zodProject, cmd: ["bun", cli, ...query] },
  { name: "native CLI --help (no config)", cwd: root, cmd: [native, "--help"] },
  { name: "native CLI query, zod, saved", cwd: zodProject, cmd: [native, ...query] },
  { name: "native CLI query, zod, not saved", cwd: zodProject, cmd: [native, ...query, "--no-cache"] },
]

const samples = cases.map((): number[] => [])
// Cases are interleaved so background load affects them all equally
for (let run = -3; run < runs; run++) {
  for (const [i, { name, cwd, cmd }] of cases.entries()) {
    const start = Bun.nanoseconds()
    const result = Bun.spawnSync(cmd, { cwd, stdout: "ignore", stderr: "pipe" })
    const elapsed = (Bun.nanoseconds() - start) / 1e6
    if (result.exitCode !== 0) throw new Error(`${name}: ${result.stderr.toString()}`)
    if (run >= 0) samples[i].push(elapsed)
  }
}

printTable(
  `CLI startup (${runs} runs, ms)`,
  cases.map(({ name }, i) => {
    const { median, p95 } = summarise(samples[i])
    return { case: name, median: median.toFixed(1), p95: p95.toFixed(1) }
  })
)
