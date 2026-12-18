import { expect, test } from "bun:test"

test("the main entry point does not need Node.js", async () => {
  const build = await Bun.build({
    entrypoints: [Bun.resolveSync("piqit", import.meta.dir)],
    target: "browser",
    // Keeps the imports of Node.js modules, so that this can find them
    external: ["node:*"],
  })
  expect(build.success).toBe(true)
  expect(await build.outputs[0]!.text()).not.toContain("node:")
})
