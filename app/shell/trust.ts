import { ORIGIN } from './bridge';

/** Сообщение пришло от главного кадра нашей страницы. */
export function trusted(frame: { url: string; parent: unknown } | null): boolean {
  // Косая черта обязательна: `app://tay4.example` — чужой узел
  return frame !== null && !frame.parent && frame.url.startsWith(`${ORIGIN}/`);
}

/** Кто прислал сообщение: окно из списка и его главный кадр, иначе — никто. */
export function senderOf<T>(
  event: { sender: { id: number }; senderFrame: { url: string; parent: unknown } | null },
  windows: ReadonlyMap<number, T>,
): T | null {
  return trusted(event.senderFrame) ? (windows.get(event.sender.id) ?? null) : null;
}

/** Окружение служебного процесса: без переменных пользователя (arc42, У-6). */
export function cleanEnv(from: NodeJS.ProcessEnv): Record<string, string> {
  // Без SystemRoot на Windows не работает криптография, без TEMP — rayon и Node
  const keep = ['SystemRoot', 'TEMP', 'TMP', 'TMPDIR', 'LANG'];
  const env: Record<string, string> = { UV_THREADPOOL_SIZE: '4' };
  for (const name of keep) {
    const value = from[name];
    if (value !== undefined) env[name] = value;
  }
  return env;
}
