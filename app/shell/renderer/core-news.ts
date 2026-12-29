import type { CoreClient } from '../../contract';
import type { CoreState } from '../../session';
import type { AppView } from '../../view';

/**
 * Новость о ядре — задачам и виду. Порядок важен: вид по слову «готово» сразу
 * спрашивает ядро, поэтому прежний отказ снимается раньше.
 */
export function follow(state: CoreState, client: CoreClient, view: AppView): void {
  if (state.t === 'lost') {
    // MSG-063 «остановился» — его уже поднимают; прочее — до «Перезапустить расчёт»
    const { msg, reason } = state.problem;
    client.lose(state.problem, msg !== 'MSG-063' || reason !== 'coreStopped');
  } else client.expect();
  view.setCore(state);
}
