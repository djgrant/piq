import { readdirSync, readFileSync, statSync } from "node:fs"
import path from "node:path"

export const root = path.resolve(import.meta.dirname, "..")
export const platformsDir = path.join(root, "packages/native/platforms")

/** Platforms with a package, such as `darwin-arm64`. */
export const platforms = readdirSync(platformsDir).sort()

/** The files that a platform's package must contain. */
export function nativeFiles(platform) {
  return ["piq.node", platform.startsWith("win32") ? "piq.exe" : "piq"]
}

/** Throws when a platform's package has no binaries. */
export function checkNative(platform) {
  for (const file of nativeFiles(platform)) {
    const size = statSync(path.join(platformsDir, platform, file), { throwIfNoEntry: false })?.size
    if (!size) {
      throw new Error(`@piqit/native-${platform} has no ${file}. Run: node scripts/fetch-native.mjs`)
    }
  }
}

export function version() {
  return JSON.parse(readFileSync(path.join(root, "packages/native/package.json"), "utf8")).version
}
