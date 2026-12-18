import type { SortDirection, SortKey } from "./types.js"

/**
 * Creates a comparator that orders namespaced rows by the given keys, with
 * earlier keys taking precedence.
 *
 * Numbers come first, then dates, then everything else, compared as strings.
 * Undefined and null sort last in both directions.
 */
export function createRowComparator(keys: readonly SortKey[]): (a: object, b: object) => number {
  const compiled = keys.map(({ path, direction }) => ({ segments: path.split("."), direction }))
  return (a, b) => {
    for (const { segments, direction } of compiled) {
      const cmp = compareValues(getValue(a, segments), getValue(b, segments), direction)
      if (cmp !== 0) return cmp
    }
    return 0
  }
}

function getValue(row: object, segments: string[]): unknown {
  let value: unknown = row
  for (const segment of segments) {
    if (value == null || typeof value !== "object") return undefined
    value = (value as Record<string, unknown>)[segment]
  }
  return value
}

function compareValues(a: unknown, b: unknown, direction: SortDirection): number {
  if (a == null && b == null) return 0
  if (a == null) return 1
  if (b == null) return -1
  const cmp = comparePresent(a, b)
  return direction === "desc" ? -cmp : cmp
}

function comparePresent(a: unknown, b: unknown): number {
  if (typeof a === "number" && typeof b === "number") return a - b
  if (a instanceof Date && b instanceof Date) return a.getTime() - b.getTime()
  // Comparing a number with a string as strings would allow cycles, such as
  // 9 < 10 < "5a" < 9, and the order would then depend on the input order
  const byKind = kindOrder(a) - kindOrder(b)
  if (byKind !== 0) return byKind
  const [left, right] = [String(a), String(b)]
  return left < right ? -1 : left > right ? 1 : 0
}

function kindOrder(value: unknown): number {
  if (typeof value === "number") return 0
  return value instanceof Date ? 1 : 2
}
