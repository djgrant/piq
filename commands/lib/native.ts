import { readdirSync, readFileSync, statSync } from "node:fs"
import path from "node:path"

export const root = path.resolve(import.meta.dirname, "../..")
export const platformsDir = path.join(root, "sdks/typescript/native/platforms")

/** Platforms with a build, such as `darwin-arm64`. */
export const platforms = readdirSync(platformsDir).sort()

/** This machine's platform. */
export const platform = `${process.platform}-${process.arch}`

/** The program that `cargo build --release` creates. */
export const commandFile = process.platform === "win32" ? "piq.exe" : "piq"

/** Throws when a platform's npm package has no engine. */
export function checkNative(platform: string) {
  const file = path.join(platformsDir, platform, "piq.node")
  if (!statSync(file, { throwIfNoEntry: false })?.size) {
    throw new Error(`@piqit/native-${platform} has no piq.node. Run: pok native fetch`)
  }
}

export function version(): string {
  return JSON.parse(readFileSync(path.join(platformsDir, "../package.json"), "utf8")).version
}
