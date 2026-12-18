import { describe, expect, test } from "bun:test"
import { z } from "zod"
import { fileMarkdown } from "../src/resolvers/index.js"
import type { StandardSchema } from "../src/types.js"

const fields = (frontmatter: StandardSchema) =>
  fileMarkdown({ base: "posts", path: "{slug}.md", frontmatter }).describe?.()?.fields

describe("field descriptions", () => {
  test("come from a Zod schema", () => {
    const person = z.object({ name: z.string() }).meta({ id: "Person" })
    const schema = z.object({
      title: z.string().describe("The heading"),
      status: z.enum(["draft", "published"]).default("draft"),
      count: z.number().int(),
      pinned: z.boolean().optional(),
      tags: z.array(z.string()).nullish(),
      author: person,
      editor: person.nullable(),
      size: z.string().transform(Number),
      subtitle: z.string().describe("Shown below the title").nullable(),
      date: z.date(),
      id: z.union([z.string(), z.number()]),
      anything: z.unknown(),
    })
    expect(fields(schema)).toEqual([
      { name: "title", type: "string", description: "The heading" },
      { name: "status", type: "string", optional: true },
      { name: "count", type: "number" },
      { name: "pinned", type: "boolean", optional: true },
      { name: "tags", type: "array", optional: true },
      { name: "author", type: "object" },
      { name: "editor", type: "object" },
      { name: "size", type: "string" },
      { name: "subtitle", type: "string", description: "Shown below the title" },
      "date",
      "id",
      "anything",
    ])
  })

  test("are only names when the schema has no JSON Schema, or it fails", () => {
    const standard = { version: 1, vendor: "test", validate: (value: unknown) => ({ value }) } as const
    const shape = { title: {} }
    expect(fields({ "~standard": standard, shape } as StandardSchema)).toEqual(["title"])
    const jsonSchema = { input: () => { throw new Error("unsupported") } }
    const failing = { "~standard": { ...standard, jsonSchema }, shape } as StandardSchema
    expect(fields(failing)).toEqual(["title"])
    expect(fields({ "~standard": standard })).toBeUndefined()
  })
})
