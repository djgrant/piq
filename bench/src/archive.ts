import { readdir } from "node:fs/promises"

/**
 * Reports whether a generated archive exists and has all of its files.
 *
 * The system can delete old files from the temporary directory and keep the
 * directories they were in, so it is not enough that the archive exists.
 */
export async function isComplete(dir: string, files: number): Promise<boolean> {
  try {
    const entries = await readdir(dir, { recursive: true, withFileTypes: true })
    return entries.filter((entry) => entry.isFile()).length === files
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === "ENOENT") return false
    throw error
  }
}
