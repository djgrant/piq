/**
 * The generator that the native CLI runs to load a piq.config.ts.
 *
 * Reads the config named by PIQ_CONFIG and writes its manifest to
 * PIQ_OUTPUT.
 */

import { writeFileSync } from "node:fs"
import { createManifest } from "./manifest.js"

const { PIQ_CONFIG, PIQ_OUTPUT } = process.env
if (!PIQ_CONFIG || !PIQ_OUTPUT) {
  console.error("PIQ_CONFIG and PIQ_OUTPUT must be set. The piq command does this.")
  process.exit(1)
}
writeFileSync(PIQ_OUTPUT, JSON.stringify(await createManifest(PIQ_CONFIG)))
