// Доступ к ядру из интерфейса. Один интерфейс — три реализации:
// Tauri (команды IPC), Electron (WASM в окне и, если собран, N-API в preload),
// браузер (тот же WASM; задел веб-версии Р-3).

export interface Block {
  num: number[];
  den: number[];
}
export interface Spec {
  blocks: Block[];
}

export interface FreqResult {
  n: number;
  /** 5n чисел: ω, L, φ, U, V подряд. */
  data: Float64Array;
  /** Счёт в ядре, мс (меряет ядро или обёртка вокруг вызова). */
  coreMs: number;
  /** Весь вызов из интерфейса, мс (счёт + передача + разбор). */
  totalMs: number;
  /** Способ передачи. */
  variant: string;
}

export interface KeySpec {
  key: string;
  code: string;
  keyCode: number;
  modifiers: number; // CDP: Alt=1, Ctrl=2, Meta=4, Shift=8
  text?: string;
}

export interface WheelSpec {
  x: number;
  y: number;
  deltaY: number;
  modifiers: number;
}

export interface Backend {
  name: string;
  /** Способы передачи точек, первый — основной. */
  variants: string[];
  freq(spec: Spec, n: number, wmin: number, wmax: number, variant?: string): Promise<FreqResult>;
  margins(spec: Spec, n: number, wmin: number, wmax: number): Promise<number[]>;
  diagramSvg(spec: Spec, kind: 'bode' | 'nyquist'): Promise<string>;
  /** Записать SVG и PDF диаграммы в папку вывода; вернуть описание. */
  exportDiagram?(spec: Spec, kind: 'bode' | 'nyquist'): Promise<string>;
  /** Печать: preview — штатный предпросмотр оболочки или свой; system — системный диалог. */
  print?(how: 'preview' | 'system'): Promise<string>;
  /** Отчёт замера (JSON) в файл хоста. */
  report?(name: string, json: string): Promise<void>;
  /** Синтетическая клавиша через CDP (проверка перехвата клавиш). */
  sendKey?(k: KeySpec): Promise<void>;
  /** Синтетическое колесо через CDP (Ctrl+колесо — масштаб страницы). */
  sendWheel?(w: WheelSpec): Promise<void>;
  quit?(): Promise<void>;
  info?(): Promise<Record<string, string>>;
}

export function flatSpec(spec: Spec): Float64Array {
  const a: number[] = [spec.blocks.length];
  for (const b of spec.blocks) {
    a.push(b.num.length, ...b.num, b.den.length, ...b.den);
  }
  return Float64Array.from(a);
}

// ------------------------------------------------------------------ WASM

interface WasmExports {
  memory: WebAssembly.Memory;
  input_ptr(len: number): number;
  build(): number;
  order(): number;
  freq(n: number, wmin: number, wmax: number): number;
  margins(n: number, wmin: number, wmax: number): number;
  diagram_svg(kind: number, n: number, wmin: number, wmax: number): number;
  text_ptr(): number;
  text_len(): number;
}

export class WasmCore {
  ex: WasmExports;
  constructor(ex: WasmExports) {
    this.ex = ex;
  }
  static async load(url: string): Promise<WasmCore> {
    const bytes = await (await fetch(url)).arrayBuffer();
    const { instance } = await WebAssembly.instantiate(bytes, {});
    return new WasmCore(instance.exports as unknown as WasmExports);
  }
  private text(): string {
    const p = this.ex.text_ptr();
    const n = this.ex.text_len();
    return new TextDecoder().decode(new Uint8Array(this.ex.memory.buffer, p, n));
  }
  setSpec(spec: Spec) {
    const flat = flatSpec(spec);
    const p = this.ex.input_ptr(flat.length);
    new Float64Array(this.ex.memory.buffer, p, flat.length).set(flat);
    if (this.ex.build() !== 0) throw new Error(this.text());
  }
  freq(n: number, wmin: number, wmax: number): { data: Float64Array; coreMs: number } {
    const t0 = performance.now();
    const p = this.ex.freq(n, wmin, wmax);
    const t1 = performance.now();
    // копия из памяти модуля: следующий вызов перепишет буфер
    const data = new Float64Array(this.ex.memory.buffer, p, 5 * n).slice();
    return { data, coreMs: t1 - t0 };
  }
  margins(n: number, wmin: number, wmax: number): number[] {
    const p = this.ex.margins(n, wmin, wmax);
    return Array.from(new Float64Array(this.ex.memory.buffer, p, 4));
  }
  svg(kind: number, n: number, wmin: number, wmax: number): string {
    this.ex.diagram_svg(kind, n, wmin, wmax);
    return this.text();
  }
}

// ------------------------------------------------------------------ Tauri

type Invoke = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;

class TauriBackend implements Backend {
  name = 'tauri';
  variants = ['ipc-binary', 'ipc-json'];
  // служебные вызовы замеров — только если оболочка запущена с TAY4_BENCH=1
  report?: (name: string, json: string) => Promise<void>;
  sendKey?: (k: KeySpec) => Promise<void>;
  sendWheel?: (w: WheelSpec) => Promise<void>;
  quit?: () => Promise<void>;
  constructor(
    private invoke: Invoke,
    bench: boolean,
  ) {
    if (bench) {
      this.report = (name, json) => invoke<void>('report', { name, json });
      this.sendKey = (key) => invoke<void>('send_key', { key });
      this.sendWheel = (wheel) => invoke<void>('send_wheel', { wheel });
      this.quit = () => invoke<void>('quit');
    }
  }

  async freq(spec: Spec, n: number, wmin: number, wmax: number, variant = 'ipc-binary'): Promise<FreqResult> {
    const t0 = performance.now();
    if (variant === 'ipc-json') {
      const r = await this.invoke<{ core_us: number; data: number[] }>('freq_json', { spec, n, wmin, wmax });
      const data = Float64Array.from(r.data);
      return { n, data, coreMs: r.core_us / 1000, totalMs: performance.now() - t0, variant };
    }
    const buf = await this.invoke<ArrayBuffer>('freq_bin', { spec, n, wmin, wmax });
    const all = new Float64Array(buf);
    const coreMs = all[0] / 1000;
    const data = all.subarray(1);
    return { n, data, coreMs, totalMs: performance.now() - t0, variant };
  }
  margins(spec: Spec, n: number, wmin: number, wmax: number) {
    return this.invoke<number[]>('margins', { spec, n, wmin, wmax });
  }
  diagramSvg(spec: Spec, kind: 'bode' | 'nyquist') {
    return this.invoke<string>('diagram_svg', { spec, kind });
  }
  exportDiagram(spec: Spec, kind: 'bode' | 'nyquist') {
    return this.invoke<string>('export_diagram', { spec, kind });
  }
  print(how: 'preview' | 'system') {
    return this.invoke<string>('print_ui', { how });
  }
  info() {
    return this.invoke<Record<string, string>>('info');
  }
}

// ------------------------------------------------------------------ Electron

export interface ElectronHost {
  napiAvailable: boolean;
  /** Счёт N-API в главном процессе, точки — копией через IPC. */
  napiFreq(flat: Float64Array, n: number, wmin: number, wmax: number): Promise<{ coreMs: number; data: Float64Array }>;
  print(how: 'preview' | 'system'): Promise<string>;
  exportFiles(kind: string, svg: string): Promise<string>;
  info(): Promise<Record<string, string>>;
  // только в режиме замеров (TAY4_BENCH=1)
  report?(name: string, json: string): Promise<void>;
  sendKey?(k: KeySpec): Promise<void>;
  sendWheel?(w: WheelSpec): Promise<void>;
  quit?(): Promise<void>;
}

class WasmBackend implements Backend {
  name: string;
  variants: string[];
  constructor(
    private core: WasmCore,
    private host: ElectronHost | null,
  ) {
    this.name = host ? 'electron' : 'browser';
    this.variants = host?.napiAvailable ? ['wasm', 'napi'] : ['wasm'];
  }
  async freq(spec: Spec, n: number, wmin: number, wmax: number, variant = 'wasm'): Promise<FreqResult> {
    const t0 = performance.now();
    if (variant === 'napi' && this.host) {
      const r = await this.host.napiFreq(flatSpec(spec), n, wmin, wmax);
      return { n, data: r.data, coreMs: r.coreMs, totalMs: performance.now() - t0, variant };
    }
    this.core.setSpec(spec);
    const r = this.core.freq(n, wmin, wmax);
    return { n, data: r.data, coreMs: r.coreMs, totalMs: performance.now() - t0, variant: 'wasm' };
  }
  async margins(spec: Spec, n: number, wmin: number, wmax: number) {
    this.core.setSpec(spec);
    return this.core.margins(n, wmin, wmax);
  }
  async diagramSvg(spec: Spec, kind: 'bode' | 'nyquist') {
    this.core.setSpec(spec);
    return this.core.svg(kind === 'bode' ? 0 : 1, 2000, 0.01, 100);
  }
  async exportDiagram(spec: Spec, kind: 'bode' | 'nyquist') {
    const svg = await this.diagramSvg(spec, kind);
    if (this.host) return this.host.exportFiles(kind, svg);
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
    a.download = `${kind}.svg`;
    a.click();
    return `${kind}.svg (скачивание браузера)`;
  }
  async print(how: 'preview' | 'system') {
    if (this.host) return this.host.print(how);
    window.print();
    return 'window.print()';
  }
  get report() {
    return this.host?.report;
  }
  get sendKey() {
    return this.host?.sendKey;
  }
  get sendWheel() {
    return this.host?.sendWheel;
  }
  get quit() {
    return this.host?.quit;
  }
  get info() {
    return this.host ? () => this.host!.info() : undefined;
  }
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
    tay4host?: ElectronHost;
  }
}

export async function connect(): Promise<Backend> {
  if (window.__TAURI_INTERNALS__) {
    const { invoke } = await import('@tauri-apps/api/core');
    const bench = await invoke<boolean>('bench_enabled');
    return new TauriBackend(invoke as Invoke, bench);
  }
  const core = await WasmCore.load(new URL('core.wasm', document.baseURI).href);
  return new WasmBackend(core, window.tay4host ?? null);
}
