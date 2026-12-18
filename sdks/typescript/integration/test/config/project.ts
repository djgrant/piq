import { mkdir, mkdtemp, realpath, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"

/** Projects are created outside the repo, so their imports need full paths. */
export const packages = path.resolve(import.meta.dir, "../../..").replaceAll(path.sep, "/")

/** Creates a project from file contents by path, and deletes it after use. */
export async function createProject(files: Record<string, string>) {
  const dir = await realpath(await mkdtemp(path.join(tmpdir(), "piq-project-")))
  for (const [name, text] of Object.entries(files)) {
    const file = path.join(dir, name)
    await mkdir(path.dirname(file), { recursive: true })
    await writeFile(file, text)
  }
  return {
    dir,
    config: path.join(dir, "piq.config.ts"),
    [Symbol.asyncDispose]: () => rm(dir, { recursive: true, force: true }),
  }
}
