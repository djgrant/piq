/** Queries on the mail archive that `corpus` generates. */

export interface Query {
  scan?: Record<string, unknown>
  filter?: Record<string, unknown>
  search?: string
  select: string[]
  sort?: Array<{ path: string; direction?: "asc" | "desc" }>
  limitBy?: { fields: string[]; limit: number }
  limit?: number
}

const newest = [
  { path: "params.date", direction: "desc" as const },
  { path: "params.time", direction: "desc" as const },
]
const latest = (kind: string): Query => ({
  filter: { kind },
  sort: newest,
  limit: 1,
  select: ["file.path", "frontmatter.subject"],
})
const newestByFrontmatter = [{ path: "frontmatter.sent_at", direction: "desc" as const }]

export const queries: Record<string, Query> = {
  "latest invoice (1 in 20)": latest("invoice"),
  // Years are directories, so older ones are never listed
  "latest invoice, sorted by year": {
    ...latest("invoice"),
    sort: [{ path: "params.year", direction: "desc" }, ...newest],
  },
  "latest, only match is oldest": latest("only-oldest"),
  "latest, no match": latest("absent"),
  "paths only, one year": { scan: { year: "2024" }, select: ["params.id"] },
  // The directories of years before the range are not listed
  "paths only, a range of years": { scan: { year: { gte: 2024 } }, select: ["params.id"] },
  "all rows, 2 fields": { select: ["frontmatter.subject", "frontmatter.from"] },
  "top 10 by frontmatter": {
    sort: [{ path: "frontmatter.size", direction: "desc" }],
    limit: 10,
    select: ["frontmatter.subject"],
  },
  "latest 10 invoices with bodies": {
    ...latest("invoice"),
    limit: 10,
    select: ["params.id", "body.raw"],
  },
  "search, no match": { search: "absent", select: ["file.path"] },
  "search, words in every body": { search: "shipping delays", select: ["file.path"] },
  // A phrase costs more than words, as piq also has to join the whitespace in each text
  "search, phrase in most bodies": { search: '"shipping delays"', select: ["file.path"] },
  "search, latest 10": {
    search: "shipping delays",
    sort: newest,
    limit: 10,
    select: ["file.path"],
  },
  // The archive has 6 senders, and 5 or 6 messages for each day
  "latest per sender, all from the path": {
    sort: newest,
    limitBy: { fields: ["params.from"], limit: 1 },
    select: ["file.path"],
  },
  // Returns the same rows as the query above
  "latest per sender, frontmatter sort": {
    sort: newestByFrontmatter,
    limitBy: { fields: ["params.from"], limit: 1 },
    select: ["file.path"],
  },
  "latest per sender, with subject": {
    sort: newest,
    limitBy: { fields: ["params.from"], limit: 1 },
    select: ["file.path", "frontmatter.subject"],
  },
  "latest invoice per sender": {
    filter: { kind: "invoice" },
    sort: newest,
    limitBy: { fields: ["params.from"], limit: 1 },
    select: ["file.path"],
  },
  "latest per day, with subject": {
    sort: newest,
    limitBy: { fields: ["params.date"], limit: 1 },
    select: ["file.path", "frontmatter.subject"],
  },
  "latest per day, first 10": {
    sort: newest,
    limitBy: { fields: ["params.date"], limit: 1 },
    limit: 10,
    select: ["file.path", "frontmatter.subject"],
  },
  "latest per day, frontmatter sort": {
    sort: newestByFrontmatter,
    limitBy: { fields: ["params.date"], limit: 1 },
    select: ["file.path", "frontmatter.subject"],
  },
  // The query above without its unique fields, to see what they cost
  "every message, frontmatter sort": {
    sort: newestByFrontmatter,
    select: ["file.path", "frontmatter.subject"],
  },
}
