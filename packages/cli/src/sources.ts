import { existsSync, readFileSync, realpathSync } from "node:fs"
import path from "node:path"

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
 * local files it imports, directly or not.
 *
 * Installed packages are left out, as the lockfile covers them. Linked
 * workspace packages count as local.
 */
export function findSources(entry: string): string[] {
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
      const resolved = resolveLocal(specifier, path.dirname(source))
      if (resolved) pending.push(resolved)
    }
  }
  return [...sources]
}

function resolveLocal(specifier: string, from: string): string | undefined {
  let resolved: string
  try {
    resolved = Bun.resolveSync(specifier, from)
  } catch {
    // An optional import that is not installed
    return undefined
  }
  // Built-in modules resolve to a bare name
  if (!path.isAbsolute(resolved)) return undefined
  const real = realpathSync(resolved)
  return real.split(path.sep).includes("node_modules") ? undefined : real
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
