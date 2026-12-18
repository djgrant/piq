/**
 * @piqit/cli - Configuration API for the piq CLI
 *
 * This module exports the pieces a piq.config.ts needs. The programs in this
 * package are separate: generate.ts turns a config into a manifest for the
 * native CLI, and cli.ts runs whole queries in Bun.
 */

export { defineConfig, findConfig, loadConfig } from "./config.js"
export type { PiqConfig, DynamicPiqConfig, LoadedConfig, AnyResolver } from "./config.js"
export { env, file } from "./inputs.js"
export type { Input, InputDescription } from "./inputs.js"
