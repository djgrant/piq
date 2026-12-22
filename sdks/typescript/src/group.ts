import { isPlainObject } from "./conditions.js"
import { compileField, splitPath } from "./record.js"
import type { SortKey } from "./types.js"

export function compileLimitBy(
  limitBy: { fields: string[]; limit: number } | undefined,
  sort: readonly SortKey[],
): <T extends object>(records: T[]) => T[] {
  if (limitBy === undefined) return (records) => records
  if (
    !Array.isArray(limitBy?.fields) ||
    !limitBy.fields.length ||
    !Number.isSafeInteger(limitBy.limit) ||
    limitBy.limit < 1
  ) {
    throw new Error("limitBy requires a list of paths and a positive integer")
  }
  if (!sort.length) throw new Error("limitBy needs a sort")
  for (const path of limitBy.fields) {
    if (typeof path !== "string" || !splitPath(path)[1] || path.endsWith(".*")) {
      throw new Error("limitBy needs the path of a field")
    }
  }
  const readers = limitBy.fields.map(compileField)
  return (records) => {
    const counts = new Map<string, number>()
    return records.filter((record) => {
      const key = identify(
        readers.map((read) => read(record)),
        "limitBy",
      )
      const count = counts.get(key) ?? 0
      if (count >= limitBy.limit) return false
      counts.set(key, count + 1)
      return true
    })
  }
}

/**
 * Checks the group fields for a resolver that does not know which fields its
 * documents have. Any name is valid in `params` and `frontmatter`.
 *
 * @throws Error for any other path that a Markdown document does not have, as
 * every row would have the same value
 */
export function checkDocumentFields(fields: readonly string[] = [], operation = "limitBy"): void {
  const others = ["body.raw", "body.html", "body.headings", "file.path"]
  for (const path of fields) {
    const [namespace] = splitPath(path)
    if (namespace !== "params" && namespace !== "frontmatter" && !others.includes(path)) {
      throw new Error(`Unknown ${operation} field '${path}'`)
    }
  }
}

/**
 * Returns the same text for two values only when they are equal. Undefined is the
 * same as null, except in an object, where it is the same as a missing field. The
 * order of an object's fields makes no difference.
 *
 * Dates are compared by their time. Objects of other classes, such as a URL, are
 * compared by their text, as in a sort.
 *
 * @throws Error for an object whose text does not show what it contains
 */
export function identify(value: unknown, operation = "groupBy"): string {
  if (value === null || value === undefined) return "null"
  if (typeof value === "string") return JSON.stringify(value)
  // The text of negative zero is also "0"
  if (typeof value === "number" || typeof value === "boolean") return String(value)
  if (typeof value === "bigint") return `${value}n`
  // Unlike map(), this includes the empty items of a sparse list
  if (Array.isArray(value)) return `[${Array.from(value, (item) => identify(item, operation)).join()}]`
  if (value instanceof Date) return `Date(${value.getTime()})`
  if (isPlainObject(value)) {
    const fields = Object.entries(value)
      .filter(([, item]) => item !== undefined)
      .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
      .map(([name, item]) => `${JSON.stringify(name)}:${identify(item, operation)}`)
    return `{${fields.join()}}`
  }
  const text = String(value)
  // The default text, such as "[object Map]", is the same for different values
  if (text === Object.prototype.toString.call(value)) {
    throw new Error(`${operation} cannot compare values of the type '${text.slice(8, -1)}'`)
  }
  return `Object(${JSON.stringify(text)})`
}
