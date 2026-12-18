/**
 * piq CLI Configuration
 *
 * Collections are declared in a piq.config.ts (or .js) at or above the
 * directory where `piq` runs. Bun imports TypeScript configs natively.
 */

import type { Resolver, StandardSchema } from "piqit"
import path from "node:path"
import { existsSync } from "node:fs"
import { pathToFileURL } from "node:url"
import type { Input, InputDescription } from "./inputs.js"

export type AnyResolver = Resolver<StandardSchema, StandardSchema, StandardSchema>

export interface PiqConfig {
  /** Named collections queryable via `piq <name>` */
  collections: Record<string, AnyResolver>
}

type Inputs = Record<string, Input<unknown>>

type InputValues<I extends Inputs> = {
  [K in keyof I]: I[K] extends Input<infer T> ? T : never
}

/** A config whose collections depend on more than its source code. */
export interface DynamicPiqConfig<I extends Inputs = Inputs> {
  /**
   * Everything outside the source code that the collections depend on. The
   * CLI saves the result of `load`, and runs it again when one of these
   * changes.
   */
  inputs: I
  /** Creates the collections from the current input values */
  load(values: InputValues<I>): PiqConfig
}

/** What a config resolves to, along with the inputs it declared. */
export interface LoadedConfig extends PiqConfig {
  inputs: InputDescription[]
}

/**
 * Types a config, which is the default export of piq.config.ts.
 *
 * @example
 * export default defineConfig({
 *   collections: { posts: fileMarkdown({ ... }) },
 * })
 *
 * @example
 * // The collections depend on an environment variable
 * export default defineConfig({
 *   inputs: { mailDir: env("MAIL_DIR") },
 *   load: ({ mailDir }) => ({
 *     collections: { mail: fileMarkdown({ base: mailDir ?? "mail", ... }) },
 *   }),
 * })
 */
export function defineConfig(config: PiqConfig): PiqConfig
export function defineConfig<I extends Inputs>(config: DynamicPiqConfig<I>): DynamicPiqConfig<I>
export function defineConfig<T>(config: T): T {
  return config
}

const CONFIG_FILENAMES = ["piq.config.ts", "piq.config.js"]

/**
 * Walk up from a directory to find the nearest piq config file.
 *
 * @returns Absolute path to the config, or null if none found
 */
export function findConfig(startDir: string): string | null {
  let dir = path.resolve(startDir)
  while (true) {
    for (const filename of CONFIG_FILENAMES) {
      const candidate = path.join(dir, filename)
      if (existsSync(candidate)) return candidate
    }
    const parent = path.dirname(dir)
    if (parent === dir) return null
    dir = parent
  }
}

/**
 * Load and validate a piq config file.
 *
 * @throws Error if the default export is not a config with collections
 */
export async function loadConfig(configPath: string): Promise<LoadedConfig> {
  const mod = await import(pathToFileURL(configPath).href)
  const exported = mod.default as PiqConfig | DynamicPiqConfig | undefined
  const inputs = exported && "load" in exported ? Object.entries(exported.inputs ?? {}) : []
  const config =
    exported && "load" in exported
      ? exported.load(
          Object.fromEntries(
            inputs.map(([name, input]) => [name, input.read(path.dirname(configPath))])
          )
        )
      : exported
  if (!config || typeof config !== "object" || !config.collections) {
    throw new Error(
      `${configPath} must default-export a config with a 'collections' object (use defineConfig from @piqit/cli)`
    )
  }
  return {
    collections: config.collections,
    inputs: inputs.map(([, input]) => input.description),
  }
}
