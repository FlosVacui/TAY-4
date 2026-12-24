// То немногое из среды, что есть и в окне, и в Node, и в Worker. Подключается
// только к слоям без DOM (tsconfig.core.json).
declare class TextEncoder {
  encode(text: string): Uint8Array<ArrayBuffer>;
}
declare class TextDecoder {
  decode(bytes: Uint8Array): string;
}
declare namespace WebAssembly {
  class Module {}
  class Instance {
    constructor(module: Module);
    readonly exports: Record<string, unknown>;
  }
  class Memory {
    readonly buffer: ArrayBuffer;
  }
}
