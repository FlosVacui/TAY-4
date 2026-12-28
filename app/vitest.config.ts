import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [svelte()],
  test: {
    // Настоящее ядро на занятой машине: срок ловит зависание, а не медленность
    testTimeout: 30_000,
    include: ['tests/unit/**/*.test.ts', 'tests/native/**/*.test.ts'],
    // Больше четырёх потоков сборка и тесты не занимают (docs/PROCESS.md).
    maxWorkers: 4,
  },
});
