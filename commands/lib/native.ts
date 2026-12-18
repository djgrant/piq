import { readdirSync, readFileSync, statSync } from "node:fs"
import path from "node:path"

export const root = path.resolve(import.meta.dirname, "../..")
export const platformsDir = path.join(root, "packages/native/platforms")

/** Platforms with a package, such as `darwin-arm64`. */
export const platforms = readdirSync(platformsDir).sort()

/** This machine's platform. */
export const platform = `${process.platform}-${process.arch}`

/** Returns the files that a platform's package must contain. */
export function nativeFiles(platform: string): [addon: string, command: string] {
  return ["piq.node", platform.startsWith("win32") ? "piq.exe" : "piq"]
}

/** Throws when a platform's package has no binaries. */
export function checkNative(platform: string) {
  for (const file of nativeFiles(platform)) {
    const size = statSync(path.join(platformsDir, platform, file), { throwIfNoEntry: false })?.size
    if (!size) {
      throw new Error(`@piqit/native-${platform} has no ${file}. Run: pok native fetch`)
    }
  }
}

export function version(): string {
  return JSON.parse(readFileSync(path.join(root, "packages/native/package.json"), "utf8")).version
}
