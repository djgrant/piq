import { defineConfig } from '@pokit/core';
import { docs, release } from 'pok-plugins';
import { platforms } from './commands/lib/native';

export default defineConfig({
  commandsDir: './commands',
  appName: 'piq',
  plugins: [
    release({
      // `pok changeset` records changes and `pok version` consumes them.
      // Lockstep comes from the `fixed` group in .changeset/config.json.
      // Versions are `rc` prereleases until `pnpm exec changeset pre exit`.
      changesets: true,
      // `pok build` builds all of these, and the plugin runs it once
      packages: [
        { file: 'sdks/typescript/piqit/package.json', build: 'pnpm exec pok build' },
        { file: 'sdks/typescript/native/package.json', build: 'pnpm exec pok build' },
        { file: 'sdks/typescript/resolvers/package.json', build: 'pnpm exec pok build' },
        // Last, so that the binaries CI tested replace the local build.
        // `pok cli release` publishes the command, once these are out
        ...platforms.map((platform) => ({
          file: `sdks/typescript/native/platforms/${platform}/package.json`,
          build: 'pnpm exec pok native fetch',
        })),
      ],
    }),
    docs({ name: 'piq-docs' }),
  ],
});
