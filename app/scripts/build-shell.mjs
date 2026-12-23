// npm run build: окно, процессы и мост. Собирается рядом, в dist.new, и
// подменяет dist в конце: сбой сборки прежнюю программу не трогает.
import { execFileSync } from 'node:child_process';
import { existsSync, renameSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { APP, testsRunning } from './shell-ready.mjs';

if (testsRunning() !== null) {
  console.error('Сборка отложена: идут тесты Electron, dist занят');
  process.exit(1);
}
const [now, next] = [join(APP, 'dist'), join(APP, 'dist.new')];
const vite = join(dirname(createRequire(import.meta.url).resolve('vite/package.json')), 'bin', 'vite.js');
rmSync(next, { recursive: true, force: true });
const env = { ...process.env, TAY4_DIST: next };
try {
  for (const mode of ['production', 'main', 'preload']) {
    execFileSync(process.execPath, [vite, 'build', '--config', 'vite.shell.ts', '--mode', mode], {
      cwd: APP, env, stdio: 'inherit',
    });
  }
} catch (error) {
  rmSync(next, { recursive: true, force: true });
  process.exit(error.status || 1);
}
// Рядом лежит dist/dev витрины: она переезжает вместе со всем
if (existsSync(join(now, 'dev'))) renameSync(join(now, 'dev'), join(next, 'dev'));
rmSync(now, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
renameSync(next, now);
