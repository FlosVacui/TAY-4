import type { Envelope, JobRequest, Priority, Replace, ToCore } from '../contract';

// Record, а не список: новое имя в контракте без строки здесь не соберётся
const PRIORITIES: Record<Priority, true> = { active: true, visible: true, held: true, detached: true };
const REPLACES: Record<Replace, true> = { cancel: true, latest: true, queue: true };
const oneOf = (names: object, v: unknown): boolean => typeof v === 'string' && Object.hasOwn(names, v);
/** Имена мест короткие: `freq.nyquist`. */
const NAME_LIMIT = 200;

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null;
const isId = (v: unknown): v is number => Number.isSafeInteger(v) && (v as number) >= 0;
const isName = (v: unknown): boolean => typeof v === 'string' && v.length <= NAME_LIMIT;

/** Обёртка. Описание разбирает Rust, здесь — только то, что трогает диспетчер. */
const isRequest = (v: unknown): v is Envelope<JobRequest> =>
  isRecord(v) &&
  isRecord(v.meta) &&
  Array.isArray(v.columns) &&
  v.columns.every((c) => c instanceof Float64Array) &&
  Array.isArray(v.blobs) &&
  v.blobs.every((b) => b instanceof Uint8Array);

/**
 * Сообщение окна. Окно могло быть захвачено (arc42, У-5), а исключение в
 * обработчике порта закончило бы процесс, один на все окна. `null` — форма не та.
 */
export function parseToCore(v: unknown): ToCore | null {
  if (!isRecord(v)) return null;
  const good = (): boolean => {
    switch (v.t) {
      case 'start':
        return (
          isId(v.id) &&
          isName(v.place) &&
          (v.part === undefined || isName(v.part)) &&
          oneOf(PRIORITIES, v.priority) &&
          oneOf(REPLACES, v.replace) &&
          isRequest(v.request)
        );
      case 'priority':
        return isId(v.id) && oneOf(PRIORITIES, v.priority);
      case 'cancel':
        return isId(v.id);
      case 'cancelPlace':
        return isName(v.place);
      default:
        return false;
    }
  };
  return good() ? (v as unknown as ToCore) : null;
}

/** Номер задачи, на которую можно ответить отказом. */
export const refusedId = (v: unknown): number | null =>
  isRecord(v) && v.t === 'start' && isId(v.id) ? v.id : null;
