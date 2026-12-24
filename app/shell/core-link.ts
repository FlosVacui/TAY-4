import type { UtilityProcess } from 'electron';
import { MessageChannelMain, utilityProcess } from 'electron';
import type { ControlIn, ControlOut, CoreProcess } from '../core-host';
import type { Journal } from './journal';
import { cleanEnv } from './trust';

/** Служебный процесс `tay4-core` глазами надзора. */
export class CoreLink implements CoreProcess {
  readonly #child: UtilityProcess;

  constructor(script: string, module: string, journal: Journal) {
    this.#child = utilityProcess.fork(script, [module], {
      serviceName: 'tay4-core',
      env: cleanEnv(process.env),
      stdio: 'ignore',
    });
    this.#child.on('message', (message: ControlOut) => {
      if (message.t === 'panic') journal.write({ e: 'panic', at: message.at });
    });
  }

  ping(n: number): void {
    const message: ControlIn = { t: 'ping', n };
    this.#child.postMessage(message);
  }

  kill(): void {
    this.#child.kill();
  }

  on(events: Parameters<CoreProcess['on']>[0]): void {
    this.#child.on('message', (message: ControlOut) => {
      if (message.t === 'ready') events.ready();
      else if (message.t === 'pong') events.pong(message.n);
    });
    this.#child.on('exit', () => events.exit());
  }

  /** Порт к ядру для окна; второй конец ушёл процессу. */
  openPort(): Electron.MessagePortMain {
    const { port1, port2 } = new MessageChannelMain();
    const message: ControlIn = { t: 'port' };
    this.#child.postMessage(message, [port1]);
    return port2;
  }
}
