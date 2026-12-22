import { conditionNames, isPlainObject } from "./conditions.js"
import { compileField } from "./record.js"
import { compileFilter } from "./resolvers/filter.js"
import { compareValues } from "./sort.js"
import type { QuerySpec } from "./types.js"
import { identify } from "./group.js"

type Spec = QuerySpec<any, any, string>
type State = { count: number; total: bigint; extreme: unknown }
type Group = { keys: unknown[]; states: State[] }

// A finite binary64 number is an integer multiple of 2^-1074. Summing those
// units gives the same answer for every ordering of the records.
const view = new DataView(new ArrayBuffer(8))
function units(value: number): bigint {
  view.setFloat64(0, Math.abs(value))
  const bits = view.getBigUint64(0)
  const exponent = bits >> 52n
  const fraction = bits & ((1n << 52n) - 1n)
  const n = exponent ? ((1n << 52n) | fraction) << (exponent - 1n) : fraction
  return value < 0 ? -n : n
}

/** Rounds once, after division, with ties going to the even significand. */
function rounded(total: bigint, divisor: bigint): number {
  if (total < 0n) return -rounded(-total, divisor) || 0
  const shift = Math.max(0, (total / divisor).toString(2).length - 53)
  const scale = divisor << BigInt(shift)
  let n = total / scale
  const twice = 2n * (total % scale)
  if (twice > scale || (twice === scale && n % 2n)) n++
  const value = Number(n) * 2 ** (shift - 1074)
  if (!Number.isFinite(value)) throw new Error("Aggregate overflow")
  return value
}

function canonical(value: unknown): unknown {
  if (value == null) return null
  if (value === 0) return 0
  if (Array.isArray(value)) return Array.from(value, canonical)
  if (isPlainObject(value)) {
    return Object.fromEntries(
      Object.entries(value)
        .filter(([, item]) => item !== undefined)
        .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
        .map(([k, v]) => [k, canonical(v)]),
    )
  }
  return value
}

function field(input: string, prefix = "") {
  if (typeof input !== "string") throw new Error("Expected a summary field path")
  const separator = /^[^.]*=/.test(input) ? input.indexOf("=") : -1
  const path = input.slice(separator + 1)
  if (!/^(params|frontmatter|body|file)\..+/.test(path) || path.endsWith(".*")) {
    throw new Error(`Invalid summary path '${path}'`)
  }
  const name = separator < 0 ? prefix + path.slice(path.lastIndexOf(".") + 1) : input.slice(0, separator)
  return { path, name }
}

export function compileSummary(spec: Spec) {
  const { groupBy = [], aggregates = [], having, sort = [], offset = 0, limit } = spec
  if (!Array.isArray(groupBy) || !Array.isArray(aggregates))
    throw new Error("Expected lists of group fields and aggregates")
  if (!groupBy.length && !aggregates.length) {
    if (having !== undefined) throw new Error("having requires an aggregate")
    return
  }
  if (spec.limitBy !== undefined || spec.select?.length)
    throw new Error("Cannot combine a summary with select or limitBy")
  const keys = groupBy.map((input) => field(input))
  const ops = aggregates.map((a) => {
    if (a === "count") return { op: a, name: a, path: "" }
    if (!isPlainObject(a)) throw new Error("Invalid aggregate")
    const entries = Object.entries(a)
    if (entries.length !== 1) throw new Error("Invalid aggregate")
    const [[op, input]] = entries
    if (op === "countAs") {
      if (typeof input !== "string" || input.includes("=")) throw new Error("Invalid count alias")
      return { op: "count", name: input, path: "" }
    }
    if (!["min", "max", "sum", "avg"].includes(op)) {
      throw new Error("Invalid aggregate")
    }
    const column = field(input, op + "_")
    if (column.path === "body.headings" && (op === "min" || op === "max"))
      throw new Error(`${op} requires a scalar field`)
    if (
      (op === "sum" || op === "avg") &&
      ["file.path", "body.raw", "body.html", "body.headings"].includes(column.path)
    ) {
      throw new Error(`${op} requires a numeric field`)
    }
    return { op, ...column }
  })
  const names = [...keys, ...ops].map((v) => v.name)
  if (names.some((n) => !n || n.includes(".")) || new Set(names).size !== names.length) {
    throw new Error("Duplicate or invalid output name")
  }
  const accepts = compileFilter(having, "having")
  if (
    having !== undefined &&
    (!ops.length || conditionNames(having).some((n) => !ops.some((a) => a.name === n)))
  ) {
    throw new Error("having requires an aggregate name")
  }
  const order = sort.map(({ path, direction }) => {
    const column = keys.find((k) => k.path === path) ?? ops.find((a) => a.name === path)
    if (!column) throw new Error(`Unknown summary sort key '${path}'`)
    return { name: column.name, direction }
  })
  for (const { name } of keys) order.push({ name, direction: "asc" })

  const paths = [...new Set([...keys, ...ops].map((c) => c.path).filter(Boolean))]
  const readers = paths.map(compileField)
  const keyIndexes = keys.map((k) => paths.indexOf(k.path))
  const inputs = ops.map((o) => paths.indexOf(o.path))
  function run(records: readonly object[], matches: (row: object) => boolean) {
    if (limit === 0) return []
    const groups = new Map<string, Group>()
    const values: unknown[] = []
    function group(values: unknown[]) {
      const id = identify(values)
      let current = groups.get(id)
      if (!current) {
        current = {
          keys: values.map(canonical),
          states: ops.map(() => ({ count: 0, total: 0n, extreme: null })),
        }
        groups.set(id, current)
      }
      return current
    }
    const global = keys.length ? undefined : group([])
    for (const record of records) {
      if (!matches(record)) continue
      for (let i = 0; i < readers.length; i++) values[i] = readers[i](record)
      const { states } = global ?? group(keyIndexes.map((i) => values[i]))
      ops.forEach(({ op, path }, i) => {
        const state = states[i]
        const value = op === "count" ? 1 : values[inputs[i]]
        if (value == null) return
        state.count++
        if (op === "count") return
        if (op === "sum" || op === "avg") {
          if (typeof value !== "number" || !Number.isFinite(value))
            throw new Error(`${op} requires numeric values for ${path}`)
          state.total += units(value)
        } else {
          if (!(
            typeof value === "string" ||
            typeof value === "boolean" ||
            Number.isFinite(value) ||
            (value instanceof Date && Number.isFinite(value.getTime()))
          ))
            throw new Error(`${op} requires scalar values for ${path}`)
          const cmp = compareValues(value, state.extreme, op === "min" ? "asc" : "desc")
          if (cmp < 0 || (cmp === 0 && identify(value) < identify(state.extreme)))
            state.extreme = value === 0 ? 0 : value
        }
      })
    }
    const rows = []
    for (const [id, group] of groups) {
      const results = group.states.map(({ count, total, extreme }, i) => {
        switch (ops[i].op) {
          case "count":
            return count
          case "sum":
            return rounded(total, 1n)
          case "avg":
            return count ? rounded(total, BigInt(count)) : null
          default:
            return extreme
        }
      })
      const values = [...group.keys, ...results]
      const row = Object.fromEntries(names.map((name, i) => [name, values[i]]))
      if (accepts(row)) rows.push({ id, row })
    }
    rows.sort((a, b) => {
      for (const { name, direction } of order) {
        const cmp = compareValues(a.row[name], b.row[name], direction)
        if (cmp) return cmp
      }
      return compareValues(a.id, b.id, "asc")
    })
    return rows.slice(offset, limit === undefined ? undefined : offset + limit).map(({ row }) => row)
  }
  return { run, paths }
}
