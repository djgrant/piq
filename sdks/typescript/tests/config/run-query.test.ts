import { expect, test } from "bun:test"
import { runQuery } from "../../src/config/run-query.js"
import { createProject, source } from "./project.js"

const files = {
  "piq.config.ts": `
    import { staticContent } from "${source}/index.ts"
    const links = ["a", "b", "c", "d"].map((id, n) => ({
      params: { id },
      frontmatter: { n },
      body: { raw: n % 2 ? "The door code" : "The door" },
    }))
    export default { collections: { links: staticContent(links) } }`,
}
// What the piq command sends when a query has only a select
const query = { scan: {}, filter: {}, select: ["params.id"], sort: [], limit: null }
const rows = (...ids: string[]) => ids.map((id) => ({ params: { id } }))

test("applies groups, the search, the sort and the limit", async () => {
  await using project = await createProject(files)
  const run = async (changes: object) => {
    const request = { collection: "links", query: { ...query, ...changes } }
    return (await runQuery(project.config, request)).rows
  }

  expect(await run({})).toEqual(rows("a", "b", "c", "d"))
  expect(await run({ limit: 2 })).toEqual(rows("a", "b"))
  expect(await run({ limit: 0 })).toEqual([])
  expect(await run({ search: "code door" })).toEqual(rows("b", "d"))
  expect(await run({ search: "code", limit: 1 })).toEqual(rows("b"))
  expect(
    await run({
      scan: { any: [{ id: "a" }, { id: { gte: "c" } }] },
      filter: { all: [{ n: { gte: 0 } }, { n: { lt: 3 } }] },
      sort: [{ path: "params.id", direction: "desc" }],
    })
  ).toEqual(rows("c", "a"))
})

test("applies the unique fields before the limit, and confirms them", async () => {
  await using project = await createProject(files)
  const run = (changes: object) =>
    runQuery(project.config, { collection: "links", query: { ...query, ...changes } })
  const sort = [{ path: "params.id", direction: "desc" }]
  const uniqueBy = ["body.raw"]

  expect(await run({ sort, uniqueBy })).toEqual({ rows: rows("d", "c"), warnings: [], uniqueBy })
  expect((await run({ sort, uniqueBy, limit: 1 })).rows).toEqual(rows("d"))
  await expect(run({ uniqueBy })).rejects.toThrow("needs a sort")
  await expect(run({ sort, uniqueBy: null })).rejects.toThrow("list of paths")
})

test("rejects what it would otherwise ignore", async () => {
  await using project = await createProject(files)
  const run = (changes: object) =>
    runQuery(project.config, { collection: "links", query: { ...query, ...changes } })

  await expect(run({ offset: 1 })).rejects.toThrow("does not support 'offset'")
  await expect(run({ search: "" })).rejects.toThrow("at least one word")
  await expect(run({ search: null })).rejects.toThrow("must be text")
  await expect(run({ filter: { any: [] } })).rejects.toThrow("needs at least one item")
})

test("prints the warnings of a custom resolver apart from the rows", async () => {
  await using project = await createProject({
    "piq.config.ts": `
      const mail = {
        fields: ["params.id", "frontmatter.n"],
        schema: {},
        resolve: async () => ({
          records: [{ params: { id: "a" }, frontmatter: { n: 1 } }, { params: { id: "b" } }],
          warnings: ["3 emails could not be loaded"],
        }),
      }
      export default { collections: { mail } }`,
  })
  const run = async (changes: object) => {
    const output = `${project.dir}/output.json`
    const result = Bun.spawnSync([process.execPath, `${source}/config/generate.ts`], {
      env: {
        ...process.env,
        PIQ_CONFIG: project.config,
        PIQ_OUTPUT: output,
        PIQ_QUERY: JSON.stringify({ collection: "mail", query: { ...query, ...changes } }),
      },
      stdout: "pipe",
      stderr: "pipe",
    })
    expect(result.stderr.toString()).toBe("warning: 3 emails could not be loaded\n")
    return Bun.file(output).json()
  }
  expect(await run({ filter: { n: 1 } })).toEqual({ rows: rows("a") })
  const unique = { sort: [{ path: "params.id", direction: "asc" }], uniqueBy: ["params.id"] }
  expect(await run(unique)).toEqual({ rows: rows("a", "b"), uniqueBy: ["params.id"] })
})
