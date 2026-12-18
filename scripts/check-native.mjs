/**
 * Stops a platform's package from being packed without its binaries. Runs as
 * the `prepack` script of each package in packages/native/platforms.
 */

import path from "node:path"
import { checkNative } from "./native-platforms.mjs"

checkNative(path.basename(process.cwd()))
