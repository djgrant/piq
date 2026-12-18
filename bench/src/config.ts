/**
 * Measures how long each kind of config takes to load, before and after a
 * change to it. Each sample is a whole `piq` command on three documents.
 *
 * Usage: bun src/config.ts [runs=15]
 */

import { appendFile, cp, mkdir, mkdtemp, rm, symlink } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"
import { printTable, summarise } from "./stats.js"

const repo = path.resolve(import.meta.dir, "../..")
const piq = path.join(repo, "target/release/piq")
const runs = Number(process.argv[2] ?? 15)
const work = await mkdtemp(path.join(tmpdir(), "piq-bench-config-"))

// A PATH with Node.js but not Bun
const nodeOnly = path.join(work, "bin")
await mkdir(nodeOnly)
await symlink(Bun.which("node")!, path.join(nodeOnly, "node"))

const cases = [
  { name: "piq.json", project: "json", file: "piq.json", edit: " " },
  { name: "TypeScript with zod, Bun", project: "typescript", file: "piq.config.ts", edit: "\n//" },
  {
    name: "TypeScript with zod, Node.js",
    project: "typescript",
    file: "piq.config.ts",
    edit: "\n//",
    env: { PATH: `${nodeOnly}:/usr/bin:/bin` },
  },
  ...(Bun.which("swift")
    ? [{ name: "Swift", project: "swift", file: "piq.config.swift", edit: "\n//" }]
    : []),
]

const rows = []
for (const { name, project, file, edit, env } of cases) {
  const dir = path.join(work, name)
  await cp(path.join(repo, "spec/projects", project), dir, { recursive: true, dereference: true })
  await rm(path.join(dir, "node_modules"), { recursive: true, force: true })
  await symlink(path.join(repo, "node_modules"), path.join(dir, "node_modules"))
  const run = () => {
    const start = Bun.nanoseconds()
    const { exitCode, stderr } = Bun.spawnSync([piq, "notes", "--select", "params.slug"], {
      cwd: dir,
      env: { ...process.env, PIQ_CACHE_DIR: path.join(work, "cache"), ...env },
    })
    const elapsed = (Bun.nanoseconds() - start) / 1e6
    if (exitCode !== 0) throw new Error(`${name}: ${stderr}`)
    return elapsed
  }
  const first = run()
  const [changed, unchanged]: number[][] = [[], []]
  for (let i = 0; i < runs; i++) {
    await appendFile(path.join(dir, file), edit)
    // piq does not save a config that changed in the last 20 ms
    await Bun.sleep(30)
    changed.push(run())
    unchanged.push(run())
  }
  rows.push({
    config: name,
    "first ever ms": first.toFixed(1),
    "after a change ms": summarise(changed).median.toFixed(1),
    "p95 ms": summarise(changed).p95.toFixed(1),
    "unchanged ms": summarise(unchanged).median.toFixed(1),
  })
}
printTable(`Loading a config (${runs} runs)`, rows)
await rm(work, { recursive: true })
