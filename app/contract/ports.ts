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
