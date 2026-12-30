// Нарушения, которые исправит вид: просьбы — ui-boundary, раздел 7.12. Список только сокращается:
// исправили — тест потребует убрать строку или уменьшить число, новое место он не примет.
// Дописывать сюда нельзя: нарушение исправляют там, где оно появилось. Исключений два: строже
// стала сама проверка или в витрине новое состояние с прежним нарушением — от него растёт сумма.
// Причину — в сообщение коммита.
// 30.12.2026: закрытое чужим слоем больше не считается видимым (R-a11y-4) — отсюда новые `focusFail`.
// 30.12.2026: `other button.plain` при 200 % убрано, но не исправлено: списки стартового экрана по-прежнему
// под правой колонкой (просьба 64). Аудит не смотрит то, что ниже края окна до прокрутки, а с примерами
// моделей (6.7) экран после 100 % остаётся непрокрученным.

/** Где кнопка с фокусом закрыта другим: состояние и сколько таких. Просьба 65. */
export const COVERED: Readonly<Record<string, number>> = { 'special-notices-five': 4 };

/** Вид, правило, место, сколько самое большее на одном экране, сколько на всех вместе, номер просьбы. */
export const KNOWN: readonly (readonly [string, string, string, number, number, number])[] = [
  ['100 %', 'nameFail', 'properties button.plain', 20, 1892, 60],
  ['100 %', 'nameFail', 'values button.plain', 2, 612, 60],
  ['200 %', 'nameFail', 'properties button.plain', 20, 946, 60],
  ['200 %', 'nameFail', 'values button.plain', 2, 306, 60],
  ['100 %', 'smallText', 'properties katex', 10, 2386, 61],
  ['100 %', 'smallText', 'scheme katex', 38, 16248, 61],
  ['100 %', 'smallText', 'tab katex', 10, 168, 61],
  ['dark', 'textFail', 'table td.right', 7, 14, 62],
  ['light', 'textFail', 'tab dt', 7, 13, 62],
  ['light', 'textFail', 'tab katex', 73, 121, 62],
  ['light', 'textFail', 'tab sub', 1, 2, 62],
  ['light', 'textFail', 'table button', 7, 14, 62],
  ['light', 'textFail', 'table i', 1, 2, 62],
  ['light', 'textFail', 'table td.left', 7, 14, 62],
  ['light', 'textFail', 'table td.right', 7, 14, 62],
  ['light', 'textFail', 'table th.right', 1, 2, 62],
  ['dark', 'nonTextFail', 'notices button', 1, 2, 63],
  ['dark', 'nonTextFail', 'tab button', 1, 29, 63],
  ['light', 'nonTextFail', 'notices button', 1, 1, 63],
  ['light', 'nonTextFail', 'other button', 3, 3, 63],
  ['light', 'nonTextFail', 'tab button', 2, 20, 63],
  ['200 %', 'cut', 'menu menuitem.plain', 8, 1168, 64],
  ['200 %', 'cut', 'other span', 3, 275, 64],
  ['200 %', 'cut', 'other span.muted', 1, 15, 64],
  ['200 %', 'cut', 'other span.negative', 1, 1, 64],
  ['200 %', 'cut', 'other span.stable', 1, 75, 64],
  ['200 %', 'cut', 'other span.unknown', 1, 4, 64],
  ['200 %', 'cut', 'other span.unstable', 1, 2, 64],
  ['200 %', 'cut', 'properties section.area', 1, 87, 64],
  ['200 %', 'cut', 'scheme h2', 1, 122, 64],
  ['200 %', 'cut', 'scheme katex', 79, 6517, 64],
  ['200 %', 'cut', 'scheme p', 2, 18, 64],
  ['200 %', 'cut', 'scheme small', 3, 130, 64],
  ['200 %', 'cut', 'settings label', 8, 803, 64],
  ['200 %', 'cut', 'tab button', 2, 90, 64],
  ['200 %', 'cut', 'tab div.body', 1, 44, 64],
  ['200 %', 'cut', 'tab h2.single', 1, 28, 64],
  ['200 %', 'cut', 'tab p', 1, 25, 64],
  ['200 %', 'cut', 'tab p.muted', 1, 26, 64],
  ['200 %', 'cut', 'tab span', 1, 76, 64],
  ['200 %', 'cut', 'tab span.muted', 7, 393, 64],
  ['200 %', 'cut', 'tab status.state', 2, 300, 64],
  ['200 %', 'cut', 'tab strong', 1, 26, 64],
  ['200 %', 'cut', 'tab tab.segment', 14, 688, 64],
  ['200 %', 'cut', 'tabs tablist.tabs', 1, 122, 64],
  ['200 %', 'cut', 'values section.area', 1, 316, 64],
  ['200 %', 'cut', 'window aside', 1, 122, 64],
  ['200 %', 'focusFail', 'indicators button.plain', 2, 16, 64],
  ['200 %', 'focusFail', 'other button', 1, 1, 64],
  ['200 %', 'focusFail', 'properties select', 1, 12, 64],
  ['200 %', 'focusFail', 'scheme button.block', 3, 17, 64],
  ['200 %', 'focusFail', 'settings select', 1, 8, 64],
  ['200 %', 'focusFail', 'tab button', 1, 6, 64],
  ['200 %', 'focusFail', 'tab tab.segment', 4, 82, 64],
  ['200 %', 'focusFail', 'tabs tab', 1, 242, 64],
  ['200 %', 'overflow', 'tabs tablist.tabs', 1, 314, 64],
  ['200 %', 'overflow', 'window toolbar.toolbar', 1, 316, 64],
  ['dark', 'focusFail', 'indicators button.plain', 2, 2, 65],
  ['dark', 'focusFail', 'settings switch', 2, 2, 65],
  ['forced-light', 'focusFail', 'indicators button.plain', 2, 2, 65],
  ['forced-light', 'focusFail', 'settings switch', 2, 2, 65],
  ['hc', 'focusFail', 'indicators button.plain', 2, 2, 65],
  ['hc', 'focusFail', 'settings switch', 2, 2, 65],
  ['light', 'focusFail', 'indicators button.plain', 2, 2, 65],
  ['light', 'focusFail', 'settings switch', 2, 2, 65],
  ['dark', 'focusFail', 'table button', 1, 1, 67],
  ['hc', 'focusFail', 'table button', 1, 1, 67],
];
