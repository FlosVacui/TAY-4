// npm run build: окно, процессы и мост. Собирается рядом и подменяет dist в
// конце: сбой сборки прежнюю программу не трогает.
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { buildUnderLock } from './dist-lock.mjs';
import { APP } from './shell-ready.mjs';

try {
  buildUnderLock((next) => {
    const vite = join(dirname(createRequire(import.meta.url).resolve('vite/package.json')), 'bin', 'vite.js');
    for (const mode of ['production', 'main', 'preload']) {
      execFileSync(process.execPath, [vite, 'build', '--config', 'vite.shell.ts', '--mode', mode], {
        cwd: APP,
        env: { ...process.env, TAY4_DIST: next },
        stdio: 'inherit',
      });
    }
  });
} catch (error) {
  console.error(error.message);
  process.exit(1);
}
