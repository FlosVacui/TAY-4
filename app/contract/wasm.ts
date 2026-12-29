import { pack, unpack } from './envelope';
import { envelope } from './envelope';
import type {
  Envelope,
  JobRequest,
  Problem,
  StudyResult,
  SyncReply,
  SyncRequest,
  Version,
} from './generated';
import { problem } from './problem';

/** Ответ на запрос с той же меткой. */
export type ReplyOf<K extends SyncRequest['kind']> = Extract<SyncReply, { kind: K }>;

/** Быстрые функции ядра: отвечают сразу. */
export interface SyncCore {
  /** Ответ или причина отказа — `Problem`. */
  ask<R extends SyncRequest>(
    request: R,
    columns?: Float64Array[],
    blobs?: Uint8Array[],
  ): { ok: true; reply: ReplyOf<R['kind']> } | { ok: false; problem: Problem };
}

/** Завершающее событие `run` в WASM. */
export type RunEnd =
  | { t: 'done'; result: StudyResult }
  | { t: 'cancelled'; result: StudyResult | null }
  | { t: 'failed'; problem: Problem; result: StudyResult | null };

interface Exports {
  memory: WebAssembly.Memory;
  request(length: number): number;
  reply(): number;
  reply_len(): number;
  sync(): void;
  run(): void;
  version(): void;
}

/**
 * Ядро в WASM (ADR-0003, раздел 1). После ловушки экземпляр не используется:
 * создаётся новый, вызов повторяется один раз.
 */
export class WasmCore implements SyncCore {
  readonly #module: WebAssembly.Module;
  #exports: Exports;
  /** Сколько раз экземпляр пришлось пересоздать: для журнала. */
  traps = 0;

  constructor(module: WebAssembly.Module) {
    this.#module = module;
    this.#exports = this.#create();
  }

  #create(): Exports {
    return new WebAssembly.Instance(this.#module).exports as unknown as Exports;
  }

  #once<A>(entry: 'sync' | 'run' | 'version', input: Uint8Array): Envelope<A> {
    const x = this.#exports;
    const at = x.request(input.length);
    new Uint8Array(x.memory.buffer, at, input.length).set(input);
    x[entry]();
    return unpack<A>(new Uint8Array(x.memory.buffer, x.reply(), x.reply_len()));
  }

  #call<A>(entry: 'sync' | 'run' | 'version', input: Uint8Array): Envelope<A> | null {
    for (let attempt = 0; attempt < 2; attempt += 1) {
      try {
        return this.#once<A>(entry, input);
      } catch {
        this.traps += 1;
        this.#exports = this.#create();
      }
    }
    return null;
  }

  ask<R extends SyncRequest>(request: R, columns: Float64Array[] = [], blobs: Uint8Array[] = []) {
    const answer = this.#call<SyncReply>('sync', pack(envelope<SyncRequest>(request, columns, blobs)));
    const reply = answer?.meta;
    if (!reply) return { ok: false as const, problem: problem('MSG-067') };
    if (reply.kind === 'refused') return { ok: false as const, problem: reply.problem };
    return { ok: true as const, reply: reply as ReplyOf<R['kind']> };
  }

  /** Долгий счёт без кусков: контрактные тесты и веб-версия. */
  run(request: Envelope<JobRequest>): Envelope<RunEnd> {
    const failed = envelope<RunEnd>({ t: 'failed', problem: problem('MSG-067'), result: null });
    return this.#call<RunEnd>('run', pack(request)) ?? failed;
  }

  version(): Version {
    return this.#call<Version>('version', new Uint8Array())?.meta ?? { hash: '', core: '' };
  }
}
