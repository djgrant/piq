/**
 * The generator that the piq command runs for a piq.config.ts.
 *
 * Reads the config named by PIQ_CONFIG. Writes its manifest to PIQ_OUTPUT, or
 * the result of the query in PIQ_QUERY if there is one. See spec/README.md.
 */

import { writeFileSync } from "node:fs"
import { createManifest } from "./manifest.js"
import { runQuery } from "./run-query.js"

const { PIQ_CONFIG, PIQ_OUTPUT, PIQ_QUERY } = process.env
if (!PIQ_CONFIG || !PIQ_OUTPUT) {
  console.error("PIQ_CONFIG and PIQ_OUTPUT must be set. The piq command does this.")
  process.exit(1)
}
try {
  const output = PIQ_QUERY
    ? { rows: await runQuery(PIQ_CONFIG, JSON.parse(PIQ_QUERY)) }
    : await createManifest(PIQ_CONFIG)
  writeFileSync(PIQ_OUTPUT, JSON.stringify(output))
} catch (error) {
  console.error(error instanceof Error ? error.message : error)
  process.exit(1)
}
