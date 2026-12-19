import { expect, test } from "bun:test"
import { runQuery } from "../../src/config/run-query.js"
import { createProject, source } from "./project.js"

const files = {
  "piq.config.ts": `
    import { staticContent } from "${source}/index.ts"
    const links = ["a", "b", "c", "d"].map((id, n) => ({ params: { id }, frontmatter: { n } }))
    export default { collections: { links: staticContent(links) } }`,
}
// What the piq command sends when a query has only a select
const query = { scan: {}, filter: {}, select: ["params.id"], sort: [], limit: null }
const rows = (...ids: string[]) => ids.map((id) => ({ params: { id } }))

test("applies groups, the sort and the limit", async () => {
  await using project = await createProject(files)
  const run = (changes: object) =>
    runQuery(project.config, { collection: "links", query: { ...query, ...changes } })

  expect(await run({})).toEqual(rows("a", "b", "c", "d"))
  expect(await run({ limit: 2 })).toEqual(rows("a", "b"))
  expect(await run({ limit: 0 })).toEqual([])
  expect(
    await run({
      scan: { any: [{ id: "a" }, { id: { gte: "c" } }] },
      filter: { all: [{ n: { gte: 0 } }, { n: { lt: 3 } }] },
      sort: [{ path: "params.id", direction: "desc" }],
    })
  ).toEqual(rows("c", "a"))
})

test("rejects what it would otherwise ignore", async () => {
  await using project = await createProject(files)
  const run = (changes: object) =>
    runQuery(project.config, { collection: "links", query: { ...query, ...changes } })

  await expect(run({ search: "a" })).rejects.toThrow("does not support 'search'")
  await expect(run({ filter: { any: [] } })).rejects.toThrow("needs at least one item")
})
