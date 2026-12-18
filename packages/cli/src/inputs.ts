import { readFileSync } from "node:fs"
import path from "node:path"

/**
 * An input in a form that the native CLI can check without running
 * JavaScript. See the manifest format in spec/README.md.
 */
export type InputDescription =
  | { type: "file"; path: string }
  | { type: "env"; name: string }

/** A value that a config depends on, declared with `env()` or `file()`. */
export interface Input<T> {
  description: InputDescription
  /** Reads the current value. Relative paths start at the project root. */
  read(root: string): T
}

/**
 * Declares that a config depends on an environment variable.
 *
 * @returns An input whose value is undefined when the variable is not set
 */
export function env(name: string): Input<string | undefined> {
  return {
    description: { type: "env", name },
    read: () => process.env[name],
  }
}

/**
 * Declares that a config depends on a file's contents.
 *
 * Files that the config imports are tracked already and do not need this.
 *
 * @param filePath - A path relative to the config
 * @returns An input whose value is the file's text
 */
export function file(filePath: string): Input<string> {
  return {
    description: { type: "file", path: filePath },
    read: (root) => readFileSync(path.resolve(root, filePath), "utf8"),
  }
}
