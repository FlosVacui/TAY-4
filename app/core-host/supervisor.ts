import type { Clock, Problem } from '../contract';
import { problem } from '../contract';

/** Запущенный служебный процесс глазами надзора. */
export interface CoreProcess {
  ping(n: number): void;
  kill(): void;
  on(event: { ready(): void; pong(n: number): void; exit(): void }): void;
}

export interface SupervisorEvents {
  /** Процесс готов: пора раздать окнам порты. */
  ready(process: CoreProcess): void;
  /** Процесса нет. `final` — сам он больше не поднимется. */
  lost(reason: Problem, final: boolean): void;
}

/** Сроки ADR-0003, раздел 6, мс. */
export const LIMITS = {
  start: 30_000,
  ping: 500,
  silence: 5000,
  crashWindow: 60_000,
  crashes: 3,
} as const;

/** Опрос опоздал больше чем на столько — спал сам главный процесс. */
const LATE = 1000;

/**
 * Надзор за служебным процессом: запуск, опрос, перезапуск. Падение ловит опрос,
 * а не событие `exit`: оно приходит через 5–9 секунд.
 */
export class Supervisor {
  readonly #spawn: () => CoreProcess;
  readonly #events: SupervisorEvents;
  readonly #clock: Clock;
  #process: CoreProcess | null = null;
  #ready = false;
  #timer: unknown = null;
  #heard = 0;
  #asked = 0;
  #n = 0;
  #crashes: number[] = [];
  #stopped = true;

  constructor(spawn: () => CoreProcess, events: SupervisorEvents, clock: Clock) {
    this.#spawn = spawn;
    this.#events = events;
    this.#clock = clock;
  }

  /** Запустить. Она же — «Перезапустить расчёт»: счёт падений начинается заново. */
  start(): void {
    this.#stopped = false;
    this.#crashes = [];
    this.#launch();
  }

  /** Остановить при выходе из программы. */
  stop(): void {
    this.#stopped = true;
    this.#drop();
  }

  #launch(): void {
    this.#drop();
    const process = this.#spawn();
    this.#process = process;
    this.#ready = false;
    const current = (run: () => void) => () => {
      if (this.#process === process) run();
    };
    process.on({
      ready: current(() => {
        if (this.#ready) return;
        this.#ready = true;
        this.#clock.clearTimeout(this.#timer);
        this.#heard = this.#clock.now();
        this.#events.ready(process);
        this.#watch();
      }),
      // Номер не важен: ответ с задержкой — тоже ответ, молчит только мёртвый
      pong: current(() => {
        this.#heard = this.#clock.now();
      }),
      exit: current(() => this.#crashed()),
    });
    this.#timer = this.#clock.setTimeout(
      current(() => this.#refuse(problem('MSG-064', 'startTimeout'))),
      LIMITS.start,
    );
  }

  #watch(): void {
    this.#asked = this.#clock.now();
    this.#n += 1;
    this.#process?.ping(this.#n);
    this.#timer = this.#clock.setTimeout(() => {
      const now = this.#clock.now();
      const late = now - this.#asked - LIMITS.ping;
      // Сон, диск, антивирус: ответ мог прийти, но мы его ещё не прочли.
      if (late > LATE) this.#heard += late;
      if (now - this.#heard >= LIMITS.silence) this.#crashed();
      else this.#watch();
    }, LIMITS.ping);
  }

  #crashed(): void {
    // Не дошёл до готовности — перезапуск не поможет.
    if (!this.#ready) return this.#refuse(problem('MSG-064', 'coreStopped'));
    const now = this.#clock.now();
    this.#crashes = [...this.#crashes.filter((at) => now - at < LIMITS.crashWindow), now];
    if (this.#crashes.length >= LIMITS.crashes) {
      return this.#refuse(problem('MSG-063', 'coreDisabled'));
    }
    this.#drop();
    this.#events.lost(problem('MSG-063', 'coreStopped'), false);
    if (!this.#stopped) this.#launch();
  }

  #refuse(reason: Problem): void {
    this.#stopped = true;
    this.#drop();
    this.#events.lost(reason, true);
  }

  #drop(): void {
    this.#clock.clearTimeout(this.#timer);
    const process = this.#process;
    this.#process = null;
    process?.kill();
  }
}
