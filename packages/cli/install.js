// Replaces bin/piq with the native command. See bin/piq.
import { chmodSync, copyFileSync, renameSync, rmSync } from "node:fs"
import path from "node:path"

const bin = path.join(import.meta.dirname, "bin/piq")
const isInstalled = import.meta.dirname.split(path.sep).includes("node_modules")

// Windows needs the .exe extension, and the repository keeps its own copy
if (isInstalled && process.platform !== "win32") {
  // Renamed into place, because pnpm links bin/piq to a shared store
  const partial = `${bin}.${process.pid}.tmp`
  try {
    const { commandPath } = await import("@piqit/native")
    copyFileSync(commandPath(), partial)
    chmodSync(partial, 0o755)
    renameSync(partial, bin)
  } catch (error) {
    rmSync(partial, { force: true })
    console.warn(`piq will start through Node.js, which is slower: ${error.message}`)
  }
}
