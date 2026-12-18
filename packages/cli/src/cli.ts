#!/usr/bin/env bun
/**
 * piq CLI, running in Bun
 *
 * The native CLI passes a command on to this one when a collection's resolver
 * is JavaScript. Both must behave the same, which spec/cli checks.
 *
 * Query document collections declared in piq.config.ts from the command
 * line. Output is JSON lines by default so results compose with other
 * tools and stay cheap to consume.
 */

import { from, type QueryBuilder } from "piqit"
import { findConfig, loadConfig, type AnyResolver, type PiqConfig } from "./config.js"
import { readFile } from "node:fs/promises"
import { parseArgs } from "node:util"
import path from "node:path"

const USAGE = `Usage:
  piq                                    List collections
  piq skill                              Print the piq agent skill
  piq <collection> --schema              Show queryable fields
  piq <collection> [options]             Run a query

Query options:
  --scan k[:op]=v     Constrain path params (repeatable, cheapest stage)
  --filter k[:op]=v   Constrain loaded fields (repeatable)
  --select a,b,c      Dot-paths to return (required for queries)
  --sort path[:desc]  Sort by dot-path (repeatable, asc default)
  --limit n           Cap result count (applied after sort)

Operators (op defaults to eq):
  eq                  Equals
  ieq                 Equals, ignoring case
  contains            Contains the substring (or an array element does)
  icontains           Contains the substring, ignoring case

  e.g. --scan from:ieq=alice@example.com --filter subject:icontains=kickoff

Output options:
  --json              JSON array instead of JSON lines
  --table             Aligned table for humans
  --raw               Plain values, one per line (single --select path)
  --raw0              Plain values, NUL-separated (for xargs -0)

Other:
  --config <path>     Explicit config file (default: nearest piq.config.ts)
  --no-cache          Accepted for the native CLI, which saves loaded configs
  --help              Show this help
`

class CliError extends Error {}

async function readSkill(): Promise<string> {
  const candidates = [
    path.resolve(import.meta.dir, "../SKILL.md"),
    path.resolve(import.meta.dir, "../../../SKILL.md"),
  ]
  for (const candidate of candidates) {
    try {
      return await readFile(candidate, "utf8")
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code !== "ENOENT") throw error
    }
  }
  throw new CliError("The piq agent skill was not included in this installation.")
}

function parsePair(input: string, flag: string): [string, string] {
  const eq = input.indexOf("=")
  if (eq === -1) {
    throw new CliError(`--${flag} expects field[:op]=value, got: ${input}`)
  }
  return [input.slice(0, eq), input.slice(eq + 1)]
}

const OPERATORS = ["eq", "ieq", "contains", "icontains"] as const
type Operator = (typeof OPERATORS)[number]

/**
 * Parses a `field[:op]=value` constraint into the library's constraint form.
 * Plain `eq` stays an exact value so resolvers can use it to narrow globs.
 *
 * @param coerce - Whether equality values become JSON primitives. Scan values
 *   are path params, which are always strings.
 */
function parseConstraint(input: string, flag: string, coerce: boolean): [string, unknown] {
  const [lhs, value] = parsePair(input, flag)

  if (lhs.endsWith("~")) {
    throw new CliError(
      `--${flag} ${input} is no longer supported. Use --${flag} ${lhs.slice(0, -1)}:contains=${value}`
    )
  }

  const colon = lhs.indexOf(":")
  const field = colon === -1 ? lhs : lhs.slice(0, colon)
  const op = colon === -1 ? "eq" : lhs.slice(colon + 1)
  if (!field) {
    throw new CliError(`--${flag} expects field[:op]=value, got: ${input}`)
  }
  if (!OPERATORS.includes(op as Operator)) {
    throw new CliError(
      `Unknown operator '${op}' in --${flag} ${input}. Use one of: ${OPERATORS.join(", ")}`
    )
  }

  const exact = coerce ? coerceValue(value) : value
  switch (op as Operator) {
    case "eq":
      return [field, exact]
    case "ieq":
      return [field, { equals: exact, ignoreCase: true }]
    case "contains":
      return [field, { contains: value }]
    case "icontains":
      return [field, { contains: value, ignoreCase: true }]
  }
}

/** Coerce CLI strings to JSON primitives where unambiguous */
function coerceValue(raw: string): unknown {
  if (/^(true|false|null)$/.test(raw)) return JSON.parse(raw)
  // Number() accepts leading zeros, which JSON does not
  if (/^-?\d+(\.\d+)?$/.test(raw)) return Number(raw)
  return raw
}

function describeCollection(name: string, resolver: AnyResolver): string {
  const meta = resolver.meta
  if (!meta) return `${name}\n  (no schema metadata exposed by this resolver)`
  const lines = [name]
  if (meta.scanKeys?.length) lines.push(`  scan:   ${meta.scanKeys.join(", ")}`)
  if (meta.filterKeys?.length) lines.push(`  filter: ${meta.filterKeys.join(", ")}`)
  if (meta.selectPaths?.length) lines.push(`  select: ${meta.selectPaths.join(", ")}`)
  return lines.join("\n")
}

function renderTable(rows: Record<string, unknown>[]): string {
  if (rows.length === 0) return "(no results)"
  const columns = [...new Set(rows.flatMap((r) => Object.keys(r)))]
  const cell = (value: unknown): string =>
    value === undefined ? "" : typeof value === "string" ? value : JSON.stringify(value)
  const widths = columns.map((col) =>
    Math.max(col.length, ...rows.map((r) => cell(r[col]).length))
  )
  const line = (values: string[]) =>
    values.map((v, i) => v.padEnd(widths[i])).join("  ").trimEnd()
  return [
    line(columns),
    line(widths.map((w) => "-".repeat(w))),
    ...rows.map((r) => line(columns.map((col) => cell(r[col])))),
  ].join("\n")
}

/**
 * Render rows as bare values joined by `separator`. Raw output carries no
 * field names, so a row must hold exactly one primitive value.
 */
function renderRaw(rows: Record<string, unknown>[], separator: string, flag: string): string {
  let out = ""
  for (const row of rows) {
    const values = Object.values(row)
    if (values.length !== 1) {
      throw new CliError(
        `--${flag} expects one value per row, got ${values.length}. Select a single concrete path, not a wildcard.`
      )
    }
    const value = values[0]
    if (value === null || value === undefined) {
      out += separator
      continue
    }
    if (typeof value === "object") {
      throw new CliError(
        `--${flag} expects a string, number, or boolean, got ${Array.isArray(value) ? "an array" : "an object"}. Use --json for structured values.`
      )
    }
    out += String(value) + separator
  }
  return out
}

export async function run(argv: string[]): Promise<number> {
  const { values, positionals } = parseArgs({
    args: argv,
    allowPositionals: true,
    options: {
      scan: { type: "string", multiple: true },
      filter: { type: "string", multiple: true },
      select: { type: "string" },
      sort: { type: "string", multiple: true },
      limit: { type: "string" },
      json: { type: "boolean" },
      table: { type: "boolean" },
      raw: { type: "boolean" },
      raw0: { type: "boolean" },
      schema: { type: "boolean" },
      config: { type: "string" },
      "no-cache": { type: "boolean" },
      help: { type: "boolean" },
    },
  })

  if (values.help) {
    console.log(USAGE)
    return 0
  }

  if (positionals[0] === "skill") {
    process.stdout.write(await readSkill())
    return 0
  }

  const outputModes = (["json", "table", "raw", "raw0"] as const).filter((m) => values[m])
  if (outputModes.length > 1) {
    throw new CliError(
      `Output modes are mutually exclusive, got: ${outputModes.map((m) => `--${m}`).join(", ")}`
    )
  }

  const configPath = values.config
    ? path.resolve(values.config)
    : findConfig(process.cwd())
  if (!configPath) {
    throw new CliError(
      "No piq.config.ts found in this directory or any parent. Create one exporting defineConfig({ collections: { ... } })."
    )
  }

  // Resolvers with relative base paths resolve against cwd, so anchor
  // execution at the config's directory
  process.chdir(path.dirname(configPath))
  const config: PiqConfig = await loadConfig(configPath)
  const collectionNames = Object.keys(config.collections)

  if (positionals.length === 0) {
    console.log(`Collections in ${configPath}:\n`)
    for (const name of collectionNames) {
      console.log(describeCollection(name, config.collections[name]))
    }
    return 0
  }

  const collectionName = positionals[0]
  const resolver = config.collections[collectionName]
  if (!resolver) {
    throw new CliError(
      `Unknown collection '${collectionName}'. Available: ${collectionNames.join(", ")}`
    )
  }

  if (values.schema) {
    console.log(describeCollection(collectionName, resolver))
    return 0
  }

  if (!values.select) {
    throw new CliError(
      `--select is required. Run 'piq ${collectionName} --schema' to see selectable paths.`
    )
  }

  // Validate paths against resolver metadata when available, so typos fail
  // loudly instead of producing silently empty columns
  const validPaths = resolver.meta?.selectPaths
  const assertValidPath = (p: string, flag: string): void => {
    if (!validPaths?.length) return
    if (validPaths.includes(p)) return
    const namespace = p.split(".")[0]
    if (p === `${namespace}.*` && validPaths.some((v) => v.startsWith(`${namespace}.`))) return
    if (validPaths.includes(`${namespace}.*`) && p.startsWith(`${namespace}.`)) return
    throw new CliError(
      `Unknown ${flag} path '${p}'. Valid paths: ${validPaths.join(", ")}`
    )
  }

  let query = from(resolver) as QueryBuilder<AnyResolver, Record<string, unknown>>

  for (const input of values.scan ?? []) {
    const [field, constraint] = parseConstraint(input, "scan", false)
    query = query.scan({ [field]: constraint })
  }
  for (const input of values.filter ?? []) {
    const [field, constraint] = parseConstraint(input, "filter", true)
    query = query.filter({ [field]: constraint })
  }
  for (const sortSpec of values.sort ?? []) {
    const [sortPath, direction = "asc"] = sortSpec.split(":")
    if (direction !== "asc" && direction !== "desc") {
      throw new CliError(`--sort direction must be asc or desc, got: ${sortSpec}`)
    }
    assertValidPath(sortPath, "sort")
    query = query.sort(sortPath as never, direction)
  }
  if (values.limit !== undefined) {
    const limit = Number(values.limit)
    if (!Number.isInteger(limit) || limit < 0) {
      throw new CliError(`--limit must be a non-negative integer, got: ${values.limit}`)
    }
    query = query.limit(limit)
  }

  const selectPaths = values.select.split(",").map((s) => s.trim()).filter(Boolean)
  for (const p of selectPaths) {
    assertValidPath(p, "select")
  }
  const rawFlag = values.raw ? "raw" : values.raw0 ? "raw0" : undefined
  if (rawFlag && selectPaths.length !== 1) {
    throw new CliError(
      `--${rawFlag} expects exactly one --select path, got ${selectPaths.length}. Raw output has no field names to tell values apart.`
    )
  }
  const rows = await (query.select(...(selectPaths as never[])) as QueryBuilder<
    AnyResolver,
    Record<string, unknown>
  >).exec()

  if (rawFlag) {
    // Written unbuffered: the trailing separator is the value's own, and
    // raw0 must emit no newline at all
    process.stdout.write(renderRaw(rows, values.raw0 ? "\0" : "\n", rawFlag))
  } else if (values.table) {
    console.log(renderTable(rows))
  } else if (values.json) {
    console.log(JSON.stringify(rows, null, 2))
  } else {
    for (const row of rows) {
      console.log(JSON.stringify(row))
    }
  }
  return 0
}

if (import.meta.main) {
  // Set exitCode rather than calling process.exit(): stdout writes to a pipe
  // complete asynchronously once the 64 KiB pipe buffer fills, and exiting
  // immediately drops whatever the reader hasn't consumed yet
  run(process.argv.slice(2))
    .then((code) => {
      process.exitCode = code
    })
    .catch((error) => {
      console.error(error instanceof CliError ? error.message : error)
      process.exitCode = 1
    })
}
