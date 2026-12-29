// Сборка ядра для приложения: WASM и модуль N-API.
//   node scripts/build-core.mjs wasm           → contract/tay4.wasm (лежит в git)
//   node scripts/build-core.mjs native         → native/tay4_node.node
//   node scripts/build-core.mjs native --probe → то же с проверочными задачами
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const app = dirname(dirname(fileURLToPath(import.meta.url)));
const root = dirname(app);
const [what, ...flags] = process.argv.slice(2);
// Относительную папку cargo отсчитывает от корня репозитория, откуда запущен, а
// не от app: иначе готовый модуль искали бы не там
const target = resolve(root, process.env.CARGO_TARGET_DIR ?? 'target');
// Места паник хранят путь исходника. Модуль лежит в открытом репозитории,
// поэтому домашняя папка сборщика из него убирается.
const cargoHome = process.env.CARGO_HOME ?? join(homedir(), '.cargo');
const flagsForRust = [`${cargoHome}=cargo`, `${root}=.`].flatMap((map) => [
  '--remap-path-prefix',
  map,
]);
const env = { ...process.env, CARGO_TARGET_DIR: target, CARGO_ENCODED_RUSTFLAGS: flagsForRust.join('\x1f') };
const cargo = (...args) => {
  execFileSync('cargo', ['build', '--locked', '-j', '4', ...args], { cwd: root, env, stdio: 'inherit' });
};

if (what === 'wasm') {
  const triple = 'wasm32-unknown-unknown';
  cargo('-p', 'tay4-wasm', '--profile', 'wasm', '--target', triple);
  const to = flags[0] ?? join(app, 'contract', 'tay4.wasm');
  copyFileSync(join(target, triple, 'wasm', 'tay4_wasm.wasm'), to);
} else if (what === 'native') {
  const probe = flags.includes('--probe') ? ['--features', 'probe'] : [];
  cargo('-p', 'tay4-node', '--release', ...probe);
  const names = { win32: 'tay4_node.dll', darwin: 'libtay4_node.dylib' };
  const library = names[process.platform] ?? 'libtay4_node.so';
  mkdirSync(join(app, 'native'), { recursive: true });
  copyFileSync(join(target, 'release', library), join(app, 'native', 'tay4_node.node'));
} else {
  throw new Error('node scripts/build-core.mjs wasm | native [--probe]');
}
