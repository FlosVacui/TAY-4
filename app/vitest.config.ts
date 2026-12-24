import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [svelte()],
  test: {
    include: ['tests/unit/**/*.test.ts', 'tests/native/**/*.test.ts'],
    // Больше четырёх потоков сборка и тесты не занимают (docs/PROCESS.md).
    maxWorkers: 4,
  },
});
