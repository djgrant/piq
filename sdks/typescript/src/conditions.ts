import type { Group } from "./types.js"

/**
 * Tells whether a query's `scan` or `filter` is a group, such as
 * `{ any: [{ status: 'draft' }, { title: 'Hello' }] }`, and not an object of
 * fields. A field can also be called `any` or `all`, so checking for these
 * names is not enough.
 */
export function isGroup<C>(conditions: C): conditions is Extract<C, Group<unknown>> {
  // A constraint is never a list, so a list can only be the items of a group
  const { any, all } = (conditions ?? {}) as { any?: unknown; all?: unknown }
  return Array.isArray(any) || Array.isArray(all)
}

/** Tells whether a value is an object like `{}`, and not a list, a `Map` or a class instance. */
export function isPlainObject(value: unknown): value is object {
  if (value === null || typeof value !== "object") return false
  const prototype = Object.getPrototypeOf(value)
  // Objects from another realm, such as a test runner's, have their own
  // Object.prototype
  return prototype === null || Object.getPrototypeOf(prototype) === null
}

/**
 * Combines conditions that all have to match. Returns a plain object of
 * fields when possible, as those are easier for resolvers to read.
 *
 * Check each of the conditions first, as the result can hide their errors.
 */
export function combineConditions(all: readonly object[]): object {
  const fields = new Map<string, unknown>()
  const others: object[] = []
  for (const conditions of all) {
    // Only scans can have undefined constraints, where they have no effect
    const entries = Object.entries(conditions).filter(([, value]) => value !== undefined)
    if (isGroup(conditions) || entries.some(([name]) => fields.has(name))) {
      others.push(conditions)
    } else {
      for (const [name, constraint] of entries) fields.set(name, constraint)
    }
  }
  const items = fields.size > 0 ? [Object.fromEntries(fields), ...others] : others
  if (items.length > 1) return { all: items }
  return items[0] ?? {}
}
