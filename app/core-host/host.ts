import type { Clock, FromCore, PortLike, ToCore } from '../contract';
import { Dispatcher } from './dispatcher';
import type { Engine } from './engine';

/** Главный процесс → служебный. Порт окна приходит рядом с `port`. */
export type ControlIn = { t: 'ping'; n: number } | { t: 'port' };
/** Служебный процесс → главный. */
export type ControlOut =
  | { t: 'ready' }
  | { t: 'pong'; n: number }
  /** Место паники — для журнала. */
  | { t: 'panic'; at: string };

export interface HostControl {
  post(message: ControlOut): void;
  listen(receive: (message: ControlIn, port?: PortLike<FromCore, ToCore>) => void): void;
}

/**
 * Работа служебного процесса: порты окон — диспетчеру, на опрос — ответ.
 * `exit` завершает процесс, когда ядро не слушает отмену.
 */
export function serve(control: HostControl, engine: Engine, clock: Clock, exit: () => void): void {
  const dispatcher = new Dispatcher(engine, clock, exit);
  control.listen((message, port) => {
    if (message.t === 'ping') control.post({ t: 'pong', n: message.n });
    else if (port) dispatcher.connect(port);
  });
  control.post({ t: 'ready' });
}
