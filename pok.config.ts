import { defineConfig } from '@pokit/core';
import { docs, release } from 'pok-plugins';
import { platforms } from './scripts/native-platforms.mjs';

export default defineConfig({
  commandsDir: './commands',
  appName: 'piq',
  plugins: [
    release({
      // `pok changeset` records changes and `pok version` consumes them.
      // Lockstep comes from the `fixed` group in .changeset/config.json.
      // Versions are `rc` prereleases until `pnpm exec changeset pre exit`.
      changesets: true,
      // The packages share the root build script (it also runs the ESM smoke
      // test); the plugin runs the deduplicated command once.
      packages: [
        { file: 'packages/piqit/package.json', build: 'pnpm run build' },
        { file: 'packages/native/package.json', build: 'pnpm run build' },
        { file: 'packages/resolvers/package.json', build: 'pnpm run build' },
        { file: 'packages/cli/package.json', build: 'pnpm run build' },
        // Last, so that the binaries CI tested replace the local build
        ...platforms.map((platform) => ({
          file: `packages/native/platforms/${platform}/package.json`,
          build: 'node scripts/fetch-native.mjs',
        })),
      ],
    }),
    docs({ name: 'piq-docs' }),
  ],
});
