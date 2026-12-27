import { mkdirSync, readdirSync, rmSync } from "node:fs"
import path from "node:path"
import { defineCommand, defineTask } from "@pokit/core"
import { platform, root, version } from "./lib/native"

export const wheelDir = path.join(root, "dist/python")

// A universal2 tag would let pip install either single-architecture wheel on both Macs.
const macTags: Record<string, RegExp> = {
  "darwin-arm64": /-macosx_\d+_\d+_arm64\.whl$/,
  "darwin-x64": /-macosx_\d+_\d+_x86_64\.whl$/,
}

export function wheelIn(dir: string, target = platform) {
  // setuptools converts prereleases such as 1.0.0-rc.3 to 1.0.0rc3.
  const expected = version().replace(/-rc\./, "rc").replace(/-alpha\./, "a").replace(/-beta\./, "b")
  const wheels = readdirSync(dir).filter((file) => file.endsWith(".whl"))
  const [wheel] = wheels
  if (wheels.length !== 1 || !wheel?.startsWith(`piqit-${expected}-`)) {
    throw new Error(`Expected a piqit ${expected} wheel in ${dir}, found ${wheels.join(", ")}`)
  }
  const macTag = macTags[target]
  if (macTag && !macTag.test(wheel)) {
    throw new Error(`Expected a ${target} wheel in ${dir}, found ${wheel}`)
  }
  return path.join(dir, wheel)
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
