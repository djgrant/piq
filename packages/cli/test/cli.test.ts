/** Runs the shared cases in `spec/cli` against the CLI that runs in Bun. */

import { describe, expect, test } from "bun:test"
import path from "node:path"
import { createProject, packages } from "./project"

const CLI = path.join(import.meta.dir, "../src/cli.ts")
const SPEC = path.join(import.meta.dir, "../../../spec")

interface CliCase {
  name: string
  args: string[]
  exit?: number
  stdout?: string
  stdoutContains?: string[]
  stderrContains?: string[]
}

const cases = (await Bun.file(path.join(SPEC, "cli/cases.json")).json()) as CliCase[]

describe("spec/cli", () => {
  test.each(cases.map((c) => [c.name, c] as const))("%s", async (_, testCase) => {
    const proc = Bun.spawn(["bun", CLI, ...testCase.args], {
      cwd: path.join(SPEC, "projects/typescript"),
      stdout: "pipe",
      stderr: "pipe",
    })
    const [stdout, stderr, exit] = await Promise.all([
      new Response(proc.stdout).text(),
      new Response(proc.stderr).text(),
      proc.exited,
    ])
    expect({ exit, stderr: exit === 0 ? stderr : "" }).toEqual({ exit: testCase.exit ?? 0, stderr: "" })
    if (testCase.stdout !== undefined) expect(stdout).toBe(testCase.stdout)
    for (const text of testCase.stdoutContains ?? []) expect(stdout).toContain(text)
    for (const text of testCase.stderrContains ?? []) expect(stderr).toContain(text)
  })
})

test("writes everything to a slow reader", async () => {
  await using project = await createProject({
    "piq.config.ts": `
      import { defineConfig } from "${packages}/cli/src/index.ts"
      import { fileMarkdown } from "${packages}/resolvers/src/index.ts"
      import { z } from "${import.meta.resolve("zod")}"
      export default defineConfig({
        collections: { docs: fileMarkdown({ base: "docs", path: "{id}.md", frontmatter: z.object({}) }) },
      })`,
    ...Object.fromEntries(
      Array.from({ length: 2000 }, (_, i) => [`docs/${i}-${"x".repeat(40)}.md`, ""])
    ),
  })
  // Bun.spawn drains its pipes eagerly, so a shell pipeline supplies the slow
  // reader that lets the CLI's output back up
  const proc = Bun.spawn(
    ["sh", "-c", `bun "$0" docs --select file.path --raw | (sleep 0.5; cat)`, CLI],
    { cwd: project.dir, stdout: "pipe" }
  )
  const stdout = await new Response(proc.stdout).text()
  expect(stdout.length).toBeGreaterThan(64 * 1024)
  expect(stdout.trimEnd().split("\n")).toHaveLength(2000)
})
