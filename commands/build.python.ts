import { mkdirSync, readdirSync, rmSync } from "node:fs"
import path from "node:path"
import { defineCommand, defineTask } from "@pokit/core"
import { root, version } from "./lib/native"

export const wheelDir = path.join(root, "dist/python")

export function wheelIn(dir: string) {
  // setuptools converts prereleases such as 1.0.0-rc.3 to 1.0.0rc3.
  const expected = version().replace(/-rc\./, "rc").replace(/-alpha\./, "a").replace(/-beta\./, "b")
  const wheels = readdirSync(dir).filter((file) => file.endsWith(".whl"))
  if (wheels.length !== 1 || !wheels[0]!.startsWith(`piqit-${expected}-`)) {
    throw new Error(`Expected a piqit ${expected} wheel in ${dir}, found ${wheels.join(", ")}`)
  }
  return path.join(dir, wheels[0]!)
}

export const buildPython = defineTask({
  label: "Build a Python wheel with the Rust engine",
  run: async (r) => {
    rmSync(wheelDir, { recursive: true, force: true })
    mkdirSync(wheelDir, { recursive: true })
    const linux = process.platform === "linux"
    const out = linux ? path.join(wheelDir, "linux") : wheelDir
    await r.exec(["uv", "build", "--wheel", "sdks/python", "--out-dir", out])
    if (linux) {
      // The release runners use Ubuntu 22.04. Check the glibc requirement
      // before publishing a manylinux wheel.
      await r.exec([
        "uvx", "--with", "patchelf", "auditwheel", "repair", "--plat",
        `manylinux_2_35_${process.arch === "arm64" ? "aarch64" : "x86_64"}`,
        "--wheel-dir", wheelDir, wheelIn(out),
      ])
    }
    wheelIn(wheelDir)
  },
})

export const command = defineCommand({
  label: "Build the Python wheel for this machine",
  run: async (r) => { await r.run(buildPython) },
})
