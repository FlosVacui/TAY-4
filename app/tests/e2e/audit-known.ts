// Нарушения, которые исправит вид: просьбы — ui-boundary, раздел 7.12. Список только сокращается:
// исправили — тест потребует убрать строку или уменьшить число, новое место он не примет.
// Дописывать сюда нельзя: нарушение исправляют там, где оно появилось. Исключений два: строже
// стала сама проверка или в витрине новое состояние с прежним нарушением — от него растёт сумма.
// Причину — в сообщение коммита.
// 30.12.2026: закрытое чужим слоем больше не считается видимым (R-a11y-4) — отсюда новые `focusFail`.
// 30.12.2026: на стартовом экране витрины появились последние варианты (6.1), при 200 % список не
// помещается — `other button.plain`.

/** Где кнопка с фокусом закрыта другим: состояние и сколько таких. Просьба 65. */
export const COVERED: Readonly<Record<string, number>> = {};

/** Вид, правило, место, сколько самое большее на одном экране, сколько на всех вместе, номер просьбы. */
export const KNOWN: readonly (readonly [string, string, string, number, number, number])[] = [
  ['100 %', 'nameFail', 'properties button.plain', 20, 1892, 60],
  ['100 %', 'nameFail', 'values button.plain', 2, 612, 60],
  ['200 %', 'nameFail', 'properties button.plain', 3, 6, 60],
  ['200 %', 'nameFail', 'values button.plain', 2, 306, 60],
  ['100 %', 'smallText', 'properties katex', 10, 2386, 61],
  ['100 %', 'smallText', 'scheme katex', 38, 16248, 61],
  ['dark', 'textFail', 'table td.right', 7, 14, 62],
  ['light', 'textFail', 'table button', 7, 14, 62],
  ['light', 'textFail', 'table i', 1, 2, 62],
  ['light', 'textFail', 'table td.left', 7, 14, 62],
  ['light', 'textFail', 'table td.right', 7, 14, 62],
  ['light', 'textFail', 'table th.right', 1, 2, 62],
  ['dark', 'nonTextFail', 'notices button', 1, 2, 63],
  ['light', 'nonTextFail', 'notices button', 1, 1, 63],
  ['light', 'nonTextFail', 'other button', 3, 3, 63],
  ['light', 'nonTextFail', 'tab button', 2, 20, 63],
  ['200 %', 'cut', 'values section.area', 1, 2, 64],
  ['200 %', 'focusFail', 'other button', 1, 1, 64],
  ['200 %', 'focusFail', 'other button.plain', 4, 8, 64],
  ['200 %', 'overflow', 'window toolbar.toolbar', 1, 2, 64],
];
