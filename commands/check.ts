import { defineCommand } from "@pokit/core";

export const command = defineCommand({
  label: "Run workspace type checks",
  run: async (r) => {
    await r.exec("pnpm run typecheck");
  },
});
