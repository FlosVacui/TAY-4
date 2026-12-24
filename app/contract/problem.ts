import type { MsgCode, Problem, ReasonCode } from './generated';

/** Сообщение, которое создаёт сам интерфейс: ядро упало, поле защищено. */
export function problem(
  msg: MsgCode,
  reason?: ReasonCode,
  extra: Partial<Problem> = {},
): Problem {
  return { msg, ...(reason && { reason }), args: {}, severity: 'error', ...extra };
}
