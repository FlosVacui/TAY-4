import type { Envelope, FromCore, JobRequest, Lane, Version } from '../contract';

type WithoutId<T> = T extends unknown ? Omit<T, 'id'> : never;

/** Событие задачи без номера: номер добавляет диспетчер. */
export type EngineEvent = WithoutId<Exclude<FromCore, { t: 'ready' }>>;

/** Счётная часть: N-API, WASM в Worker или подставное ядро. */
export interface Engine {
  version(): Version;
  /** Очередь задачи: решает ядро по запросу. */
  lane(request: Envelope<JobRequest>): Lane;
  start(request: Envelope<JobRequest>, emit: (event: EngineEvent) => void): { cancel(): void };
}
