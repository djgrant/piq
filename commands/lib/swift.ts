import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs"
import path from "node:path"
import type { Runner } from "@pokit/core"
import { root, version } from "./native"

/** Where `Package.swift` looks for the engine. */
export const swiftDir = path.join(root, "dist/swift")

const headers = path.join(root, "crates/piq-ffi/include")
const functions = ["piq_query", "piq_free"]

/** Matches the oldest macOS in Package.swift. */
const MACOS = "11.0"

/**
 * Compiles the engine for this machine as a static library. Only the functions
 * in piq.h are visible in it, so that an app can also contain other libraries
 * that are written in Rust.
 *
 * @returns The library's path
 */
export async function buildLibrary(r: Runner): Promise<string> {
  const dir = path.join(root, "target/swift")
  mkdirSync(dir, { recursive: true })
  const object = path.join(dir, "piq.o")
  const library = path.join(dir, "libpiq.a")
  const compile = "cargo rustc --release --locked -p piq-ffi --crate-type staticlib"
  const compiled = "target/release/libpiq.a"
  rmSync(library, { force: true })

  if (process.platform === "darwin") {
    await r.exec(compile, {
      env: { MACOSX_DEPLOYMENT_TARGET: MACOS },
    })
    const arch = process.arch === "x64" ? "x86_64" : "arm64"
    const exports = functions.flatMap((name) => ["-exported_symbol", `_${name}`])
    const target = ["-arch", arch, "-platform_version", "macos", MACOS, MACOS]
    // `strip` would make this smaller, but the one in Xcode 26 breaks files that
    // contain bitcode from a newer LLVM, as Rust's standard library does
    await r.exec(["xcrun", "ld", "-r", "-w", "-S", ...target, ...exports, "-force_load", compiled, "-o", object])
    await r.exec(["xcrun", "libtool", "-static", "-o", library, object])
  } else {
    await r.exec(compile)
    // Rust's standard library contains LLVM bitcode, which makes linkers with
    // an older LLVM fail
    const bitcode = [".llvmbc", ".llvmcmd"].map((name) => `--remove-section=${name}`)
    await r.exec(["objcopy", ...bitcode, compiled])
    const roots = functions.map((name) => `--undefined=${name}`)
    await r.exec(["ld", "-r", "--gc-sections", ...roots, compiled, "-o", object])
    const keep = functions.map((name) => `--keep-global-symbol=${name}`)
    await r.exec(["objcopy", "--strip-debug", ...keep, object])
    await r.exec(["ar", "rcs", library, object])
  }
  return library
}

/**
 * Creates the package that Swift on macOS downloads.
 *
 * @param library - Contains the code for every processor
 * @param dir - Where to create it
 */
export async function createFramework(r: Runner, library: string, dir = swiftDir) {
  const output = path.join(dir, "PiqEngine.xcframework")
  const include = path.join(root, "target/swift/include")
  rmSync(output, { recursive: true, force: true })
  rmSync(include, { recursive: true, force: true })
  // Xcode copies the headers of every framework into the same directory, so
  // module.modulemap needs a directory of its own
  writeHeaders(path.join(include, "CPiq"))
  mkdirSync(dir, { recursive: true })
  await r.exec([
    "xcodebuild", "-create-xcframework", "-library", library, "-headers", include, "-output", output,
  ])
}

/**
 * Creates the package that Swift on Linux downloads.
 *
 * @param libraries - Paths by processor, such as `x86_64`
 * @param dir - Where to create it
 * @see https://github.com/swiftlang/swift-evolution/blob/main/proposals/0482-swiftpm-static-library-binary-target-non-apple-platforms.md
 */
export function createArtifactBundle(libraries: Record<string, string>, dir = swiftDir) {
  const output = path.join(dir, "PiqEngine.artifactbundle")
  rmSync(output, { recursive: true, force: true })
  writeHeaders(path.join(output, "include"))
  const variants = Object.entries(libraries).map(([arch, library]) => {
    const name = `${arch}/libpiq.a`
    cpSync(library, path.join(output, name))
    return {
      path: name,
      supportedTriples: [`${arch}-unknown-linux-gnu`],
      staticLibraryMetadata: {
        headerPaths: ["include"],
        moduleMapPath: "include/module.modulemap",
      },
    }
  })
  const artifacts = { PiqEngine: { type: "staticLibrary", version: version(), variants } }
  const info = { schemaVersion: "1.0", artifacts }
  writeFileSync(path.join(output, "info.json"), `${JSON.stringify(info, null, 2)}\n`)
}

function writeHeaders(dir: string) {
  cpSync(headers, dir, { recursive: true })
  writeFileSync(path.join(dir, "module.modulemap"), 'module CPiq { header "piq.h" export * }\n')
}
