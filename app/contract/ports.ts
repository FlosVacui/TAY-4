import type { FromCore } from './generated';

/** Часы: передаются снаружи, поэтому сроки проверяются без ожидания. */
export interface Clock {
  /** Миллисекунды от любого начала. */
  now(): number;
  setTimeout(run: () => void, ms: number): unknown;
  clearTimeout(timer: unknown): void;
}

/** Порт: у Electron, Worker и `MessageChannel` свои, здесь — общее. */
export interface PortLike<Out, In> {
  post(message: Out): void;
  /** Получатель один; сообщения до его назначения не теряются. */
  listen(receive: (message: In) => void): void;
  /** Другая сторона закрыла порт или исчезла. */
  onClose(run: () => void): void;
  close(): void;
}

/**
 * Долгой задаче `id` не досталось места: оно одно на все окна. `by` — чья задача его держит:
 * номер задачи этого же окна, ноль — другое окно, `null` — место получено. Говорит
 * диспетчер: порядок очереди знает только он, самому ядру это неизвестно.
 */
export interface Waits {
  t: 'waits';
  id: number;
  by: number | null;
}

/** Всё, что приходит окну: ответы ядра и слова диспетчера. */
export type ToWindow = FromCore | Waits;
