import { execFileSync } from "node:child_process"
import { mkdtempSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import type { Runner } from "@pokit/core"
import { root } from "./native"

/**
 * Downloads artifacts from a commit's CI run, and waits for the run if it has
 * not finished. One machine cannot build for every platform.
 *
 * @param pattern - Matches the artifacts' names. Each becomes a directory
 * @param use - Receives a directory, which is deleted afterwards
 */
export async function withArtifacts(
  r: Runner,
  commit: string,
  pattern: string,
  use: (dir: string) => void | Promise<void>
) {
  const list = ["--workflow", "ci.yml", "--commit", commit, "--limit", "1", "--json", "databaseId"]
  const [run] = JSON.parse(
    execFileSync("gh", ["run", "list", ...list], { cwd: root, encoding: "utf8" })
  )
  if (!run) throw new Error(`CI has not run for ${commit}. Push it and try again`)
  const id = String(run.databaseId)
  await waitForRun(r, id)

  const dir = mkdtempSync(path.join(tmpdir(), "piq-artifacts-"))
  try {
    await r.exec(["gh", "run", "download", id, "--pattern", pattern, "--dir", dir])
    await use(dir)
  } finally {
    rmSync(dir, { recursive: true })
  }
}

/**
 * Waits for a CI run to pass. `gh run watch` would do this, but it prints the
 * whole run again every few seconds when it is not writing to a terminal.
 */
async function waitForRun(r: Runner, id: string) {
  const view = () => {
    const args = ["run", "view", id, "--json", "status,conclusion,url"]
    return JSON.parse(execFileSync("gh", args, { cwd: root, encoding: "utf8" }))
  }
  let run = view()
  if (run.status !== "completed") r.reporter.info(`Waiting for CI: ${run.url}`)
  while (run.status !== "completed") {
    await new Promise((resolve) => setTimeout(resolve, 10_000))
    run = view()
  }
  if (run.conclusion !== "success") throw new Error(`CI did not pass (${run.conclusion}): ${run.url}`)
}

/** Returns the commit that a name such as `HEAD` or a tag refers to. */
export function commitOf(name: string): string {
  return execFileSync("git", ["rev-parse", "--verify", `${name}^{commit}`], {
    cwd: root,
    encoding: "utf8",
  }).trim()
}

/** Returns whether a program exits without an error. */
export function succeeds(program: string, args: string[]): boolean {
  try {
    execFileSync(program, args, { cwd: root, stdio: "ignore" })
    return true
  } catch {
    return false
  }
}
