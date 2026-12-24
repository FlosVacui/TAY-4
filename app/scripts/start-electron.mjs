// npm start: проверить сборку и запустить программу.
import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { APP, requireShell } from './shell-ready.mjs';

try {
  requireShell();
} catch (error) {
  console.error(error.message);
  process.exit(1);
}
const electron = process.env.TAY4_ELECTRON ?? createRequire(import.meta.url)('electron');
const { status } = spawnSync(electron, [APP, ...process.argv.slice(2)], { stdio: 'inherit' });
process.exit(status ?? 1);
