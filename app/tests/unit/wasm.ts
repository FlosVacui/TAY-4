import { readFileSync } from 'node:fs';
import { WasmCore } from '../../contract';

/** То же ядро, что в окне: contract/tay4.wasm. Другой файл — TAY4_WASM. */
export function loadWasm(path?: string): WasmCore {
  const file = path ?? new URL('../../contract/tay4.wasm', import.meta.url);
  return new WasmCore(new WebAssembly.Module(readFileSync(file)));
}
