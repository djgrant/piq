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
const query = { scan: {}, filter: {}, select: ["params.id"], sort: [], offset: null, limit: null }
const rows = (...ids: string[]) => ids.map((id) => ({ params: { id } }))

test("applies groups, the sort, the offset and the limit", async () => {
  await using project = await createProject(files)
  const run = (changes: object) =>
    runQuery(project.config, { collection: "links", query: { ...query, ...changes } })

  expect(await run({})).toEqual(rows("a", "b", "c", "d"))
  expect(await run({ offset: 1 })).toEqual(rows("b", "c", "d"))
  expect(await run({ offset: 1, limit: 2 })).toEqual(rows("b", "c"))
  expect(
    await run({
      scan: { any: [{ id: "a" }, { id: { gte: "c" } }] },
      filter: { all: [{ n: { gte: 0 } }, { n: { lt: 3 } }] },
      sort: [{ path: "params.id", direction: "desc" }],
      offset: 1,
    })
  ).toEqual(rows("a"))
})

test("rejects what it would otherwise ignore", async () => {
  await using project = await createProject(files)
  const run = (changes: object) =>
    runQuery(project.config, { collection: "links", query: { ...query, ...changes } })

  await expect(run({ search: "a" })).rejects.toThrow("does not support 'search'")
  await expect(run({ filter: { any: [] } })).rejects.toThrow("needs at least one item")
})
