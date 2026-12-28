import type { Mark } from '../contract';

/** Отметка поля: сколько её полей нужно прореживанию. */
interface OnField {
  mark: Mark;
  /** Номер кривой в легенде. */
  series: number;
  /** Номер отметки в её диаграмме. */
  point: number;
  x: number;
  y: number;
}

/** Частот сетки, которым ищется подпись, — не больше. На поле 1280×640 входит около двадцати. */
const NAMED = 50;
/** Отметок сетки на всех кривых, пока у частоты ищется место и на запасных кривых. */
const SPARE = 100;

/** Поле не шире: столько принимает и ядро. */
const SIDE = 20_001;

/** Наименьший шаг ряда 1, 2, 5, 10…, при котором остаётся не больше `NAMED` из `count`. */
function strideOf(count: number): number {
  for (let ten = 1; ; ten *= 10) {
    for (const step of [ten, 2 * ten, 5 * ten]) if (count <= NAMED * step) return step;
  }
}

/**
 * Частая сетка частот. Место подписи ищется только каждой второй, пятой,
 * десятой… частоте: сетка бывает в 10 000 отметок (FR-INP-018), а время растёт
 * с их числом. Отсчёт — от начала сетки, поэтому сдвиг поля подписи не меняет.
 * Когда отметок много, и ищется она у одной кривой, первой по порядку. Из отметок
 * частой сетки, попавших у кривой в одну точку экрана, рисуется одна.
 *
 * `first` — номер первой отметки сетки в диаграмме этой кривой.
 */
export function thin<M extends OnField>(marks: M[], first: (series: number) => number) {
  const counts = new Map<number, number>();
  for (const { mark, series } of marks) {
    if (mark.kind === 'frequency') counts.set(series, (counts.get(series) ?? 0) + 1);
  }
  const stride = strideOf(Math.max(0, ...counts.values()));
  const total = [...counts.values()].reduce((n, count) => n + count, 0);
  if (stride === 1 && total <= SPARE) return { drawn: marks, named: marks, left: 0 };

  const starts = new Map([...counts.keys()].map((series) => [series, first(series)]));
  const values = new Set<number>();
  const valueOf = ({ mark }: M) => mark.value?.value.n ?? NaN;
  const chosen = new Set(
    marks.filter((m) => {
      if (m.mark.kind !== 'frequency') return true;
      if ((m.point - (starts.get(m.series) ?? 0)) % stride !== 0 || values.has(valueOf(m))) return false;
      values.add(valueOf(m));
      return true;
    }),
  );
  const named = [...chosen];
  // Подписанная отметка остаётся на месте, соседи по точке экрана уступают ей
  const taken = new Set<number>();
  const spot = ({ series, x, y }: M) => (series * SIDE + Math.floor(x)) * SIDE + Math.floor(y);
  for (const m of named) taken.add(spot(m));
  const rest = new Set<number>();
  const drawn = marks.filter((m) => {
    if (chosen.has(m)) return true;
    if (!values.has(valueOf(m))) rest.add(valueOf(m));
    const at = spot(m);
    if (stride > 1 && taken.has(at)) return false;
    taken.add(at);
    return true;
  });
  return { drawn, named, left: rest.size };
}
