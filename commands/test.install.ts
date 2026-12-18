import assert from "node:assert/strict"
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import { defineCommand } from "@pokit/core"
import { archivesDir, packageCli } from "./cli.package"
import { checksumLine } from "./cli.release"
import { commandFile, platform, root, version } from "./lib/native"

const isWindows = process.platform === "win32"

const packages: Record<string, string> = {
  piqit: "piqit",
  "@piqit/native": "native",
  [`@piqit/native-${platform}`]: `native/platforms/${platform}`,
  "@piqit/resolvers": "resolvers",
}

const project = {
  "content/2024/a.md": "---\ntitle: Hello\n---\n# Hi\n",
  "posts.ts": `
    import { fileMarkdown } from "@piqit/resolvers"
    import { z } from "zod"
    export const posts = fileMarkdown({
      base: "content",
      path: "{year}/{slug}.md",
      frontmatter: z.object({ title: z.string() }),
    })`,
  "piq.config.ts": `
    import { defineConfig } from "piqit/config"
    import { posts } from "./posts"
    export default defineConfig({ collections: { posts } })`,
  "query.ts": `
    import { piq } from "piqit"
    import { posts } from "./posts.ts"
    const rows = await piq.from(posts).select("params.slug", "frontmatter.title").exec()
    console.log(JSON.stringify(rows))`,
}

export const command = defineCommand({
  label: "Install the packages and the command as a user would",
  description:
    "Installs the packages from npm archives in an empty project, and the command with its " +
    "install script. Then runs the same query with both.",
  run: async (r) => {
    await r.run(packageCli)
    const work = mkdtempSync(path.join(tmpdir(), "piq-install-"))
    const app = path.join(work, "app")
    const bin = path.join(work, "bin")
    const server = Bun.serve({
      port: 0,
      hostname: "127.0.0.1",
      fetch: (request) => serveRelease(new URL(request.url).pathname.slice(1)),
    })

    const run = async (program: string, args: string[], cwd = app) => {
      const child = Bun.spawn(
        // npm and pnpm are scripts on Windows, which only a shell can run
        isWindows && /^p?npm$/.test(program) ? ["cmd", "/c", program, ...args] : [program, ...args],
        {
          cwd,
          stderr: "inherit",
          env: {
            ...process.env,
            PIQ_CACHE_DIR: path.join(work, "cache"),
            PIQ_INSTALL_DIR: bin,
            PIQ_DOWNLOAD_URL: server.url.origin,
          },
        }
      )
      const output = await new Response(child.stdout).text()
      assert.equal(await child.exited, 0, `${program} ${args.join(" ")} failed:\n${output}`)
      return output.trim()
    }

    try {
      for (const [file, text] of Object.entries(project)) {
        mkdirSync(path.dirname(path.join(app, file)), { recursive: true })
        writeFileSync(path.join(app, file), text)
      }

      const archives: Record<string, string> = {}
      for (const [name, dir] of Object.entries(packages)) {
        const destination = path.join(work, name.replace("/", "-"))
        const source = path.join(root, "sdks/typescript", dir)
        await run("pnpm", ["pack", "--pack-destination", destination], source)
        const [archive] = readdirSync(destination)
        archives[name] = `file:${path.join(destination, archive!).replaceAll("\\", "/")}`
      }
      const dependencies = {
        piqit: archives.piqit,
        "@piqit/resolvers": archives["@piqit/resolvers"],
        zod: "^4.3.6",
      }
      writeFileSync(
        path.join(app, "package.json"),
        JSON.stringify({ type: "module", dependencies, overrides: archives })
      )
      await run("npm", ["install", "--no-audit", "--no-fund", "--no-package-lock"])
      assert.equal(await run("node", ["query.ts"]), `[{"slug":"a","title":"Hello"}]`)

      if (isWindows) {
        const script = path.join(root, "install.ps1")
        // The version that comes with Windows, which is the oldest in use
        await run("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", script])
      } else {
        await run("sh", [path.join(root, "install.sh")])
      }
      const piq = path.join(bin, commandFile)
      assert.equal(await run(piq, ["--version"]), version())
      const query = ["posts", "--select", "params.slug,frontmatter.title"]
      assert.equal(await run(piq, query), `{"slug":"a","title":"Hello"}`)
    } finally {
      server.stop(true)
      rmSync(work, { recursive: true, force: true })
    }
    r.reporter.success(`Installed and ran piq ${version()} on ${platform}`)
  },
})

/** Stands in for a GitHub release that has this platform's command. */
function serveRelease(file: string): Response {
  const archive = `piq-${platform}.tar.gz`
  if (file === archive) return new Response(readFileSync(path.join(archivesDir, archive)))
  if (file === "checksums.txt") return new Response(checksumLine(path.join(archivesDir, archive)))
  return new Response(null, { status: 404 })
}
