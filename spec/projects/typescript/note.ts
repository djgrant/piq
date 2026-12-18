import { z } from "zod"

export const note = z.object({
  title: z.string(),
  status: z.enum(["draft", "published"]),
  priority: z.number().describe("1 is the most urgent"),
  summary: z.string().nullable().optional(),
  tags: z.array(z.string()).optional(),
})
