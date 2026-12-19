import { readFileSync } from "node:fs"
import path from "node:path"
import { splitPath } from "../record.js"
import { isBuiltIn } from "../run.js"
import type { AnyResolver, CollectionDescription } from "../types.js"
import { loadConfig } from "./config.js"
import type { InputDescription } from "./inputs.js"
import { findLockfile, trackSources } from "./sources.js"

/** What the native CLI needs to know about a project. See spec/README.md. */
export interface Manifest {
  version: 1
  inputs: InputDescription[]
  uncacheable?: string
  collections: Record<string, CollectionDescription | HostCollection>
}

/** A collection that only its own resolver can query. */
interface HostCollection {
  host: string
  scan?: string[]
  filter?: string[]
  select?: string[]
}

/** Loads a config and describes it as data. */
export async function createManifest(configPath: string): Promise<Manifest> {
  const sources = trackSources(configPath)
  const { collections, inputs } = await loadConfig(configPath)
  const lockfile = findLockfile(configPath)
  const uncacheable = findUndeclaredEnv(sources())

  return {
    version: 1,
    inputs: [
      // The config's own path can be a link to the first source
      ...[...new Set([configPath, ...sources(), ...(lockfile ? [lockfile] : [])])].map(
        (file) => ({ type: "file", path: file }) as const
      ),
      ...inputs,
    ],
    ...(uncacheable && { uncacheable }),
    collections: Object.fromEntries(
      Object.entries(collections).map(([name, resolver]) => [name, describe(resolver)])
    ),
  }
}

function describe(resolver: AnyResolver): CollectionDescription | HostCollection {
  const host = "Its resolver runs in JavaScript"
  if (isBuiltIn(resolver)) return resolver.describe?.() ?? { host }
  // The user gets an error about the missing `fields` when they query the collection
  if (!Array.isArray(resolver.fields)) return { host }
  const names = (namespace: string) =>
    resolver.fields.map(splitPath).flatMap(([first, name]) => (first === namespace ? [name] : []))
  return {
    host,
    scan: names("params"),
    filter: names("frontmatter"),
    select: [...resolver.fields],
  }
}

/**
 * Looks for environment variables that are read directly. The native CLI
 * cannot know which ones matter, so it must not reuse the manifest.
 */
function findUndeclaredEnv(sources: string[]): string | undefined {
  const ownDir = path.resolve(import.meta.dirname, "../..") + path.sep
  const source = sources.find(
    (file) =>
      !file.startsWith(ownDir) &&
      /\b(process|Bun|import\.meta)\.env\b/.test(readFileSync(file, "utf8"))
  )
  return source && `${source} reads the environment directly. Declare the variable with env()`
}
