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

/** Lists the names in an object of fields or a group, which has to be valid. */
export function conditionNames(conditions: object): string[] {
  if (isGroup(conditions)) {
    return (Object.values(conditions)[0] as object[]).flatMap(conditionNames)
  }
  // Only scans can have undefined constraints, where they have no effect
  return Object.entries(conditions).flatMap(([name, value]) => (value === undefined ? [] : [name]))
}

/**
 * Combines conditions that all have to match. Objects with different names
 * become one object, as resolvers can read that more easily than a group.
 * Invalid conditions stay invalid.
 */
export function combineConditions(all: readonly object[]): object {
  // `filter(undefined)` has to stay invalid, so it becomes a group below
  if (all.length === 1 && all[0] !== undefined) return all[0]
  if (all.every((conditions) => isPlainObject(conditions) && !isGroup(conditions))) {
    const entries = all.flatMap(Object.entries)
    const names = new Set(entries.map(([name]) => name))
    if (names.size === entries.length) return Object.fromEntries(entries)
  }
  return { all }
}
