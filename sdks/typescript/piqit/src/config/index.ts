/**
 * piqit/config - Describes a project's collections, for the piq command
 *
 * The command is a native program. It runs generate.ts when it needs to load
 * a piq.config.ts. This is separate from the main entry point because it
 * needs Node.js or Bun.
 */

export { defineConfig, findConfig, loadConfig } from "./config.js"
export type { PiqConfig, DynamicPiqConfig, LoadedConfig, AnyResolver } from "./config.js"
export { env, file } from "./inputs.js"
export type { Input, InputDescription } from "./inputs.js"
