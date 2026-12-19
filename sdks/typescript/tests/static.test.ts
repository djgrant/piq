import { describe, test, expect } from "bun:test"
import { staticContent } from "../src/resolvers/static.js"

const messages = staticContent([
  {
    params: { year: "2024", from: "alice", subject: "Kickoff notes" },
    frontmatter: { from: "Alice@Example.com", subject: "Kickoff notes", tags: ["Planning"] },
  },
  {
    params: { year: "2024", from: "bob", subject: "Retro summary" },
    frontmatter: { from: "bob@example.com", subject: "Retro summary", tags: ["retro"] },
  },
  {
    params: { year: "2025", from: "Alice", subject: "Planning" },
    frontmatter: { from: "alice@example.com", subject: "Planning", tags: [] },
  },
])

async function subjects(spec: Parameters<typeof messages.resolve>[0]) {
  const rows = await messages.resolve({ ...spec, select: ["params.subject"] })
  return rows.map((row) => (row as { params: { subject: string } }).params.subject)
}

describe("staticContent scan", () => {
  test("exact values match path params", async () => {
    expect(await subjects({ scan: { from: "alice" }, select: [] })).toEqual(["Kickoff notes"])
  })

  test("exact values are compared as strings", async () => {
    expect(await subjects({ scan: { year: 2025 }, select: [] })).toEqual(["Planning"])
  })

  test("equals with ignoreCase ignores case", async () => {
    expect(
      await subjects({ scan: { from: { equals: "ALICE", ignoreCase: true } }, select: [] })
    ).toEqual(["Kickoff notes", "Planning"])
  })

  test("contains is case-sensitive unless ignoreCase is set", async () => {
    expect(await subjects({ scan: { subject: { contains: "kick" } }, select: [] })).toEqual([])
    expect(
      await subjects({ scan: { subject: { contains: "kick", ignoreCase: true } }, select: [] })
    ).toEqual(["Kickoff notes"])
  })
})

describe("staticContent params that are not text", () => {
  const items = staticContent([
    { params: { id: "a", year: 2024, draft: true } },
    { params: { id: "b", year: 2025, draft: false } },
    { params: { id: "c", year: null } },
    { params: { id: "d" } },
  ])

  test.each([
    [{ year: 2024 }, ["a"]],
    [{ year: "2024" }, ["a"]],
    [{ year: { not: 2024 } }, ["b", "c", "d"]],
    [{ year: { in: [2025, "2026"] } }, ["b"]],
    [{ year: { contains: "202" } }, ["a", "b"]],
    [{ year: { gte: 2025 } }, ["b"]],
    [{ year: { lt: "2025" } }, ["a"]],
    [{ draft: true }, ["a"]],
    [{ draft: "false" }, ["b"]],
    [{ draft: { not: true } }, ["b", "c", "d"]],
    // Null is the same as a param that the path does not have
    [{ year: { exists: false } }, ["c", "d"]],
    [{ year: { in: [null] } }, []],
    [{ year: { not: null } }, ["a", "b", "c", "d"]],
    [{ year: "null" }, []],
    // The params are not known, so an unknown one is missing from every item
    [{ nope: "x" }, []],
    [{ nope: { not: "x" } }, ["a", "b", "c", "d"]],
  ])("%j", async (scan, expected) => {
    const rows = await items.resolve({ scan, select: ["params.id"] })
    expect(rows.map((row) => row.params?.id)).toEqual(expected)
  })
})

describe("staticContent filter", () => {
  test("equals with ignoreCase ignores case", async () => {
    expect(
      await subjects({
        filter: { from: { equals: "alice@example.com", ignoreCase: true } },
        select: [],
      })
    ).toEqual(["Kickoff notes", "Planning"])
  })

  test("icontains matches string-array elements", async () => {
    expect(
      await subjects({ filter: { tags: { contains: "planning", ignoreCase: true } }, select: [] })
    ).toEqual(["Kickoff notes"])
  })

  test("combines scan and filter constraints", async () => {
    expect(
      await subjects({
        scan: { year: "2024" },
        filter: { subject: { contains: "SUMMARY", ignoreCase: true } },
        select: [],
      })
    ).toEqual(["Retro summary"])
  })

  test("rejects invalid operators without any items", async () => {
    const spec = { scan: { slug: { word: " " } }, select: [] }
    await expect(staticContent([]).resolve(spec)).rejects.toThrow("Invalid constraint")
  })

  test("rejects invalid operators", async () => {
    await expect(subjects({ filter: { subject: { contain: "x" } as never }, select: [] })).rejects.toThrow(
      "Invalid constraint"
    )
  })
})

describe("staticContent missing values", () => {
  test("rejects an undefined filter value, as fileMarkdown does", async () => {
    await expect(subjects({ filter: { subject: undefined }, select: [] })).rejects.toThrow(
      "The filter for 'subject' is undefined"
    )
    await expect(
      subjects({ filter: { subject: { equals: undefined } as never }, select: [] })
    ).rejects.toThrow("Invalid constraint")
  })

  test("a scan equal to null places no constraint", async () => {
    expect(await subjects({ scan: { subject: { equals: null } }, select: [] })).toHaveLength(3)
  })
})

describe("staticContent search", () => {
  const items = staticContent([
    { params: { id: 2024 }, frontmatter: { to: ["sam", ["alex"]] }, body: { raw: "The **door** code" } },
    { params: { id: "b" }, body: { raw: "" } },
  ])
  const ids = async (search: string) =>
    (await items.resolve({ search, select: ["params.id"] })).map((row) => row.params?.id)

  test("looks in every param and frontmatter field, and in the body", async () => {
    expect(await ids("2024 SAM door")).toEqual([2024])
    expect(await ids("alex")).toEqual([])
    expect(await ids('"door code"')).toEqual([])
  })

  test("an item without a body is an error", async () => {
    await expect(messages.resolve({ search: "planning", select: [] })).rejects.toThrow(
      "without text in 'body.raw'"
    )
  })
})
