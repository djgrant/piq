import { execFileSync } from "node:child_process"
import { createHash } from "node:crypto"
import { readFileSync, rmSync, writeFileSync } from "node:fs"
import path from "node:path"
import { defineCommand } from "@pokit/core"
import { z } from "zod"
import { commitOf, withArtifacts } from "./lib/ci"
import { root } from "./lib/native"
import { createArtifactBundle, createFramework } from "./lib/swift"

const manifest = path.join(root, "Package.swift")
const outputDir = path.join(root, "dist/swift-release")
const bundles = ["PiqEngine.xcframework", "PiqEngine.artifactbundle"]

export const command = defineCommand({
  label: "Publish the engine that Swift apps download",
  description:
    "Creates a GitHub release with the libraries that CI built for the current commit on main, " +
    "and commits their checksums to Package.swift. Run it before `pok version`, as Swift reads " +
    "Package.swift from the version's tag.",
  context: {
    dryRun: {
      from: "flag",
      schema: z.boolean().default(false),
      description: "Create the files in dist/swift-release without publishing them",
    },
  },
  run: async (r, { context }) => {
    if (process.platform !== "darwin") throw new Error("Only macOS can pack the engine for macOS")
    const commit = commitOf("HEAD")
    const tag = `engine-${commit.slice(0, 12)}`

    if (!context.dryRun) {
      await r.exec(["git", "fetch", "--quiet", "origin", "main"])
      // CI tests a pull request merged with main, so its libraries can differ
      // from the commit
      if (!succeeds("git", ["merge-base", "--is-ancestor", commit, "origin/main"])) {
        throw new Error("The current commit is not on origin/main. Merge or push it first")
      }
      if (!succeeds("git", ["diff", "--quiet", "HEAD", "--", "Package.swift"])) {
        throw new Error("Package.swift has changes that are not committed")
      }
    }

    // After a failure, the release can exist without its checksums
    if (context.dryRun || !succeeds("gh", ["release", "view", tag])) {
      await withArtifacts(r, commit, "swift-*", async (dir) => {
        const artifact = (platform: string) => path.join(dir, `swift-${platform}`)
        rmSync(outputDir, { recursive: true, force: true })
        const universal = path.join(dir, "libpiq.a")
        const macos = ["darwin-arm64", "darwin-x64"].map((name) =>
          path.join(artifact(name), "libpiq.a")
        )
        await r.exec(["lipo", "-create", ...macos, "-output", universal])
        await createFramework(r, universal, outputDir)
        createArtifactBundle(
          { x86_64: artifact("linux-x64"), aarch64: artifact("linux-arm64") },
          outputDir
        )
      })
      for (const name of bundles) {
        await r.exec(["zip", "-qrXy", `${name}.zip`, name], { cwd: outputDir })
      }
      if (context.dryRun) {
        r.reporter.info(`Would release ${tag} with the archives in ${outputDir}`)
        return
      }
      const archives = bundles.map((name) => path.join(outputDir, `${name}.zip`))
      const notes = "The compiled engine for the Swift package. SwiftPM downloads it."
      // install.sh downloads the command from the latest release, which must
      // stay a version of piq
      await r.exec([
        "gh", "release", "create", tag, ...archives,
        "--target", commit, "--title", tag, "--notes", notes, "--prerelease", "--latest=false",
      ])
    }

    let text = readFileSync(manifest, "utf8")
    text = replace(text, /(let release = ").*(")/, tag)
    for (const name of bundles) {
      text = replace(text, new RegExp(`("${name}": ").*(")`), await publishedChecksum(tag, name))
    }
    writeFileSync(manifest, text)
    await r.exec(["git", "commit", "-m", `build: use ${tag} in the Swift package`, "--", "Package.swift"])
    r.reporter.success(`Published ${tag}. The next \`pok version\` will include it`)
  },
})

/** Downloads an archive as SwiftPM will, and returns its checksum. */
async function publishedChecksum(tag: string, name: string): Promise<string> {
  const url = `https://github.com/djgrant/piq/releases/download/${tag}/${name}.zip`
  const response = await fetch(url)
  if (!response.ok) throw new Error(`Cannot download ${url}: ${response.status}`)
  return createHash("sha256").update(new Uint8Array(await response.arrayBuffer())).digest("hex")
}

/** Replaces the text between the pattern's two groups. */
function replace(text: string, pattern: RegExp, value: string): string {
  if (!pattern.test(text)) throw new Error(`Package.swift does not contain ${pattern}`)
  return text.replace(pattern, (_, before, after) => `${before}${value}${after}`)
}

function succeeds(program: string, args: string[]): boolean {
  try {
    execFileSync(program, args, { cwd: root, stdio: "ignore" })
    return true
  } catch {
    return false
  }
}
