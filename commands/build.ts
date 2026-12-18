import { defineCommand } from "@pokit/core";

export const command = defineCommand({
  label: "Build workspace packages",
  run: async (r) => {
    await r.exec("pnpm run build");
  },
});
