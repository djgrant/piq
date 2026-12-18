/**
 * @piqit/native - The piq engine, for JavaScript runtimes
 *
 * The engine is written in Rust. Each platform's build is a separate package,
 * and package managers install only the one that fits.
 */

import { createRequire } from "node:module"
import path from "node:path"

/** A file collection as data. Has the same form as a collection in `piq.json`. */
export interface Collection {
  base: string
  path: string
  fields?: string[]
  body?: BodyPart[]
}

export type BodyPart = "raw" | "html" | "headings"

/** A query as data. See `spec/README.md` for how the engine runs it. */
export interface Query {
  scan?: Record<string, unknown>
  filter?: Record<string, unknown>
  select: string[]
  sort?: Array<{ path: string; direction: "asc" | "desc" }>
  limit?: number
}

/** A document's selected values, grouped by namespace. */
export type Document = Record<string, Record<string, unknown>>

/** An error in a document, such as frontmatter that is not closed. */
export class DocumentError extends Error {
  override name = "DocumentError"

  constructor(
    message: string,
    /** The file, when the document came from one */
    readonly filePath?: string
  ) {
    super(message)
  }
}

interface Addon {
  query(request: string): Promise<string>
  pathParams(pattern: string): string[]
  parseFrontmatter(text: string): string
  parseBody(text: string, parts: string): string
}

const require = createRequire(import.meta.url)
const platformPackage = `@piqit/native-${process.platform}-${process.arch}`

function resolvePlatformFile(file: string): string {
  try {
    return path.join(path.dirname(require.resolve(`${platformPackage}/package.json`)), file)
  } catch {
    throw new Error(
      `piq has no build for ${process.platform} ${process.arch}, or ${platformPackage} was not ` +
        "installed. Check that your package manager installs optional dependencies."
    )
  }
}

let addon: Addon | undefined

/** Loaded on first use, so that importing this package works everywhere. */
function load(): Addon {
  return (addon ??= require(resolvePlatformFile("piq.node")) as Addon)
}

/** Returns the path of the `piq` command for this platform. */
export function commandPath(): string {
  return resolvePlatformFile(process.platform === "win32" ? "piq.exe" : "piq")
}

/**
 * Runs a query. The work happens on other threads.
 *
 * @param root - The directory where a relative collection base starts
 * @throws DocumentError when a document cannot be read
 */
export async function query(
  root: string,
  collection: Collection,
  query: Query
): Promise<Document[]> {
  const { rows, error } = JSON.parse(
    await load().query(JSON.stringify({ root, collection, query }))
  ) as { rows: Document[]; error?: { message: string; file: string | null } }
  if (!error) return rows
  throw error.file === null ? new Error(error.message) : new DocumentError(error.message, error.file)
}

/**
 * Returns the names of a path pattern's params.
 *
 * @throws Error when the pattern is not valid
 */
export function pathParams(pattern: string): string[] {
  return load().pathParams(pattern)
}

/**
 * Returns a document's frontmatter fields, or null when it has none.
 *
 * @throws DocumentError when the frontmatter is not closed
 */
export function parseFrontmatter(text: string): Record<string, unknown> | null {
  try {
    return JSON.parse(load().parseFrontmatter(text))
  } catch (error) {
    throw new DocumentError((error as Error).message)
  }
}

/** Returns parts of a document's body. The text may start with frontmatter. */
export function parseBody(text: string, parts: BodyPart[]): Partial<Record<BodyPart, unknown>> {
  return JSON.parse(load().parseBody(text, JSON.stringify(parts)))
}
