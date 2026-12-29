// Раскладка А2 (3.2 и 3.4, «Правила А2»): что из колонок видно и где стоит соседнее исследование.
import type { Settings } from '../session';
import { COLUMN } from '../session';
import type { LayoutModel } from './models';
import type { TabId } from './studies';

/** Меньше этого правая колонка открывается поверх поля, а A остаётся внизу (3.4). */
export const TIGHT = { width: 960, height: 495 } as const;
/** С этой ширины колонки по умолчанию шире (3.4: 94 и 356, 110 и 420). */
const WIDE = 1600;
/** Свёрнутая левая колонка: одни значки. */
const ICONS = 52;
/** Диаграмма не уже (3.2, раздел 2.1). */
const PLOT_MIN = 480;
/** Рядом — с этой ширины поля, ниже — с этой высоты окна: иначе диаграмме меньше 200 точек. */
export const PAIR = { beside: 1000, below: 640 } as const;

const clamp = (value: number, min: number, max: number): number => Math.min(Math.max(value, min), max);

/** Состояние этого окна. Сами колонки и ширины — в настройках программы. */
export class Layout {
  /** Размер окна сообщает корневой компонент; `null` — прежний вид раскладки не знает. */
  #size: { width: number; height: number } | null = null;
  /** Правая колонка раскрыта поверх поля. */
  #over = false;
  /** Сосед, которого выбрали. В малом окне он не виден, но не забыт. */
  #neighbour: TabId | null = null;
  /** Его откроет команда без имени исследования. */
  last: TabId = 'process';
  presentation = false;

  get sized(): boolean {
    return this.#size !== null;
  }

  /** Окно тесное или показ: колонки свёрнуты, какими бы ни были настройки. */
  get folded(): boolean {
    const { width, height } = this.#size ?? { width: Infinity, height: Infinity };
    return this.presentation || width < TIGHT.width || height < TIGHT.height;
  }

  resize(width: number, height: number): void {
    const before = this.folded;
    this.#size = { width, height };
    if (before && !this.folded) this.#over = false;
  }

  present(on: boolean): void {
    this.presentation = on;
    this.#over = false;
  }

  /** Раскрыть или убрать колонку поверх поля. */
  cover(on: boolean): void {
    this.#over = on;
  }

  get neighbour(): TabId | null {
    return this.#neighbour;
  }

  set neighbour(id: TabId | null) {
    this.#neighbour = id;
    if (id) this.last = id;
  }

  reset(): void {
    this.present(false);
    this.neighbour = null;
  }

  model(settings: Settings): Omit<LayoutModel, 'focused' | 'resize'> {
    const { width, height } = this.#size ?? { width: 1280, height: 640 };
    const { folded } = this;
    const wide = width >= WIDE;
    const small = folded || settings.leftColumn === 'icons';
    const left = this.presentation ? 'hidden' : small ? 'icons' : 'full';
    const full = settings.leftWidth || (wide ? 110 : COLUMN.left.min);
    const leftWidth = { hidden: 0, icons: ICONS, full }[left];
    const right = !folded && settings.rightColumn === 'open' ? 'open' : this.#over ? 'overlay' : 'closed';
    const { min } = COLUMN.right;
    const max = clamp(width - leftWidth - PLOT_MIN, min, COLUMN.right.max);
    const rightWidth = clamp(settings.rightWidth || (wide ? 420 : 356), min, max);
    const field = width - leftWidth - (right === 'open' ? rightWidth : 0);
    const pairAt = field >= PAIR.beside ? 'beside' : height >= PAIR.below ? 'below' : null;
    return {
      left,
      right,
      leftWidth,
      rightWidth,
      limits: { left: COLUMN.left, right: { min, max } },
      pair: pairAt && this.#neighbour,
      pairAt,
      presentation: this.presentation,
    };
  }
}
