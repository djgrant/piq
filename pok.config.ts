import { defineConfig } from '@pokit/core';
import { docs, release, update } from 'pok-plugins';
import { releaseOptions } from './commands/lib/release';

export default defineConfig({
  commandsDir: './commands',
  appName: 'piq',
  plugins: [
    release(releaseOptions),
    docs({ name: 'piq-docs' }),
    update({ check: 'pnpm exec pok check' }),
  ],
});
