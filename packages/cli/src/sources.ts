import { existsSync, readFileSync, realpathSync } from "node:fs"
import * as nodeModule from "node:module"
import path from "node:path"
import { fileURLToPath } from "node:url"

const LOADERS: Record<string, "ts" | "tsx" | "js" | "jsx"> = {
  ".ts": "ts",
  ".mts": "ts",
  ".cts": "ts",
  ".tsx": "tsx",
  ".js": "js",
  ".mjs": "js",
  ".cjs": "js",
  ".jsx": "jsx",
}

const LOCKFILES = ["pnpm-lock.yaml", "bun.lock", "bun.lockb", "package-lock.json", "yarn.lock"]

/**
 * Finds the source files that a module is made of: the module itself and the
 * local files it imports, directly or not. Call this before importing the
 * module, and call the returned function afterwards.
 *
 * Installed packages are left out, as the lockfile covers them. Linked
 * workspace packages count as local.
 */
export function trackSources(entry: string): () => string[] {
  return process.versions.bun ? scanSources(entry) : recordSources(entry)
}

/** Bun has no module hooks that see every import, but can list imports. */
function scanSources(entry: string): () => string[] {
  const sources = new Set<string>()
  const pending = [realpathSync(entry)]
  while (pending.length > 0) {
    const source = pending.pop()!
    if (sources.has(source)) continue
    sources.add(source)

    const loader = LOADERS[path.extname(source)]
    if (!loader) continue
    const transpiler = new Bun.Transpiler({ loader })
    for (const { path: specifier } of transpiler.scanImports(readFileSync(source, "utf8"))) {
      const resolved = resolveWithBun(specifier, path.dirname(source))
      if (resolved && isLocal(resolved)) pending.push(resolved)
    }
  }
  return () => [...sources]
}

function resolveWithBun(specifier: string, from: string): string | undefined {
  try {
    const resolved = Bun.resolveSync(specifier, from)
    // Built-in modules resolve to a bare name
    return path.isAbsolute(resolved) ? realpathSync(resolved) : undefined
  } catch {
    // An optional import that is not installed
    return undefined
  }
}

/** Records what Node.js imports. */
function recordSources(entry: string): () => string[] {
  const sources = new Set([realpathSync(entry)])
  nodeModule.registerHooks({
    resolve(specifier, context, nextResolve) {
      const resolved = resolveWithNode(specifier, (name) => nextResolve(name, context))
      if (resolved.url.startsWith("file:")) {
        const file = realpathSync(fileURLToPath(resolved.url))
        if (isLocal(file)) sources.add(file)
      }
      return resolved
    },
  })
  return () => [...sources]
}

/** Adds the missing extension to imports such as `./settings`, as Bun does. */
function resolveWithNode<T>(specifier: string, resolve: (specifier: string) => T): T {
  try {
    return resolve(specifier)
  } catch (error) {
    if (!/^\.{0,2}\//.test(specifier)) throw error
    for (const suffix of [".ts", ".js", "/index.ts", "/index.js"]) {
      try {
        return resolve(specifier + suffix)
      } catch {}
    }
    throw error
  }
}

function isLocal(file: string): boolean {
  return !file.split(path.sep).includes("node_modules")
}

/** Finds the lockfile that decides which package versions a file imports. */
export function findLockfile(from: string): string | undefined {
  let dir = path.dirname(from)
  while (true) {
    const found = LOCKFILES.map((name) => path.join(dir, name)).find((file) => existsSync(file))
    if (found) return found
    const parent = path.dirname(dir)
    if (parent === dir) return undefined
    dir = parent
  }
}
