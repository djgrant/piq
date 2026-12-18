import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs"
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
 * The function that Rust uses to unwind. The linker in Xcode 26 cannot find it
 * unless it is public, but every Rust library has one with this name.
 */
const PERSONALITY = "rust_eh_personality"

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
    const exports = [...functions, PERSONALITY].flatMap((name) => ["-exported_symbol", `_${name}`])
    const target = ["-arch", arch, "-platform_version", "macos", MACOS, MACOS]
    await r.exec(["xcrun", "ld", "-r", "-w", ...target, ...exports, "-force_load", compiled, "-o", object])
    renameSymbol(object, `_${PERSONALITY}`, "_piq__eh_personality")
    await r.exec(["xcrun", "strip", "-x", object])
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

/** Renames a symbol in an object file. Xcode has no tool for this. */
function renameSymbol(file: string, from: string, to: string) {
  const object = readFileSync(file)
  const name = Buffer.from(`\0${from}\0`)
  let at = object.indexOf(name)
  if (from.length !== to.length || at < 0) throw new Error(`Cannot rename ${from} in ${file}`)
  // Xcode 26 writes a name again for each kind of reference to it
  for (; at >= 0; at = object.indexOf(name, at + 1)) object.write(to, at + 1)
  writeFileSync(file, object)
}

/**
 * Creates the package that Swift on macOS downloads.
 *
 * @param library - Contains the code for every processor
 */
export async function createFramework(r: Runner, library: string) {
  const output = path.join(swiftDir, "PiqEngine.xcframework")
  const include = path.join(root, "target/swift/include")
  rmSync(output, { recursive: true, force: true })
  rmSync(include, { recursive: true, force: true })
  // Xcode copies the headers of every framework into the same directory, so
  // module.modulemap needs a directory of its own
  writeHeaders(path.join(include, "CPiq"))
  mkdirSync(swiftDir, { recursive: true })
  await r.exec([
    "xcodebuild", "-create-xcframework", "-library", library, "-headers", include, "-output", output,
  ])
}

/**
 * Creates the package that Swift on Linux downloads.
 *
 * @param libraries - Paths by processor, such as `x86_64`
 * @see https://github.com/swiftlang/swift-evolution/blob/main/proposals/0482-swiftpm-static-library-binary-target-non-apple-platforms.md
 */
export function createArtifactBundle(libraries: Record<string, string>) {
  const output = path.join(swiftDir, "PiqEngine.artifactbundle")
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
