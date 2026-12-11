// Сборка папки app/: интерфейс из spikes/ui/dist, ядро WASM и (если есть) N-API.
// Перед запуском: npm run build в spikes/ui и cargo build ядра (см. README отчёта).
import { cpSync, existsSync, mkdirSync, rmSync, copyFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(dirname(fileURLToPath(import.meta.url)));
const spikes = dirname(here);
const app = join(here, 'app');
rmSync(app, { recursive: true, force: true });
mkdirSync(join(app, 'native'), { recursive: true });
cpSync(join(spikes, 'ui', 'dist'), join(app, 'ui'), { recursive: true });
const wasm = join(spikes, 'target', 'wasm32-unknown-unknown', 'release', 'tay4_ui_wasm.wasm');
if (!existsSync(wasm)) throw new Error(`нет ${wasm}: cargo build --release --target wasm32-unknown-unknown -p tay4-ui-wasm`);
copyFileSync(wasm, join(app, 'ui', 'core.wasm'));
const lib = { win32: 'tay4_ui_napi.dll', linux: 'libtay4_ui_napi.so', darwin: 'libtay4_ui_napi.dylib' }[process.platform];
const napi = join(spikes, 'target', 'release', lib);
if (existsSync(napi)) {
  copyFileSync(napi, join(app, 'native', 'tay4_ui_napi.node'));
  console.log('N-API: есть');
} else console.log('N-API: нет (необязательно)');
console.log('app/ готова');
