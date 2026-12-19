import type { ReleaseOptions } from "pok-plugins"
import { platforms } from "./native"

/** What `pok version` and `pok publish` release. */
export const releaseOptions: ReleaseOptions = {
  // `pok changeset` records changes and `pok version` consumes them.
  // Lockstep comes from the `fixed` group in .changeset/config.json.
  changesets: true,
  packages: [
    { file: "sdks/typescript/package.json", build: "pnpm exec pok build" },
    // Last, so that the binaries CI tested replace the local build
    ...platforms.map((platform) => ({
      file: `sdks/typescript/platforms/${platform}/package.json`,
      build: "pnpm exec pok native fetch",
    })),
  ],
}
