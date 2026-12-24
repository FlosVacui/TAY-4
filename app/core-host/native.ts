import type { Envelope, JobRequest, Lane, SyncReply, SyncRequest, Version } from '../contract';
import { envelope } from '../contract';
import type { Engine, EngineEvent } from './engine';

/** Сообщение модуля N-API: описание — JSON (crates/node/src/lib.rs). */
export interface NativeMessage {
  meta: string;
  columns: Float64Array[];
  blobs: Uint8Array[];
}

/** Модуль `tay4_node.node`. */
export interface NativeModule {
  version(): Version;
  sync(request: NativeMessage): string;
  start(
    request: NativeMessage,
    flag: { cancel(): void },
    onEvent: (event: NativeMessage) => void,
  ): Promise<void>;
  CancelFlag: new () => { cancel(): void };
  /** Только в сборке `probe`: проверочные задачи. */
  startProbe?(
    kind: string,
    ms: number,
    flag: { cancel(): void },
    onEvent: (event: NativeMessage) => void,
  ): Promise<void>;
}

export const toNative = (message: Envelope<unknown>): NativeMessage => ({
  meta: JSON.stringify(message.meta),
  columns: message.columns,
  blobs: message.blobs,
});

/** Разложить событие N-API: столбцы ложатся в обёртку той части, что пришла. */
export function fromNative(raw: NativeMessage): { event: EngineEvent; panicAt?: string } {
  const { panicAt, ...meta } = JSON.parse(raw.meta) as Record<string, unknown> & {
    panicAt?: string;
  };
  for (const part of ['frame', 'part', 'result']) {
    if (meta[part]) meta[part] = envelope(meta[part], raw.columns, raw.blobs);
  }
  const event = meta as unknown as EngineEvent;
  return panicAt === undefined ? { event } : { event, panicAt };
}

/** Ядро N-API. `log` получает место паники: файл и строку исходника. */
export function nativeEngine(module: NativeModule, log: (panicAt: string) => void): Engine {
  return {
    version: () => module.version(),
    lane(request: Envelope<JobRequest>): Lane {
      const ask: SyncRequest = { kind: 'lane', request: request.meta };
      const reply = JSON.parse(module.sync(toNative(envelope(ask)))) as SyncReply;
      return reply.kind === 'lane' ? reply.lane : 'fast';
    },
    start(request, emit) {
      const flag = new module.CancelFlag();
      void module.start(toNative(request), flag, (raw) => {
        const { event, panicAt } = fromNative(raw);
        if (panicAt !== undefined) log(panicAt);
        emit(event);
      });
      return flag;
    },
  };
}
