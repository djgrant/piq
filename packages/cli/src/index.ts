/**
 * @piqit/cli - Configuration API for the piq command
 *
 * The command itself is a native program from @piqit/native. It runs
 * generate.ts when it needs to load a piq.config.ts.
 */

export { defineConfig, findConfig, loadConfig } from "./config.js"
export type { PiqConfig, DynamicPiqConfig, LoadedConfig, AnyResolver } from "./config.js"
export { env, file } from "./inputs.js"
export type { Input, InputDescription } from "./inputs.js"
