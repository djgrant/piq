import { execFileSync } from "node:child_process"
import { mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import assert from "node:assert/strict"
import { defineCommand } from "@pokit/core"
import { platform, root, version } from "./lib/native"

const isWindows = process.platform === "win32"

export const command = defineCommand({
  label: "Install the packages in an empty project",
  description:
    "Installs the packages as a user would, then runs a query from JavaScript and from the " +
    "command line.",
  run: async (r) => {
    const work = mkdtempSync(path.join(tmpdir(), "piq-smoke-"))
    const app = path.join(work, "app")

    /** npm, pnpm and installed commands are scripts on Windows, which need a shell. */
    const run = (program: string, args: string[], cwd = app) =>
      execFileSync(program, args, {
        cwd,
        encoding: "utf8",
        shell: isWindows && program !== "node",
        stdio: ["ignore", "pipe", "inherit"],
        env: { ...process.env, PIQ_CACHE_DIR: path.join(work, "cache") },
      })

    const packages: Record<string, string> = {
      piqit: "packages/piqit",
      "@piqit/native": "packages/native",
      [`@piqit/native-${platform}`]: `packages/native/platforms/${platform}`,
      "@piqit/resolvers": "packages/resolvers",
      "@piqit/cli": "packages/cli",
    }

    try {
      mkdirSync(path.join(app, "content/2024"), { recursive: true })
      const tarballs: Record<string, string> = {}
      for (const [name, dir] of Object.entries(packages)) {
        const destination = path.join(work, name.replace("/", "-"))
        run("pnpm", ["pack", "--pack-destination", destination], path.join(root, dir))
        tarballs[name] = `file:${path.join(destination, readdirSync(destination)[0]).replaceAll("\\", "/")}`
      }
      const write = (file: string, text: string) => writeFileSync(path.join(app, file), text)
      write(
        "package.json",
        JSON.stringify({
          type: "module",
          dependencies: {
            piqit: tarballs.piqit,
            "@piqit/resolvers": tarballs["@piqit/resolvers"],
            "@piqit/cli": tarballs["@piqit/cli"],
            zod: "^4.3.6",
          },
          overrides: tarballs,
        })
      )
      write("content/2024/a.md", "---\ntitle: Hello\n---\n# Hi\n")
      write(
        "posts.ts",
        `import { fileMarkdown } from "@piqit/resolvers"
import { z } from "zod"
export const posts = fileMarkdown({
  base: "content",
  path: "{year}/{slug}.md",
  frontmatter: z.object({ title: z.string() }),
})`
      )
      write(
        "piq.config.ts",
        `import { defineConfig } from "@piqit/cli"
import { posts } from "./posts"
export default defineConfig({ collections: { posts } })`
      )
      write(
        "query.ts",
        `import { piq } from "piqit"
import { posts } from "./posts.ts"
console.log(JSON.stringify(await piq.from(posts).select("params.slug", "frontmatter.title").exec()))`
      )

      const bin = path.join(app, "node_modules/.bin", isWindows ? "piq.cmd" : "piq")
      const query = ["posts", "--select", "params.slug,frontmatter.title"]
      // Without install scripts, the command starts through Node.js
      for (const flags of [[], ["--ignore-scripts"]]) {
        rmSync(path.join(app, "node_modules"), { recursive: true, force: true })
        run("npm", ["install", "--no-audit", "--no-fund", "--no-package-lock", ...flags])
        assert.equal(run("node", ["query.ts"]).trim(), `[{"slug":"a","title":"Hello"}]`)
        assert.equal(run(bin, query).trim(), `{"slug":"a","title":"Hello"}`)
        assert.equal(run(bin, ["--version"]).trim(), version())
      }
      r.reporter.success(`Installed and ran piq ${version()} on ${platform}`)
    } finally {
      rmSync(work, { recursive: true, force: true })
    }
  },
})
