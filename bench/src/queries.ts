/** Queries on the mail archive that `corpus` generates. */

export interface Query {
  scan?: Record<string, unknown>
  filter?: Record<string, unknown>
  search?: string
  select: string[]
  sort?: Array<{ path: string; direction?: "asc" | "desc" }>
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
}
