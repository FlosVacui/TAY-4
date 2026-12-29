// Строка уведомлений в А2 одна (R-3.6-13). Что в ней сейчас, решает этот класс, а не вид.
import type { Clock } from '../contract';
import type { NoticeLine, NoticeModel } from './models';
import { Store } from './store';

/** Сколько видно новое. То же число — в `tokens.json`, `notice.timeout`. */
export const NOTICE_TIME = 8000;

export const WEIGHT: Record<NoticeModel['kind'], number> = { ok: 0, info: 1, warn: 2, error: 3 };

/** Само не уходит: предупреждение, ошибка и всё, что с кнопками. */
const stays = ({ kind, actions }: NoticeModel) => WEIGHT[kind] >= WEIGHT.warn || actions.length > 0;

/**
 * Новое видно свои 8 секунд, потом — самое важное из незакрытых, среди равных — последнее.
 * Ошибка за другими сообщениями дольше этих 8 секунд не прячется: пришло ещё одно — срок
 * идёт прежний. Наведение, фокус и открытый диалог останавливают время.
 */
export class Line {
  readonly #clock: Clock;
  readonly #holds = new Set<string>();
  #log: readonly NoticeModel[] = [];
  /** Номер нового, пока оно видно свои секунды. */
  #fresh: number | null = null;
  #left = 0;
  #since = 0;
  #timer: unknown = null;
  readonly model: Store<NoticeLine>;

  constructor(clock: Clock) {
    this.#clock = clock;
    this.model = new Store<NoticeLine>({ notice: null, others: 0, hold: (by, on) => this.hold(by, on) });
  }

  /** Список незакрытых изменился. `fresh` — номер пришедшего. */
  follow(log: readonly NoticeModel[], fresh?: number): void {
    const own = log.find(({ id }) => id === fresh);
    // Ошибка уже ждёт за другим сообщением: ещё одно срока не продлевает
    const covered = this.#fresh !== null && this.#shown?.kind !== 'error' && this.#main?.kind === 'error';
    this.#log = log;
    if (own) {
      this.#pause();
      if (!covered) this.#left = NOTICE_TIME;
      this.#fresh = own.id;
    } else if (!log.some(({ id }) => id === this.#fresh)) this.#fresh = null;
    this.#settle();
  }

  /** Убрали с экрана: показать следующее. */
  leave(id: number): void {
    if (this.#fresh === id) this.#fresh = null;
    this.#settle();
  }

  hold(by: string, on: boolean): void {
    if (on) this.#holds.add(by);
    else this.#holds.delete(by);
    this.#settle();
  }

  dispose(): void {
    this.#pause();
  }

  /** Самое важное из тех, что сами не уходят. */
  get #main(): NoticeModel | null {
    return this.#log.filter(stays).reduce<NoticeModel | null>(
      (best, own) => (best && WEIGHT[best.kind] > WEIGHT[own.kind] ? best : own),
      null,
    );
  }

  get #shown(): NoticeModel | null {
    return this.#log.find(({ id }) => id === this.#fresh) ?? this.#main;
  }

  #pause(): void {
    if (this.#timer === null) return;
    this.#clock.clearTimeout(this.#timer);
    this.#timer = null;
    this.#left -= this.#clock.now() - this.#since;
  }

  #settle(): void {
    const notice = this.#shown;
    // Строка исчезла: «указатель ушёл» от неё уже не придёт
    if (!notice) for (const by of ['pointer', 'focus']) this.#holds.delete(by);
    if (this.#fresh === null || this.#holds.size > 0) this.#pause();
    else if (this.#timer === null) {
      this.#since = this.#clock.now();
      this.#timer = this.#clock.setTimeout(() => {
        this.#timer = null;
        this.#fresh = null;
        this.#settle();
      }, Math.max(0, this.#left));
    }
    const others = this.#log.length - (notice ? 1 : 0);
    const { value } = this.model;
    if (value.notice !== notice || value.others !== others) this.model.set({ ...value, notice, others });
  }
}
