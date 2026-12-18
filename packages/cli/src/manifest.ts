import { readFileSync } from "node:fs"
import path from "node:path"
import type { CollectionDescription } from "piqit"
import { loadConfig, type AnyResolver } from "./config.js"
import type { InputDescription } from "./inputs.js"
import { findLockfile, findSources } from "./sources.js"

/** What the native CLI needs to know about a project. See spec/README.md. */
export interface Manifest {
  version: 1
  inputs: InputDescription[]
  uncacheable?: string
  collections: Record<string, CollectionDescription | { host: string }>
}

/** Loads a config and describes it as data. */
export async function createManifest(configPath: string): Promise<Manifest> {
  // Listed before loading, so that an edit made in between is noticed
  const sources = findSources(configPath)
  const { collections, inputs } = await loadConfig(configPath)
  const lockfile = findLockfile(configPath)
  const uncacheable = findUndeclaredEnv(sources)

  return {
    version: 1,
    inputs: [
      // The config's own path can be a link to the first source
      ...[...new Set([configPath, ...sources, ...(lockfile ? [lockfile] : [])])].map(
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

function describe(resolver: AnyResolver): CollectionDescription | { host: string } {
  return resolver.describe?.() ?? { host: "Its resolver runs in JavaScript" }
}

/**
 * Looks for environment variables that are read directly. The native CLI
 * cannot know which ones matter, so it must not reuse the manifest.
 */
function findUndeclaredEnv(sources: string[]): string | undefined {
  const ownDir = path.resolve(import.meta.dirname, "..") + path.sep
  const source = sources.find(
    (file) =>
      !file.startsWith(ownDir) &&
      /\b(process|Bun|import\.meta)\.env\b/.test(readFileSync(file, "utf8"))
  )
  return source && `${source} reads the environment directly. Declare the variable with env()`
}
