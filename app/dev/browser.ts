import type { Clock } from '../contract';
import { WasmCore } from '../contract';
import wasmUrl from '../contract/tay4.wasm?url';

export const browserClock: Clock = {
  now: () => performance.now(),
  setTimeout: (run, ms) => window.setTimeout(run, ms),
  clearTimeout: (timer) => window.clearTimeout(timer as number | undefined),
};

/** Быстрые функции ядра: тот же WASM, что в программе. */
export async function loadCore(url: string = wasmUrl): Promise<WasmCore> {
  return new WasmCore(await WebAssembly.compileStreaming(fetch(url)));
}
