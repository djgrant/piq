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
  await r.exec(["gh", "run", "watch", id, "--exit-status"])

  const dir = mkdtempSync(path.join(tmpdir(), "piq-artifacts-"))
  try {
    await r.exec(["gh", "run", "download", id, "--pattern", pattern, "--dir", dir])
    await use(dir)
  } finally {
    rmSync(dir, { recursive: true })
  }
}

/** Returns the commit that a name such as `HEAD` or a tag refers to. */
export function commitOf(name: string): string {
  return execFileSync("git", ["rev-parse", "--verify", `${name}^{commit}`], {
    cwd: root,
    encoding: "utf8",
  }).trim()
}
