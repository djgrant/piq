import { describe, expect, test } from "bun:test"
import path from "node:path"
import { findConfig } from "../../src/config/config.js"
import { createManifest, type Manifest } from "../../src/config/manifest.js"
import { createProject, source } from "./project.js"

const IMPORTS = `
import { defineConfig, env, file } from "${source}/config/index.ts"
import { staticContent } from "${source}/index.ts"
import { fileMarkdown } from "${source}/resolvers/index.ts"
import { z } from "${import.meta.resolve("zod")}"
const frontmatter = z.object({ title: z.string() })
`

/** Lists the project's own files among the inputs, by relative path */
const ownFiles = (manifest: Manifest, dir: string) =>
  manifest.inputs.flatMap((input) =>
    input.type === "file" && input.path.startsWith(dir) ? [path.relative(dir, input.path)] : []
  )

describe("createManifest", () => {
  test("describes collections as data", async () => {
    await using project = await createProject({
      "piq.config.ts": `${IMPORTS}
        export default defineConfig({ collections: {
          posts: fileMarkdown({ base: "posts", path: "{slug}.md", frontmatter, body: { raw: true } }),
          links: staticContent([]),
          mail: {
            fields: ["params.id", "frontmatter.from", "file.path"],
            schema: {},
            resolve: async () => ({ records: [] }),
          },
        } })`,
    })
    const { version, collections, uncacheable } = await createManifest(project.config)
    expect({ version, collections, uncacheable }).toEqual({
      version: 1,
      uncacheable: undefined,
      collections: {
        posts: { base: "posts", path: "{slug}.md", fields: [{ name: "title", type: "string" }], body: ["raw"] },
        links: { host: "Its resolver runs in JavaScript" },
        mail: {
          host: "Its resolver runs in JavaScript",
          scan: ["id"],
          filter: ["from"],
          select: ["params.id", "frontmatter.from", "file.path"],
        },
      },
    })
  })

  test("does not read the files of a copy that has its own resolve()", async () => {
    await using project = await createProject({
      "piq.config.ts": `${IMPORTS}
        const posts = fileMarkdown({ base: "posts", path: "{slug}.md", frontmatter })
        const resolve = async () => ({ records: [] })
        export default defineConfig({ collections: {
          mine: { ...posts, fields: ["params.slug"], resolve },
          invalid: { ...posts, resolve },
        } })`,
    })
    const host = "Its resolver runs in JavaScript"
    expect((await createManifest(project.config)).collections).toEqual({
      mine: { host, scan: ["slug"], filter: [], select: ["params.slug"] },
      invalid: { host },
    })
  })

  test("tracks the files the config imports, and the lockfile", async () => {
    await using project = await createProject({
      "piq.config.ts": `${IMPORTS}
        import { base } from "./settings"
        export default defineConfig({ collections: {
          posts: fileMarkdown({ base, path: "{slug}.md", frontmatter }),
        } })`,
      "settings.ts": `import data from "./data.json"\nexport const base = data.base`,
      "data.json": `{ "base": "from-json" }`,
      "unrelated.ts": "",
      "pnpm-lock.yaml": "",
    })
    const manifest = await createManifest(project.config)
    expect(manifest.collections.posts).toMatchObject({ base: "from-json" })
    expect(ownFiles(manifest, project.dir).sort()).toEqual([
      "data.json", "piq.config.ts", "pnpm-lock.yaml", "settings.ts",
    ])
    const paths = manifest.inputs.map((input) => (input.type === "file" ? input.path : ""))
    expect(paths.filter((p) => p.includes("node_modules"))).toEqual([])
  })

  test("passes declared inputs to load() and records them", async () => {
    await using project = await createProject({
      "piq.config.ts": `${IMPORTS}
        export default defineConfig({
          inputs: { dir: env("PIQ_TEST_DIR"), unset: env("PIQ_TEST_UNSET"), list: file("list.txt") },
          load: ({ dir, unset, list }) => ({ collections: {
            posts: fileMarkdown({ base: [dir, unset, list].join("|"), path: "{slug}.md", frontmatter }),
          } }),
        })`,
      "list.txt": "text",
    })
    process.env.PIQ_TEST_DIR = "posts"
    try {
      const manifest = await createManifest(project.config)
      expect(manifest.collections.posts).toMatchObject({ base: "posts||text" })
      expect(manifest.uncacheable).toBeUndefined()
      expect(manifest.inputs).toContainEqual({ type: "env", name: "PIQ_TEST_DIR" })
      expect(manifest.inputs).toContainEqual({ type: "env", name: "PIQ_TEST_UNSET" })
      expect(manifest.inputs).toContainEqual({ type: "file", path: "list.txt" })
    } finally {
      delete process.env.PIQ_TEST_DIR
    }
  })

  test("cannot be cached when a source reads the environment directly", async () => {
    await using project = await createProject({
      "piq.config.ts": `${IMPORTS}
        import { base } from "./settings"
        export default defineConfig({ collections: {
          posts: fileMarkdown({ base, path: "{slug}.md", frontmatter }),
        } })`,
      "settings.ts": `export const base = process.env.PIQ_TEST_DIR ?? "posts"`,
    })
    const { uncacheable } = await createManifest(project.config)
    expect(uncacheable).toContain("settings.ts reads the environment directly")
  })

  test("rejects a config without collections", async () => {
    await using project = await createProject({ "piq.config.ts": "export default {}" })
    await expect(createManifest(project.config)).rejects.toThrow("must default-export a config")
  })
})

test("findConfig searches upwards for the nearest config", async () => {
  await using project = await createProject({ "piq.config.ts": "", "a/b/file.txt": "" })
  expect(findConfig(path.join(project.dir, "a/b"))).toBe(project.config)
})
