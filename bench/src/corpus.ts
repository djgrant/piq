/**
 * Generates a repeatable mail archive, so that results can be compared
 * between runs and machines.
 */

import { mkdir, rename, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"
import { isComplete } from "./archive.js"

// Change this when the generated files change, to discard old copies
const VERSION = 1

export const MAIL_PATTERN = "{year}/{date} {time} - {from} - {subject} [{id}].md"

const senders = ["alice", "bob", "carol", "dave", "billing", "support"]
const subjects = ["Kickoff notes", "Invoice", "Weekly summary", "Re: contract", "Travel plans"]
const words = "the quarterly report covers shipping delays and new pricing for every region".split(" ")

/** A small generator with a fixed seed, as Math.random cannot be seeded */
function createRandom(seed: number): () => number {
  let state = seed
  return () => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0
    return state / 2 ** 32
  }
}

/**
 * Creates the archive if it does not exist yet or has lost files.
 *
 * `kind` is spread so that a query can be pointed at a known position:
 * `invoice` is 1 message in 20, `only-newest` and `only-oldest` are each a
 * single message.
 *
 * @returns The directory holding the messages
 */
export async function mailCorpus(count: number, bodyBytes: number): Promise<string> {
  const dir = path.join(tmpdir(), "piq-bench", `mail-v${VERSION}-${count}-${bodyBytes}`)
  if (await isComplete(dir, count)) return dir

  const partial = `${dir}.partial`
  await rm(partial, { recursive: true, force: true })
  const random = createRandom(42)
  const pick = <T>(items: T[]): T => items[Math.floor(random() * items.length)]
  const start = Date.UTC(2021, 0, 1)
  const step = (Date.UTC(2026, 0, 1) - start) / count

  for (let year = 2021; year <= 2025; year++) {
    await mkdir(path.join(partial, String(year)), { recursive: true })
  }
  for (let i = 0; i < count; i++) {
    const iso = new Date(start + i * step).toISOString()
    const date = iso.slice(0, 10)
    const time = iso.slice(11, 19).replaceAll(":", "-")
    const from = pick(senders)
    const subject = pick(subjects).replace(":", "")
    const id = i.toString(36).padStart(6, "0")
    const kind =
      i === count - 1 ? "only-newest" : i === 0 ? "only-oldest" : i % 20 === 7 ? "invoice" : "message"
    let body = ""
    while (body.length < bodyBytes) body += `${pick(words)} `
    await writeFile(
      path.join(partial, date.slice(0, 4), `${date} ${time} - ${from} - ${subject} [${id}].md`),
      `---
message_id: "<${id}.${Math.floor(random() * 1e12)}@mail.example.com>"
thread_id: ${Math.floor(random() * 1e12).toString(36)}
from: ${from}@example.com
to: [me@example.com, team@example.com]
cc: []
subject: "${subject}"
sent_at: ${iso}
received_at: ${iso}
kind: ${kind}
labels:
  - inbox
  - ${pick(["work", "home", "archive"])}
unread: ${random() < 0.1}
size: ${Math.floor(random() * 100_000)}
---

${body}
`
    )
  }
  await rm(dir, { recursive: true, force: true })
  await rename(partial, dir)
  return dir
}
