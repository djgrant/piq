/**
 * Times queries that scan on directory names, and counts the directories and
 * files that they list.
 *
 * Usage: bun src/directories.ts [runs=30] [piq-bench...]
 *
 * Each `piq-bench` is a build of the engine to compare, such as one from
 * `main` and one from a branch. The default is this checkout's release build.
 */

import { mkdir, rename, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"
import { isComplete } from "./archive.js"
import { printTable, summarise } from "./stats.js"

// Change this when the generated files change, so that old copies are not used
const VERSION = 1

/** Mail in a directory for each mailbox, and in it a directory for each day. */
const PATTERN = "{mailbox}/{date}/{time} {from} - {subject}.md"
const mailboxes = ["INBOX", "Sent", "Archive", "Newsletters"]
const senders = ["alice", "bob", "carol", "dave", "billing", "support"]
const subjects = ["Kickoff notes", "Invoice", "Weekly summary", "Re contract", "Travel plans"]
const PER_DAY = 2

const runs = Number(process.argv[2] ?? 30)
const root = path.resolve(import.meta.dir, "../..")
const programs = process.argv.slice(3)
if (!programs.length) programs.push(path.join(root, "target/release/piq-bench"))

/**
 * Creates an archive with this many days of mail, if it does not exist yet
 * or has lost files.
 *
 * @returns The directory holding the mailboxes
 */
async function archive(days: number): Promise<string> {
  const dir = path.join(tmpdir(), "piq-bench", `mailboxes-v${VERSION}-${days}`)
  if (await isComplete(dir, days * mailboxes.length * PER_DAY)) return dir
  const partial = `${dir}.partial`
  await rm(partial, { recursive: true, force: true })
  const start = Date.UTC(2023, 0, 1)
  for (const [m, mailbox] of mailboxes.entries()) {
    for (let day = 0; day < days; day++) {
      const date = new Date(start + day * 86_400_000).toISOString().slice(0, 10)
      const folder = path.join(partial, mailbox, date)
      await mkdir(folder, { recursive: true })
      for (let i = 0; i < PER_DAY; i++) {
        const n = (day * PER_DAY + i) * mailboxes.length + m
        const time = `${String(8 + i * 5).padStart(2, "0")}-${String(n % 60).padStart(2, "0")}`
        const from = senders[n % senders.length]
        const subject = subjects[n % subjects.length]
        const text = `---\nfrom: ${from}@example.com\nsubject: ${subject}\nsent_at: ${date}\n---\n\nHello\n`
        await writeFile(path.join(folder, `${time} ${from} - ${subject}.md`), text)
      }
    }
  }
  await rm(dir, { recursive: true, force: true })
  await rename(partial, dir)
  return dir
}

/** March 2023, which every archive has. */
const march = { gte: "2023-03-01", lt: "2023-04-01" }
const inbox = { contains: "inbox", ignoreCase: true }
const select = ["file.path", "frontmatter.subject"]
const queries: Record<string, object> = {
  "date range": { scan: { date: march }, select },
  "substring, ignoring case": { scan: { mailbox: inbox }, select },
  "date range and substring": { scan: { date: march, mailbox: inbox }, select },
  // The sender is in the file's name, so every directory is listed
  "no scan on directories": { scan: { from: { contains: "alice" } }, select },
}

const rows = []
// About 1,200 and 10,000 files
for (const days of [150, 1250]) {
  const base = await archive(days)
  const files = days * mailboxes.length * PER_DAY
  for (const [name, query] of Object.entries(queries)) {
    for (const program of programs) {
      const args = ["query", base, PATTERN, JSON.stringify(query), "0", String(runs)]
      const result = Bun.spawnSync([program, ...args])
      if (result.exitCode !== 0) throw new Error(result.stderr.toString().trim())
      const stats = JSON.parse(result.stdout.toString())
      rows.push({
        files,
        query: name,
        build: program,
        rows: stats.rows,
        // Builds of 1.2.0 and older do not count directories
        "dirs listed": stats.dirsListed ?? "n/a",
        "files listed": stats.listed,
        opened: stats.opened,
        "median ms": summarise(stats.samples).median.toFixed(2),
        "fastest ms": Math.min(...stats.samples).toFixed(2),
      })
    }
  }
}
printTable(`Scans on directory names (${runs} runs)`, rows)
