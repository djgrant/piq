/**
 * Compares the speed of two builds of piq on this machine.
 *
 * Usage: bun src/compare.ts <base dir> <head dir> [rounds=20]
 *
 * Each directory contains a `piq` and a `piq-bench`. Slowdowns are printed as
 * a warning, which GitHub Actions shows on the run and the pull request. They
 * do not change the exit code.
 */

import { mkdtemp, rm } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"
import { MAIL_PATTERN, mailCorpus } from "./corpus.js"
import { queries } from "./queries.js"
import { printTable, summarise } from "./stats.js"

/** How many times slower a case has to be before it is reported. */
const LIMIT = 1.5

const [baseDir, headDir] = process.argv.slice(2, 4).map((dir) => path.resolve(dir))
const rounds = Number(process.argv[4] ?? 20)
const project = path.resolve(import.meta.dir, "../fixtures/zod")
const mail = await mailCorpus(5_000, 2_000)
const work = await mkdtemp(path.join(tmpdir(), "piq-bench-compare-"))

function spawn(dir: string, program: string, args: string[]): string {
  // Each build saves configs in its own cache, because the format can differ
  const env = { ...process.env, PIQ_CACHE_DIR: path.join(work, path.basename(dir)) }
  const result = Bun.spawnSync([path.join(dir, program), ...args], { cwd: project, env })
  if (result.exitCode !== 0) throw new Error(result.stderr.toString().trim())
  return result.stdout.toString()
}

/** Returns the fastest of a few runs, as other programs only ever add time. */
function timeQuery(dir: string, query: object): number {
  const args = ["query", mail, MAIL_PATTERN, JSON.stringify(query), "0", "4"]
  return Math.min(...JSON.parse(spawn(dir, "piq-bench", args)).samples)
}

function timeCommand(dir: string, args: string[]): number {
  const times = Array.from({ length: 4 }, () => {
    const start = Bun.nanoseconds()
    spawn(dir, "piq", args)
    return (Bun.nanoseconds() - start) / 1e6
  })
  return Math.min(...times)
}

const cases: Record<string, (dir: string) => number> = {
  "start piq, no config": (dir) => timeCommand(dir, ["--help"]),
  "start piq, saved config": (dir) => timeCommand(dir, ["notes", "--select", "frontmatter.title"]),
}
for (const [name, query] of Object.entries(queries)) cases[name] = (dir) => timeQuery(dir, query)

const median = (samples: number[]) => summarise(samples).median

const rows = []
const warnings: string[] = []
for (const [name, time] of Object.entries(cases)) {
  const base: number[] = []
  const head: number[] = []
  try {
    // The first run of the command loads the config and saves it
    time(baseDir)
    time(headDir)
    for (let round = 0; round < rounds; round++) {
      // Take turns, so that a change in the machine's speed affects both
      if (round % 2) head.push(time(headDir))
      base.push(time(baseDir))
      if (!(round % 2)) head.push(time(headDir))
    }
  } catch (error) {
    // For example, main does not have a feature that a new query uses
    warnings.push(`${name}: not compared. ${error instanceof Error ? error.message : error}`)
    continue
  }
  const ratio = median(head.map((ms, i) => ms / base[i]))
  if (ratio >= LIMIT) {
    const times = `${median(base).toFixed(2)} ms to ${median(head).toFixed(2)} ms`
    warnings.push(`${name}: ${ratio.toFixed(1)} times slower, from ${times}`)
  }
  rows.push({
    case: name,
    "main ms": median(base).toFixed(2),
    "this ms": median(head).toFixed(2),
    "this / main": ratio.toFixed(2),
  })
}
await rm(work, { recursive: true })

if (rows.length) printTable(`Speed compared with main (${rounds} rounds)`, rows)
if (warnings.length) {
  // A single warning, because GitHub Actions shows at most 10 from each step
  const text = warnings.join("\n")
  // GitHub Actions needs line breaks to be escaped
  const escaped = text.replaceAll("%", "%25").replaceAll("\r", "%0D").replaceAll("\n", "%0A")
  console.log(process.env.GITHUB_ACTIONS ? `::warning title=Speed check::${escaped}` : `\nWarning:\n${text}`)
} else {
  console.log(`\nNo case is ${LIMIT} or more times slower`)
}
