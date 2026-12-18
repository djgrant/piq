import { mkdirSync } from "node:fs"
import path from "node:path"
import { defineCommand, defineTask } from "@pokit/core"
import { commandFile, platform, root } from "./lib/native"

/** Where archives of the command are created. */
export const archivesDir = path.join(root, "dist/cli")

/** Packs the command that `pok build` compiled, as releases contain it. */
export const packageCli = defineTask({
  label: "Pack the piq command",
  run: async (r) => {
    mkdirSync(archivesDir, { recursive: true })
    // Relative, because some versions of tar read C: as the name of a server
    const archive = `dist/cli/piq-${platform}.tar.gz`
    await r.exec(["tar", "-czf", archive, "-C", "target/release", commandFile])
  },
})

export const command = defineCommand({
  label: "Pack the piq command for this machine",
  run: async (r) => {
    await r.run(packageCli)
  },
})
