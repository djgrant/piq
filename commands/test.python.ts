import { mkdtempSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import { defineCommand, type Runner } from "@pokit/core"
import { buildPython, wheelDir, wheelIn } from "./build.python"
import { commandFile, root } from "./lib/native"

export async function pythonTests(r: Runner) {
  await r.run(buildPython)
  await r.exec(["cargo", "build", "--locked", "-p", "piq-cli"])
  const dir = mkdtempSync(path.join(tmpdir(), "piq-python-"))
  try {
    const python = path.join(dir, process.platform === "win32" ? "Scripts/python.exe" : "bin/python")
    const install = ["uv", "pip", "install", "--python", python]
    await r.exec(["uv", "venv", "--python", process.env.UV_PYTHON ?? "3.11", dir])
    await r.exec([...install, "--no-deps", wheelIn(wheelDir)])
    const tests = ["-I", "-m", "unittest", "discover", "-s", "sdks/python/tests"]
    await r.exec([python, ...tests, "-p", "test_spec.py"])
    await r.exec([...install, "mypy", "pydantic"])
    await r.exec([python, ...tests], {
      env: { PIQ_BIN: path.join(root, "target/debug", commandFile) },
    })
    await r.exec([python, "-I", "-m", "mypy", "--strict", "--cache-dir", path.join(dir, "mypy"), "sdks/python/tests/typing_api.py"])
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

export const command = defineCommand({
  label: "Build and test the installed Python wheel and CLI",
  run: pythonTests,
})
