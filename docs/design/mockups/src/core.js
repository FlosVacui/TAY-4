// ===== Общая часть макетов 3.3 (вставляется в каждый index.html сборкой docs/design/mockups/src/build.py) =====
// Данные — UC-04 (ЛР-3, ч. 2): R = K/(T·p+1), K = 4,07396, T = 1,17; W = e^(−τp)/((T1p+1)(T2p+1)), τ = A.
// Числа показателей проверены src/nums.py (numpy/scipy). Это макет: расчёта программы здесь нет,
// кривые рисуются по готовой формуле, чтобы картинка была правдоподобной.
'use strict';
const UC = { K: 4.07396, T1: 1.17, T2: 0.73, T3: 0.37, wc: 1.6713953 };
// Семейство по A (τ): текущая A = 0, остальные закреплены. ω180, Gm, γ, φ(ωс) — из nums.py.
const FAM = [
  { A: 0,      cur: true, w180: 2.6801414, Gm: 7.9587960,  g: 34.688292,  ph: -145.31171 },
  { A: 0.1755,            w180: 2.0198075, Gm: 2.9281357,  g: 17.881729,  ph: -162.11827 },
  { A: 0.351,             w180: 1.6877098, Gm: 0.1411885,  g: 1.0751648,  ph: -178.92484 },
  { A: 0.5265,            w180: 1.4732515, Gm: -1.7435226, g: -15.731399, ph: -195.73140 },
  { A: 0.702,             w180: 1.3186003, Gm: -3.1358931, g: -32.537963, ph: -212.53796 },
];
const MARKS = [1, 2, 3, 4, 5, 6].map(i => UC.wc * i / 6);           // отметки ωк/6…ωк
const CUR = { w: UC.wc, curve: 0 };   // курсор диаграмм: частота и номер кривой в FAM; клавиши в фокусе диаграммы двигают его
// Процесс при A = 0, окно 10 с. Источник — оракул 1.5: python -m oracle step '{"num":["4.07396"],"den":["0.316017","1.5571","2.27","5.07396"]}'
// (сверка — src/nums.py, scipy); tр совпадает с UC-05 (7,138283), tmax = 1,874435.
const PROC = { sigma: 46.531, tr: 7.1383, yinf: 0.80292, tmax: 1.8744 };
const ROOTS = { eta: 0.39896117, mu: 4.8402847, r1: -4.1293442, re: -0.39896117, im: 1.9310857, phi0: 0.80291528 };
// Стили кривых — из токенов 3.4 (curve-style.0…8): build.py подставляет значения из tokens.json.
const DASH = /*DASH*/['', '7 4', '2 3', '9 3 2 3', '14 4', '9 3 2 3 2 3', '4 2', '14 3 3 3', '18 3 2 3 2 3 2 3'];
const MARK = /*MARK*/['circle', 'square', 'triangle', 'diamond', 'cross', 'plus', 'triangle-down', 'star', 'bowtie'];

const P = new URLSearchParams(location.search);
let LANG = P.get('lang') === 'en' ? 'en' : 'ru';

// ---------- словарь (общий для трёх концепций; концепция добавляет свои ключи в T_EXTRA) ----------
const T = {
  ru: {
    'menu.file': 'Файл', 'menu.edit': 'Правка', 'menu.scheme': 'Схема', 'menu.research': 'Исследование',
    'menu.analysis': 'Анализ', 'menu.calc': 'Расчёт', 'menu.view': 'Вид', 'menu.help': 'Справка',
    'cmd.new': 'Новый', 'cmd.open': 'Открыть', 'cmd.save': 'Сохранить', 'cmd.undo': 'Отменить', 'cmd.redo': 'Вернуть',
    'cmd.recalc': 'Пересчитать', 'cmd.stop': 'Стоп', 'cmd.hold': 'Закрепить', 'cmd.picture': 'Рисунок', 'cmd.more': 'Ещё',
    'cmd.copy': 'Копировать', 'cmd.swap': 'Поменять R и N', 'cmd.detach': 'Открепить', 'cmd.keep': 'Держать на виду',
    'area.scheme': 'Схема', 'area.props': 'Свойства звена', 'area.values': 'Значения', 'area.ind': 'Показатели',
    'tab.system': 'Система', 'tab.roots': 'Корни', 'tab.routh': 'Раус', 'tab.freq': 'Частотные',
    'tab.process': 'Процесс', 'tab.minimum': 'Минимум', 'tab.analysis': 'Анализ',
    'view.nyquist': 'Найквист', 'view.bode': 'ЛАЧХ, ЛФЧХ', 'view.mag': 'АЧХ', 'view.ftable': 'Таблица частот',
    'view.tf': 'Передаточные функции', 'view.locus': 'Годограф', 'view.rtable': 'Таблица корней',
    'view.routh': 'Таблица Рауса', 'view.hurwitz': 'Определители Гурвица', 'view.resp': 'Процесс регулирования',
    'view.errc': 'Кривые ошибки', 'view.mres': 'Таблица результатов', 'view.side': 'рядом',
    'set.open': 'Размыкание', 'set.marks': 'Отметки ω', 'set.from': 'от', 'set.to': 'до', 'set.step': 'шаг',
    'set.pm': 'Запас по фазе', 'set.popov': 'Попов', 'set.cells': 'Клетки', 'set.view': 'Вид',
    'set.second': 'Вторая кривая', 'set.tto': 't до', 'set.yfrom': 'y от', 'set.treg': 'tрег',
    'set.cd': 'C, D — из «Значений»', 'set.count': 'Посчитать', 'set.whose': 'Чьи многочлены', 'set.closed': 'замкнутой',
    'set.kind': 'Вид анализа',
    'cur.nyq': 'Найквист', 'cur.bode': 'ЛАЧХ',
    'u.rads': 'рад/с', 'u.db': 'дБ', 'u.s': 'с',
    'lg.cur': 'текущая', 'lg.held': 'закреплена',
    'lg.magnote': 'L(ω) одна для всех A: запаздывание меняет только фазу',
    'ind.wc': 'Частота среза ωс', 'ind.phwc': 'Фаза на ωс', 'ind.g': 'Запас по фазе γ', 'ind.w180': 'Частота перехода фазы ω180',
    'ind.gm': 'Запас по модулю Gm', 'ind.stable': 'устойчива', 'ind.unstable': 'неустойчива',
    'ind.sigma': 'Перерегулирование σ', 'ind.tr': 'Время регулирования tр (±5 %)', 'ind.yinf': 'Установившееся значение', 'ind.wopen': 'Wраз',
    'app': 'ТАУ-4', 'ind.yes': 'да', 'ind.no': 'нет', 'ind.stab': 'Устойчива', 'ind.gm.s': 'Gm', 'ind.ex.g': 'γ — насколько фаза на ωс выше −180°; γ > 0 — система устойчива. τкр = γ·π / (180·ωс).',
    'ind.ex.wc': 'Частота, на которой модуль Wраз равен 1 (L = 0 дБ); в методичке ωк.', 'ind.ex.gm': 'Во сколько раз можно увеличить K до границы: 10^(Gm/20); в методичке — запас по модулю.', 'ind.ex.w180': 'Частота, на которой фаза Wраз равна −180° при текущих параметрах (в методичке ω₁). Критическая частота ωкр совпадает с ней только на границе по K; на границе по τ ωкр = ωс.',
    'ind.ex.ph': 'Фаза Wраз на частоте среза; γ = 180° + φ(ωс).', 'v.slider': 'Ползунок по A', 'set.by': 'Годограф по', 'ind.kcr': 'Критический коэффициент Kкр', 'ind.wcr': 'Критическая частота ωкр',
    'plot.keys': 'Клавиши: ← → — курсор по кривой (Shift — мельче), ↑ ↓ — другая кривая, C — курсор на ωс, Home — исходный масштаб, Backspace — масштаб назад',
    'w.caption.proc': 'Каркас вкладки: условная кривая. Числа в «Показателях» — процесс при A = 0, окно 10 с.', 'w.caption.roots': 'Каркас вкладки: условный годограф по K, равный масштаб осей. Числа в «Показателях» — при текущем K = 4,07396.',
    'ind.keep': 'на виду', 'ind.rootsec': 'Корни', 'ind.eta': 'Степень устойчивости η', 'ind.mu': 'Степень колебательности μ',
    'ind.held': 'Закреплённые кривые', 'ind.forA': 'при A', 'ind.curve': 'Кривая',
    'ind.copy': 'Копировать', 'ind.freqsec': 'Частотные, размыкание h',
    'st.file': 'ЛР3_запаздывание.json', 'st.order': 'Порядок 3: устойчива', 'st.open': 'Найквист: h · ЛАЧХ: h',
    'st.mode': 'Основной, Паде 4', 'st.done': 'Счёт: готово', 'st.auto': 'Автопересчёт', 'st.autooff': 'Автопересчёт выкл. — F9',
    'st.compat': 'Совместимость 1.1',
    'role.W': 'W — объект', 'role.R': 'R — регулятор',
    'p.type': 'Тип', 'p.type5': '5 · Второго порядка с запаздыванием', 'p.K': 'коэффициент усиления',
    'p.tau': 'запаздывание', 'p.T1': 'постоянная времени', 'p.T2': 'постоянная времени',
    'v.where': 'в W: τ', 'v.A': 'A',
    'w.caption': 'Каркас вкладки: что где лежит. Числа и кривые — на вкладке «Частотные».',
    'w.state.notyet': 'Кривые ещё не посчитаны — F9', 'w.state.grid': 'Сетка A×B не задана',
    'w.state.choose': 'Выберите вид в списке слева', 'w.state.min': 'Перебор долгий: считается по F9',
    'w.sys.order': 'Порядок 3', 'w.sys.stable': 'устойчива при A = 0',
    'an.1': 'Нули и полюсы', 'an.2': 'Корневой годограф по K', 'an.3': 'Диаграмма Николса', 'an.4': 'Гармоническая линеаризация',
    'an.5': 'Фазовый портрет', 'an.6': 'D-разбиение', 'an.7': 'ЛАЧХ и ЛФЧХ замкнутой', 'an.8': 'Функции чувствительности',
    'an.9': 'Весовая функция', 'an.10': 'Переходная по корням',
    'lang': 'Язык',
  },
  en: {
    'menu.file': 'File', 'menu.edit': 'Edit', 'menu.scheme': 'Block diagram', 'menu.research': 'Study',
    'menu.analysis': 'Analysis', 'menu.calc': 'Calculate', 'menu.view': 'View', 'menu.help': 'Help',
    'cmd.new': 'New', 'cmd.open': 'Open', 'cmd.save': 'Save', 'cmd.undo': 'Undo', 'cmd.redo': 'Redo',
    'cmd.recalc': 'Recalculate', 'cmd.stop': 'Stop', 'cmd.hold': 'Hold', 'cmd.picture': 'Picture', 'cmd.more': 'More',
    'cmd.copy': 'Copy', 'cmd.swap': 'Swap R and N', 'cmd.detach': 'Detach', 'cmd.keep': 'Keep in view',
    'area.scheme': 'Block diagram', 'area.props': 'Block properties', 'area.values': 'Values', 'area.ind': 'Performance',
    'tab.system': 'System', 'tab.roots': 'Roots', 'tab.routh': 'Routh', 'tab.freq': 'Frequency',
    'tab.process': 'Response', 'tab.minimum': 'Minimum', 'tab.analysis': 'Analysis',
    'view.nyquist': 'Nyquist', 'view.bode': 'Bode', 'view.mag': 'Magnitude', 'view.ftable': 'Frequency table',
    'view.tf': 'Transfer functions', 'view.locus': 'Root locus', 'view.rtable': 'Root table',
    'view.routh': 'Routh table', 'view.hurwitz': 'Hurwitz determinants', 'view.resp': 'Time response',
    'view.errc': 'Error curves', 'view.mres': 'Results table', 'view.side': 'side by side',
    'set.open': 'Loop opening', 'set.marks': 'ω marks', 'set.from': 'from', 'set.to': 'to', 'set.step': 'step',
    'set.pm': 'Phase margin', 'set.popov': 'Popov', 'set.cells': 'Grid', 'set.view': 'View',
    'set.second': 'Second curve', 'set.tto': 't to', 'set.yfrom': 'y from', 'set.treg': 'treg',
    'set.cd': 'C, D — from “Values”', 'set.count': 'Calculate', 'set.whose': 'Polynomials of', 'set.closed': 'closed loop',
    'set.kind': 'Analysis view',
    'cur.nyq': 'Nyquist', 'cur.bode': 'Bode',
    'u.rads': 'rad/s', 'u.db': 'dB', 'u.s': 's',
    'lg.cur': 'current', 'lg.held': 'held',
    'lg.magnote': 'L(ω) is the same for every A: delay changes phase only',
    'ind.wc': 'Gain crossover ωc', 'ind.phwc': 'Phase at ωc', 'ind.g': 'Phase margin γ', 'ind.w180': 'Phase crossover ω180',
    'ind.gm': 'Gain margin Gm', 'ind.stable': 'stable', 'ind.unstable': 'unstable',
    'ind.sigma': 'Overshoot σ', 'ind.tr': 'Settling time ts (±5 %)', 'ind.yinf': 'Steady-state value', 'ind.wopen': 'Wopen',
    'app': 'TAY-4', 'ind.yes': 'yes', 'ind.no': 'no', 'ind.stab': 'Stable', 'ind.gm.s': 'Gm', 'ind.ex.g': 'γ is how far the phase at ωc is above −180°; γ > 0 means the system is stable. τcr = γ·π / (180·ωc).',
    'ind.ex.wc': 'Frequency where the magnitude of Wopen is 1 (L = 0 dB).', 'ind.ex.gm': 'How many times K can grow up to the boundary: 10^(Gm/20).', 'ind.ex.w180': 'Frequency where the phase of Wopen is −180° at the current parameters. The critical frequency ωcr equals it only on the boundary in K; on the boundary in τ, ωcr = ωc.',
    'ind.ex.ph': 'Phase of Wopen at the gain crossover; γ = 180° + φ(ωc).', 'v.slider': 'Slider for A', 'set.by': 'Locus in', 'ind.kcr': 'Critical gain Kcr', 'ind.wcr': 'Critical frequency ωcr',
    'plot.keys': 'Keys: ← → move the cursor along the curve (Shift — finer), ↑ ↓ — another curve, C — cursor to ωc, Home — initial zoom, Backspace — zoom back',
    'w.caption.proc': 'Tab frame: a sketch curve. Numbers in “Performance” are the response at A = 0, 10 s window.', 'w.caption.roots': 'Tab frame: a sketch root locus in K, equal axis scales. Numbers in “Performance” are at the current K = 4.07396.',
    'ind.keep': 'in view', 'ind.rootsec': 'Roots', 'ind.eta': 'Degree of stability η', 'ind.mu': 'Oscillation index μ',
    'ind.held': 'Held curves', 'ind.forA': 'at A', 'ind.curve': 'Curve',
    'ind.copy': 'Copy', 'ind.freqsec': 'Frequency, opened at h',
    'st.file': 'lab3_delay.json', 'st.order': 'Order 3: stable', 'st.open': 'Nyquist: h · Bode: h',
    'st.mode': 'Main mode, Padé 4', 'st.done': 'Calculation: done', 'st.auto': 'Auto recalculate', 'st.autooff': 'Auto recalculate off — F9',
    'st.compat': '1.1 compatibility',
    'role.W': 'W — plant', 'role.R': 'R — controller',
    'p.type': 'Type', 'p.type5': '5 · Second-order lag with delay', 'p.K': 'gain',
    'p.tau': 'time delay', 'p.T1': 'time constant', 'p.T2': 'time constant',
    'v.where': 'in W: τ', 'v.A': 'A',
    'w.caption': 'Tab frame: what goes where. Numbers and curves are on the “Frequency” tab.',
    'w.state.notyet': 'Curves not calculated yet — F9', 'w.state.grid': 'A×B grid not set',
    'w.state.choose': 'Choose a view in the list on the left', 'w.state.min': 'Long search: runs on F9',
    'w.sys.order': 'Order 3', 'w.sys.stable': 'stable at A = 0',
    'an.1': 'Zeros and poles', 'an.2': 'Root locus in K', 'an.3': 'Nichols chart', 'an.4': 'Describing function',
    'an.5': 'Phase portrait', 'an.6': 'D-decomposition', 'an.7': 'Closed-loop Bode', 'an.8': 'Sensitivity functions',
    'an.9': 'Impulse response', 'an.10': 'Step response from roots',
    'lang': 'Language',
  },
};
// В английском интерфейсе русские индексы заменяются (глоссарий): ωс → ωc, tр → ts, Kкр → Kcr.
function q(x) { return LANG === 'en' ? `“${x}”` : `«${x}»`; }
function t(key) { const d = T[LANG]; return (d && key in d) ? d[key] : (T.ru[key] ?? key); }

// ---------- числа: значащие цифры, знак «−», десятичный знак по языку ----------
function fmt(x, sig = 5) {
  if (x === null || x === undefined || !isFinite(x)) return '—';
  let s;
  if (x === 0) s = '0';
  else {
    const d = Math.max(0, sig - 1 - Math.floor(Math.log10(Math.abs(x))));
    s = Math.abs(x).toFixed(Math.min(d, 12));
    if (x < 0) s = '−' + s;
  }
  return LANG === 'ru' ? s.replace('.', ',') : s;
}
function fmtA(x) { let s = fmt(x, 4); if (s.includes(',') || s.includes('.')) s = s.replace(/0+$/, '').replace(/[,.]$/, ''); return s; }
function fix(x, d) { let s = Math.abs(x).toFixed(d); if (x < 0 && Number(s) !== 0) s = '−' + s; return LANG === 'ru' ? s.replace('.', ',') : s; }

// ---------- частотная характеристика (только для рисунка макета) ----------
function Wj(w, tau) {
  let re = 1, im = 0;
  for (const T of [UC.T1, UC.T2, UC.T3]) { const a = re, b = im; re = a - b * w * T; im = b + a * w * T; }
  const d = re * re + im * im, xr = UC.K * re / d, xi = -UC.K * im / d;
  const c = Math.cos(w * tau), s = Math.sin(w * tau);
  return [xr * c + xi * s, xi * c - xr * s];
}
const phaseDeg = (w, tau) => -(Math.atan(w * UC.T1) + Math.atan(w * UC.T2) + Math.atan(w * UC.T3) + w * tau) * 180 / Math.PI;
const magDb = w => 20 * Math.log10(UC.K / Math.sqrt((1 + (w * UC.T1) ** 2) * (1 + (w * UC.T2) ** 2) * (1 + (w * UC.T3) ** 2)));

// ---------- рисование SVG ----------
const NS = 'http://www.w3.org/2000/svg';
function el(tag, attrs, parent) {
  const e = document.createElementNS(NS, tag);
  for (const k in attrs) if (attrs[k] !== undefined && attrs[k] !== null) e.setAttribute(k, attrs[k]);
  if (parent) parent.appendChild(e);
  return e;
}
function txt(parent, x, y, s, attrs = {}) { const e = el('text', Object.assign({ x, y }, attrs), parent); e.textContent = s; return e; }
function cssv(node, name, dflt) { const v = getComputedStyle(node).getPropertyValue(name).trim(); return v || dflt; }
function niceStep(range, n) {
  const raw = range / n, p = Math.pow(10, Math.floor(Math.log10(raw))), f = raw / p;
  return (f < 1.5 ? 1 : f < 3.5 ? 2 : f < 7.5 ? 5 : 10) * p;
}
function decimalsFor(step) { return Math.max(0, -Math.floor(Math.log10(step) + 1e-9)); }
// Форма маркера: [тег, атрибуты]. Открытые формы (крестики) — только обводка.
function markerShape(kind, x, y, r) {
  const P = pts => 'M' + pts.map(([a, b]) => `${(x + a * r).toFixed(2)},${(y + b * r).toFixed(2)}`).join('L') + 'Z';
  switch (kind) {
    case 'circle': return ['circle', { cx: x, cy: y, r }];
    case 'square': return ['path', { d: P([[-0.85, -0.85], [0.85, -0.85], [0.85, 0.85], [-0.85, 0.85]]) }];
    case 'triangle': return ['path', { d: P([[0, -1.1], [1, 0.75], [-1, 0.75]]) }];
    case 'triangle-down': return ['path', { d: P([[0, 1.1], [1, -0.75], [-1, -0.75]]) }];
    case 'diamond': return ['path', { d: P([[0, -1.2], [1.05, 0], [0, 1.2], [-1.05, 0]]) }];
    case 'bowtie': return ['path', { d: P([[-1, -0.9], [1, 0.9], [1, -0.9], [-1, 0.9]]) }];
    case 'star': { const q = []; for (let i = 0; i < 10; i++) { const a = -Math.PI / 2 + i * Math.PI / 5, k = i % 2 ? 0.5 : 1.25; q.push([Math.cos(a) * k, Math.sin(a) * k]); } return ['path', { d: P(q) }]; }
    case 'plus': return ['path', { d: `M${x - r * 1.1},${y}H${x + r * 1.1}M${x},${y - r * 1.1}V${y + r * 1.1}`, open: true }];
    default: return ['path', { d: `M${x - r},${y - r}L${x + r},${y + r}M${x - r},${y + r}L${x + r},${y - r}`, open: true }];
  }
}
function marker(g, kind, x, y, r, color, filled) {
  const [tag, a] = markerShape(kind, x, y, r), sw = Math.max(1.2, r / 3);
  const open = a.open; delete a.open;
  return el(tag, Object.assign(a, { fill: open ? 'none' : filled ? color : 'var(--plot-bg)', stroke: color, 'stroke-width': open ? sw * 1.3 : sw, 'data-nt': 'marker' }), g);
}
let CLIP = 0;
function prepSvg(svg) {
  const host = svg.parentElement, r = host.getBoundingClientRect();
  const Wd = Math.max(120, Math.floor(r.width)), Ht = Math.max(90, Math.floor(r.height));
  svg.setAttribute('viewBox', `0 0 ${Wd} ${Ht}`); svg.setAttribute('width', Wd); svg.setAttribute('height', Ht);
  svg.innerHTML = '';
  svg.dataset.wh = Wd + 'x' + Ht;
  { const tmp = document.createElement('i'); tmp.style.color = 'var(--plot-bg)'; svg.parentElement.appendChild(tmp); svg.dataset.bg = getComputedStyle(tmp).color; tmp.remove(); }
  const fs = parseFloat(cssv(svg, '--plot-font', '11')) || 11;
  return { Wd, Ht, fs, ff: cssv(svg, '--plot-family', 'system-ui, sans-serif') };
}
// Перерисовка при изменении размера области (шрифты и сетка могут досчитаться после первого рисунка).
const PLOTS = [];
function redrawPlots() { for (const p of PLOTS) if (p.svg.isConnected) p.fn(p.svg, p.o); if (typeof onCursor === 'function') onCursor(); }
function watch(svg, fn, o) {
  if (svg._ro) return;
  PLOTS.push({ svg, fn, o });
  // Диаграмма в порядке Tab, клавиши по 3.2 §3.5 и §6: ← → — курсор по точкам кривой (1/200 декады; Shift — мельче),
  // ↑ ↓ — на другую кривую, C — курсор на ωс, Home — исходный масштаб, Backspace — масштаб назад.
  svg.setAttribute('tabindex', '0');
  svg.setAttribute('role', 'application');
  svg.setAttribute('aria-roledescription', LANG === 'en' ? 'plot' : 'диаграмма');
  svg.setAttribute('aria-label', (svg.getAttribute('aria-label') || '') + '. ' + t('plot.keys'));
  svg.addEventListener('keydown', e => {
    const k = e.shiftKey ? 0.001 : 0.005;
    if (e.key === 'ArrowRight') CUR.w *= Math.pow(10, k); else if (e.key === 'ArrowLeft') CUR.w /= Math.pow(10, k);
    else if (e.key === 'ArrowUp') CUR.curve = (CUR.curve + FAM.length - 1) % FAM.length; else if (e.key === 'ArrowDown') CUR.curve = (CUR.curve + 1) % FAM.length;
    else if (e.code === 'KeyC' && !e.ctrlKey && !e.metaKey && !e.altKey) CUR.w = UC.wc;
    else if (e.key === 'Home') { if (o.zoom) { o.zoomPrev = o.zoom; o.zoom = false; } }
    else if (e.key === 'Backspace') { if (o.zoomPrev) { o.zoom = o.zoomPrev; o.zoomPrev = false; } }
    else return;
    e.preventDefault(); redrawPlots(); svg.focus();
  });
  svg._ro = new ResizeObserver(() => {
    const r = svg.parentElement.getBoundingClientRect(), [w, h] = (svg.dataset.wh || '0x0').split('x').map(Number);
    if (Math.abs(r.width - w) > 2 || Math.abs(r.height - h) > 2) fn(svg, o);
  });
  svg._ro.observe(svg.parentElement);
}
// Цвет кривой: токен --curve-i (3.4); у макетов А, Б, В — их собственные --ci.
function curveColor(svg, i) { return cssv(svg, '--curve-' + i, '') || cssv(svg, '--c' + i, '#000'); }
// Стиль диаграммы из токенов 3.4 (группа plot); у макетов А, Б, В токенов нет — тогда значения по умолчанию те же.
function plotStyle(svg) {
  const n = (k, d) => { const v = parseFloat(cssv(svg, k, '')); return isFinite(v) ? v : d; }, s = (k, d) => cssv(svg, k, '') || d;
  const lw = n('--plot-lw', 1.7);
  return { lw, lwCur: n('--plot-lw-current', lw * 1.35), axis: n('--plot-lw-axis', 1.2), grid: n('--plot-lw-grid', 1), gridMinor: n('--plot-lw-grid-minor', 0.6),
    ann: n('--plot-lw-annotation', 3.7), cur: n('--plot-lw-cursor', 2), mr: n('--plot-marker-r', 4), mrs: n('--plot-marker-r-small', 2.8),
    step: n('--plot-marker-step', 90), crit: n('--plot-crit-r', 4.5), cdash: s('--plot-cursor-dash', '3 3'), udash: s('--plot-unit-dash', '4 4') };
}
// Название оси: обозначение величины курсивом, единица — прямым шрифтом (ГОСТ 8.417), R-3.4-6.
function axisLabel(g, x, y, name, unit, attrs = {}) {
  const e = el('text', Object.assign({ x, y }, attrs), g);
  el('tspan', { 'font-style': 'italic' }, e).textContent = name;
  if (unit) el('tspan', {}, e).textContent = ', ' + unit;
  return e;
}
// Маркеры-метки вдоль всей кривой (R-3.4-5): через каждые st.step px длины дуги, меньше маркера отметки ω,
// не ближе трети шага к отметкам ω (avoid) и только внутри поля (box). Начало сдвинуто по номеру кривой, чтобы метки не стояли столбиком.
function trackMarkers(g, pts, i, col, st, avoid, box) {
  let acc = st.step * (0.35 + 0.07 * i), prev = null;
  for (const p of pts) {
    if (prev) acc += Math.hypot(p[0] - prev[0], p[1] - prev[1]);
    prev = p;
    if (acc < st.step) continue;
    if (p[0] < box.l || p[0] > box.r || p[1] < box.t || p[1] > box.b) continue;
    if (avoid.some(([ax, ay]) => Math.hypot(ax - p[0], ay - p[1]) < Math.max(st.mr * 2.5, st.step / 3))) continue;
    acc = 0; marker(g, MARK[i], p[0], p[1], st.mrs, col, i === 0);
  }
}

// Найквист: равный масштаб осей, единичная окружность, (−1, 0), полукруг запаса по фазе, γ, отметки ω, курсор на ωс.
function drawNyquist(svg, o = {}) {
  watch(svg, drawNyquist, o);
  const { Wd, Ht, fs, ff } = prepSvg(svg);
  const st = plotStyle(svg);
  const m = { l: fs * 3.2, r: fs * 0.8, t: fs * 0.8, b: fs * 2.4 };
  const pw = Wd - m.l - m.r, ph = Ht - m.t - m.b;
  const ws = []; for (let i = 0; i <= 1400; i++) ws.push(Math.pow(10, -2.5 + i * 4.2 / 1400));
  let x0 = -1.25, x1 = 0.3, y0 = -1.2, y1 = 0.6;
  const curves = FAM.map(f => ws.map(w => Wj(w, f.A)));
  for (const c of curves) for (const [re, im] of c) { x0 = Math.min(x0, re); x1 = Math.max(x1, re); y0 = Math.min(y0, im); y1 = Math.max(y1, im); }
  const padx = (x1 - x0) * 0.04, pady = (y1 - y0) * 0.06; x0 -= padx; x1 += padx; y0 -= pady; y1 += pady;
  if (o.zoom) { x0 = -1.6; x1 = 0.4; y0 = -1.25; y1 = 0.75; }
  const sx = pw / (x1 - x0), sy = ph / (y1 - y0), s = Math.min(sx, sy);
  if (sx > s) { const e = (pw / s - (x1 - x0)) / 2; x0 -= e; x1 += e; } else { const e = (ph / s - (y1 - y0)) / 2; y0 -= e; y1 += e; }
  const X = re => m.l + (re - x0) * s, Y = im => m.t + (y1 - im) * s;
  const id = 'clip' + (++CLIP);
  const defs = el('defs', {}, svg); const cp = el('clipPath', { id }, defs); el('rect', { x: m.l, y: m.t, width: pw, height: ph }, cp);
  el('rect', { x: m.l, y: m.t, width: pw, height: ph, fill: 'var(--plot-bg)', stroke: 'var(--plot-frame)' }, svg);
  const step = niceStep(Math.max(x1 - x0, y1 - y0), Math.max(4, Math.round(Math.max(pw, ph) / (fs * 4.5))));
  const dec = decimalsFor(step);
  const g = el('g', { 'font-size': fs, 'font-family': ff, fill: 'var(--plot-text)' }, svg);
  for (let v = Math.ceil(x0 / step) * step; v <= x1 + 1e-9; v += step) {
    const xx = X(v); el('line', { x1: xx, y1: m.t, x2: xx, y2: m.t + ph, stroke: 'var(--plot-grid)' }, g);
    txt(g, xx, m.t + ph + fs * 1.2, fix(v, dec), { 'text-anchor': 'middle' });
  }
  for (let v = Math.ceil(y0 / step) * step; v <= y1 + 1e-9; v += step) {
    const yy = Y(v); el('line', { x1: m.l, y1: yy, x2: m.l + pw, y2: yy, stroke: 'var(--plot-grid)' }, g);
    txt(g, m.l - fs * 0.4, yy + fs * 0.35, fix(v, dec), { 'text-anchor': 'end' });
  }
  const cg = el('g', { 'clip-path': `url(#${id})` }, svg);
  el('line', { x1: X(x0), y1: Y(0), x2: X(x1), y2: Y(0), stroke: 'var(--plot-axis)', 'stroke-width': st.axis, 'data-nt': 'axis' }, cg);
  el('line', { x1: X(0), y1: Y(y0), x2: X(0), y2: Y(y1), stroke: 'var(--plot-axis)', 'stroke-width': st.axis, 'data-nt': 'axis' }, cg);
  txt(g, m.l + pw - fs * 0.3, Y(0) - fs * 0.45, 'Re', { 'text-anchor': 'end', 'font-style': 'italic' });
  txt(g, X(0) + fs * 0.4, m.t + fs * 1.1, 'jIm', { 'font-style': 'italic' });
  el('circle', { cx: X(0), cy: Y(0), r: s, fill: 'none', stroke: 'var(--plot-unit)', 'stroke-dasharray': st.udash }, cg);
  if (o.pm !== false) {   // полукруг запаса по фазе с делениями через 10° (FR-FRQ-010), рисунок свой
    const pts = []; for (let a = 90; a <= 270; a += 3) pts.push(`${X(Math.cos(a * Math.PI / 180))},${Y(Math.sin(a * Math.PI / 180))}`);
    el('polyline', { points: pts.join(' '), fill: 'none', stroke: 'var(--plot-axis)', 'stroke-width': 1 }, cg);
    for (let a = -80; a <= 80; a += 10) {
      if (a === 0) continue;
      const r = (180 + a) * Math.PI / 180, c = Math.cos(r), sn = Math.sin(r);
      el('line', { x1: X(c), y1: Y(sn), x2: X(c * 0.94), y2: Y(sn * 0.94), stroke: 'var(--plot-axis)' }, cg);
    }
  }
  // γ — дуга единичной окружности от −180° до φ(ωс)
  const f0 = FAM[0], arc = [];
  for (let a = 180; a <= 360 + f0.ph + 1e-9; a += 1) arc.push(`${X(Math.cos(a * Math.PI / 180))},${Y(Math.sin(a * Math.PI / 180))}`);
  arc.push(`${X(Math.cos((360 + f0.ph) * Math.PI / 180))},${Y(Math.sin((360 + f0.ph) * Math.PI / 180))}`);
  el('polyline', { points: arc.join(' '), fill: 'none', stroke: 'var(--plot-accent)', 'stroke-width': st.ann, 'stroke-linecap': 'round', 'data-nt': 'annotation' }, cg);
  const am = (180 + 360 + f0.ph) / 2 * Math.PI / 180;
  txt(cg, X(Math.cos(am) * 1.13), Y(Math.sin(am) * 1.13) + fs * 0.35, 'γ', { 'text-anchor': 'end', 'font-size': fs * 1.15, 'font-weight': 700, fill: 'var(--plot-accent)', 'font-family': ff });
  // кривые: закреплённые сначала, текущая сверху
  const order = [4, 3, 2, 1, 0];
  for (const i of order) {
    const col = curveColor(svg, i), pts = curves[i].map(([re, im]) => `${X(re).toFixed(1)},${Y(im).toFixed(1)}`).join(' ');
    el('polyline', { points: pts, fill: 'none', stroke: col, 'stroke-width': i === 0 ? st.lwCur : st.lw, 'stroke-dasharray': DASH[i], 'stroke-linejoin': 'round', 'data-nt': 'curve' }, cg);
    const mk = MARKS.map(w => { const [re, im] = Wj(w, FAM[i].A); return [X(re), Y(im)]; });
    trackMarkers(cg, curves[i].map(([re, im]) => [X(re), Y(im)]), i, col, st, mk, { l: m.l, r: m.l + pw, t: m.t, b: m.t + ph });
    for (const [mx, my] of mk) marker(cg, MARK[i], mx, my, st.mr, col, i === 0);
  }
  // (−1, 0)
  el('circle', { cx: X(-1), cy: Y(0), r: st.crit, fill: 'var(--plot-crit)', stroke: 'var(--plot-bg)', 'stroke-width': 1, 'data-nt': 'crit' }, cg);
  txt(cg, X(-1), Y(0) - fs * 0.7, fix(-1, 0), { 'text-anchor': 'middle', 'font-size': fs, fill: 'var(--plot-crit)', 'font-weight': 700, 'font-family': ff });
  // подписи отметок текущей кривой: первая и ωс
  { const [re, im] = Wj(MARKS[0], 0), right = X(re) > m.l + pw * 0.7; txt(cg, X(re) + (right ? -fs * 0.6 : fs * 0.6), Y(im) + (right ? -fs * 0.5 : fs * 0.3), 'ω = ' + fmt(MARKS[0]), { 'text-anchor': right ? 'end' : 'start', 'font-size': fs, fill: 'var(--plot-text)', 'font-family': ff }); }
  // курсор
  if (o.cursor !== false) {
    const [re, im] = Wj(CUR.w, FAM[CUR.curve].A), cx = X(re), cy = Y(im);
    el('line', { x1: cx, y1: m.t, x2: cx, y2: m.t + ph, stroke: 'var(--plot-cursor)', 'stroke-dasharray': st.cdash }, cg);
    el('line', { x1: m.l, y1: cy, x2: m.l + pw, y2: cy, stroke: 'var(--plot-cursor)', 'stroke-dasharray': st.cdash }, cg);
    el('circle', { cx, cy, r: fs * 0.65, fill: 'none', stroke: 'var(--plot-cursor)', 'stroke-width': st.cur, 'data-nt': 'cursor' }, cg);
    txt(cg, cx + fs * 0.8, cy + fs * 1.4, Math.abs(CUR.w - UC.wc) < 1e-9 ? (LANG === 'en' ? 'ωc' : 'ωс') : 'ω', { 'font-size': fs, 'font-weight': 700, fill: 'var(--plot-cursor)', 'font-family': ff });
  }
  if (o.hint) o.hint(svg, X, Y, s, fs, { l: m.l, t: m.t, pw, ph });
}

// ЛАЧХ (сверху) и ЛФЧХ (снизу) с общей осью lg ω; семейство ЛФЧХ по A; ωс, ω180, γ и Gm отмечены.
function drawBode(svg, o = {}) {
  watch(svg, drawBode, o);
  const { Wd, Ht, fs, ff } = prepSvg(svg);
  const st = plotStyle(svg);
  const m = { l: fs * 3.6, r: fs * 0.8, t: fs * 0.8, b: fs * 2.4 }, gap = fs * 1.0;
  const pw = Wd - m.l - m.r, hh = (Ht - m.t - m.b - gap), h1 = hh * 0.46, h2 = hh - h1;
  const lo = -1, hi = 1;          // lg ω от −1 до 1
  const X = w => m.l + (Math.log10(w) - lo) / (hi - lo) * pw;
  const L0 = -40, L1 = 20, F0 = -360, F1 = 0;
  const YL = L => m.t + (L1 - L) / (L1 - L0) * h1;
  const y2t = m.t + h1 + gap, YF = f => y2t + (F1 - f) / (F1 - F0) * h2;
  const id = 'clip' + (++CLIP), id2 = 'clip' + (++CLIP);
  const defs = el('defs', {}, svg);
  el('rect', { x: m.l, y: m.t, width: pw, height: h1 }, el('clipPath', { id }, defs));
  el('rect', { x: m.l, y: y2t, width: pw, height: h2 }, el('clipPath', { id: id2 }, defs));
  const g = el('g', { 'font-size': fs, 'font-family': ff, fill: 'var(--plot-text)' }, svg);
  for (const [yt, hgt] of [[m.t, h1], [y2t, h2]]) el('rect', { x: m.l, y: yt, width: pw, height: hgt, fill: 'var(--plot-bg)', stroke: 'var(--plot-frame)' }, g);
  for (let d = lo; d <= hi; d++) for (const k of [1, 2, 5]) {
    const w = k * Math.pow(10, d); if (Math.log10(w) > hi + 1e-9) continue;
    const xx = X(w), major = k === 1;
    for (const [yt, hgt] of [[m.t, h1], [y2t, h2]]) el('line', { x1: xx, y1: yt, x2: xx, y2: yt + hgt, stroke: major ? 'var(--plot-grid)' : 'var(--plot-grid-minor, var(--plot-grid))', 'stroke-width': major ? st.grid : st.gridMinor }, g);
    if (major || pw > fs * 30) txt(g, xx, y2t + h2 + fs * 1.2, fmt(w, 1), { 'text-anchor': 'middle', 'font-weight': major ? 600 : 400 });
  }
  const lstep = h1 > fs * 7 ? 10 : 20;
  for (let L = L0; L <= L1; L += lstep) { const yy = YL(L); el('line', { x1: m.l, y1: yy, x2: m.l + pw, y2: yy, stroke: L === 0 ? 'var(--plot-axis)' : 'var(--plot-grid)', 'stroke-width': L === 0 ? st.axis : st.grid }, g); txt(g, m.l - fs * 0.4, yy + fs * 0.35, fix(L, 0), { 'text-anchor': 'end' }); }
  const fstep = h2 > fs * 14 ? 45 : 90;
  for (let f = F0; f <= F1; f += fstep) { const yy = YF(f); el('line', { x1: m.l, y1: yy, x2: m.l + pw, y2: yy, stroke: f === -180 ? 'var(--plot-axis)' : 'var(--plot-grid)', 'stroke-width': f === -180 ? st.axis : st.grid }, g); txt(g, m.l - fs * 0.4, yy + fs * 0.35, fix(f, 0), { 'text-anchor': 'end' }); }
  axisLabel(g, m.l + pw - fs * 0.4, m.t + fs * 1.2, 'L', t('u.db'), { 'text-anchor': 'end' });
  axisLabel(g, m.l + pw - fs * 0.4, y2t + fs * 1.2, 'φ', '°', { 'text-anchor': 'end' });
  axisLabel(g, m.l + pw, y2t + h2 + fs * 2.25, 'ω', t('u.rads'), { 'text-anchor': 'end' });
  const ws = []; for (let i = 0; i <= 600; i++) ws.push(Math.pow(10, lo + i * (hi - lo) / 600));
  const c1 = el('g', { 'clip-path': `url(#${id})` }, svg), c2 = el('g', { 'clip-path': `url(#${id2})` }, svg);
  el('polyline', { points: ws.map(w => `${X(w).toFixed(1)},${YL(magDb(w)).toFixed(1)}`).join(' '), fill: 'none', stroke: curveColor(svg, 0), 'stroke-width': st.lwCur, 'data-nt': 'curve' }, c1);
  for (const w of MARKS) marker(c1, MARK[0], X(w), YL(magDb(w)), st.mr, curveColor(svg, 0), true);
  for (const i of [4, 3, 2, 1, 0]) {
    const col = curveColor(svg, i);
    el('polyline', { points: ws.map(w => `${X(w).toFixed(1)},${YF(phaseDeg(w, FAM[i].A)).toFixed(1)}`).join(' '), fill: 'none', stroke: col, 'stroke-width': i === 0 ? st.lwCur : st.lw, 'stroke-dasharray': DASH[i], 'data-nt': 'curve' }, c2);
    const mk = MARKS.map(w => [X(w), YF(phaseDeg(w, FAM[i].A))]);
    trackMarkers(c2, ws.map(w => [X(w), YF(phaseDeg(w, FAM[i].A))]), i, col, st, mk, { l: m.l, r: m.l + pw, t: y2t, b: y2t + h2 });
    for (const [mx, my] of mk) marker(c2, MARK[i], mx, my, st.mr, col, i === 0);
  }
  // Gm на ω180 и γ на ωс для текущей кривой
  const f0 = FAM[0], xa = X(f0.w180), xc = X(UC.wc), xk = X(CUR.w);
  el('line', { x1: xa, y1: YL(0), x2: xa, y2: YL(-f0.Gm), stroke: 'var(--plot-accent)', 'stroke-width': st.ann, 'data-nt': 'annotation' }, c1);
  txt(c1, xa + fs * 0.4, YL(-f0.Gm / 2) + fs * 0.35, 'Gm', { 'font-weight': 700, fill: 'var(--plot-accent)', 'font-size': fs, 'font-family': ff });
  el('line', { x1: xc, y1: YF(-180), x2: xc, y2: YF(f0.ph), stroke: 'var(--plot-accent)', 'stroke-width': st.ann, 'data-nt': 'annotation' }, c2);
  txt(c2, xc - fs * 0.4, YF((f0.ph - 180) / 2) + fs * 0.35, 'γ', { 'text-anchor': 'end', 'font-weight': 700, fill: 'var(--plot-accent)', 'font-size': fs * 1.1, 'font-family': ff });
  el('line', { x1: xa, y1: YF(-180) - fs * 0.5, x2: xa, y2: YF(-180) + fs * 0.5, stroke: 'var(--plot-accent)', 'stroke-width': st.cur }, c2);
  txt(c2, xa + fs * 0.3, YF(-180) - fs * 0.45, 'ω180', { 'font-size': fs, fill: 'var(--plot-text)', 'font-family': ff });
  if (o.cursor !== false) {
    for (const [yt, hgt] of [[m.t, h1], [y2t, h2]]) el('line', { x1: xk, y1: yt, x2: xk, y2: yt + hgt, stroke: 'var(--plot-cursor)', 'stroke-dasharray': st.cdash, 'stroke-width': st.axis }, svg);
    el('circle', { cx: xk, cy: YL(magDb(CUR.w)), r: fs * 0.55, fill: 'none', stroke: 'var(--plot-cursor)', 'stroke-width': st.cur, 'data-nt': 'cursor' }, svg);
    el('circle', { cx: xk, cy: YF(phaseDeg(CUR.w, FAM[CUR.curve].A)), r: fs * 0.55, fill: 'none', stroke: 'var(--plot-cursor)', 'stroke-width': st.cur }, svg);
    txt(svg, xk + fs * 0.6, YL(magDb(CUR.w)) - fs * 0.6, Math.abs(CUR.w - UC.wc) < 1e-9 ? (LANG === 'en' ? 'ωc' : 'ωс') : 'ω', { 'font-size': fs, 'font-weight': 700, fill: 'var(--plot-cursor)', 'font-family': ff });
  }
  if (o.hint) o.hint(svg, X, YL, YF, fs, { l: m.l, t: m.t, pw, h1, y2t, h2 });
}

// Процесс y(t) при A = 0 (для «рядом» итогового макета): a3·y‴ + a2·y″ + a1·y′ + a0·y = K, ступенька, РК4.
function stepResponse(T = 10, dt = 0.002) {
  const a3 = UC.T1 * UC.T2 * UC.T3, a2 = UC.T1 * UC.T2 + UC.T1 * UC.T3 + UC.T2 * UC.T3, a1 = UC.T1 + UC.T2 + UC.T3, a0 = 1 + UC.K;
  const f = z => [z[1], z[2], (UC.K - a0 * z[0] - a1 * z[1] - a2 * z[2]) / a3];
  let z = [0, 0, 0]; const out = [[0, 0]];
  for (let k = 1; k * dt <= T + 1e-9; k++) {
    const k1 = f(z), k2 = f(z.map((v, i) => v + dt / 2 * k1[i])), k3 = f(z.map((v, i) => v + dt / 2 * k2[i])), k4 = f(z.map((v, i) => v + dt * k3[i]));
    z = z.map((v, i) => v + dt / 6 * (k1[i] + 2 * k2[i] + 2 * k3[i] + k4[i])); out.push([k * dt, z[0]]);
  }
  return out;
}
function drawProcess(svg, o = {}) {
  watch(svg, drawProcess, o);
  const { Wd, Ht, fs, ff } = prepSvg(svg);
  const st = plotStyle(svg);
  const m = { l: fs * 3.2, r: fs * 0.8, t: fs * 0.8, b: fs * 2.4 }, pw = Wd - m.l - m.r, ph = Ht - m.t - m.b;
  const X = tt => m.l + tt / 10 * pw, Y = y => m.t + (1.3 - y) / 1.3 * ph;
  const g = el('g', { 'font-size': fs, 'font-family': ff, fill: 'var(--plot-text)' }, svg);
  el('rect', { x: m.l, y: m.t, width: pw, height: ph, fill: 'var(--plot-bg)', stroke: 'var(--plot-frame)' }, g);
  for (let tt = 0; tt <= 10; tt += 2) { el('line', { x1: X(tt), y1: m.t, x2: X(tt), y2: m.t + ph, stroke: 'var(--plot-grid)' }, g); txt(g, X(tt), m.t + ph + fs * 1.2, fix(tt, 0), { 'text-anchor': 'middle' }); }
  const ys = ph > fs * 12 ? 0.2 : 0.4;
  for (let y = 0; y <= 1.3 + 1e-9; y += ys) { el('line', { x1: m.l, y1: Y(y), x2: m.l + pw, y2: Y(y), stroke: 'var(--plot-grid)' }, g); txt(g, m.l - fs * 0.4, Y(y) + fs * 0.35, fix(y, 1), { 'text-anchor': 'end' }); }
  axisLabel(g, m.l + pw, m.t + ph + fs * 2.25, 't', t('u.s'), { 'text-anchor': 'end' });
  txt(g, m.l + pw - fs * 0.4, m.t + fs * 1.2, 'y', { 'text-anchor': 'end', 'font-style': 'italic' });
  for (const k of [0.95, 1.05]) el('line', { x1: m.l, y1: Y(PROC.yinf * k), x2: m.l + pw, y2: Y(PROC.yinf * k), stroke: 'var(--plot-unit)', 'stroke-dasharray': st.udash }, g);
  const pts = stepResponse(); el('polyline', { points: pts.filter((_, i) => i % 5 === 0).map(([tt, y]) => `${X(tt).toFixed(1)},${Y(y).toFixed(1)}`).join(' '), fill: 'none', stroke: curveColor(svg, 0), 'stroke-width': st.lwCur, 'data-nt': 'curve' }, svg);
  const ymax = PROC.yinf * (1 + PROC.sigma / 100);
  el('line', { x1: X(PROC.tmax), y1: Y(PROC.yinf), x2: X(PROC.tmax), y2: Y(ymax), stroke: 'var(--plot-accent)', 'stroke-width': st.ann, 'data-nt': 'annotation' }, svg);
  txt(svg, X(PROC.tmax) + fs * 0.4, Y((ymax + PROC.yinf) / 2), 'σ', { 'font-weight': 700, fill: 'var(--plot-accent)', 'font-size': fs * 1.1, 'font-family': ff });
  el('line', { x1: X(PROC.tr), y1: m.t, x2: X(PROC.tr), y2: m.t + ph, stroke: 'var(--plot-cursor)', 'stroke-dasharray': st.cdash }, svg);
  txt(svg, X(PROC.tr) + fs * 0.4, m.t + fs * 1.2, LANG === 'en' ? 'ts' : 'tр', { 'font-weight': 700, fill: 'var(--plot-cursor)', 'font-size': fs, 'font-family': ff });
}

// ---------- строки курсора и легенда ----------
// Значения курсора: модуль — разомкнутой системы Wраз (на «Частотных» строится Wраз в точке h), а не объекта W.
function cursorParts() {
  const w = CUR.w, A = FAM[CUR.curve].A, [re, im] = Wj(w, A), L = magDb(w), mag = Math.pow(10, L / 20);
  return { a: fmtA(A), w: fmt(w), re: fmt(re), im: fmt(im), mag: Math.abs(mag - 1) < 5e-6 ? fix(1, 4) : fmt(mag), L: Math.abs(L) < 5e-5 ? fix(0, 4) : fmt(L), ph: fmt(phaseDeg(w, A)), wo: t('ind.wopen') };
}
function cursorNyq() { const c = cursorParts(); return `A = ${c.a}  ω = ${c.w} ${t('u.rads')}  Re = ${c.re}  Im = ${c.im}  |${c.wo}| = ${c.mag}  φ = ${c.ph}°`; }
function cursorBode() { const c = cursorParts(); return `A = ${c.a}  ω = ${c.w} ${t('u.rads')}  L = ${c.L} ${t('u.db')}  φ = ${c.ph}°`; }
function capFor(id) { return id === 'process' ? t('w.caption.proc') : id === 'roots' ? t('w.caption.roots') : t('w.caption'); }
// Образец кривой для легенды и таблицы: линия той же толщины, маркер 0,9 радиуса отметки (3,6 px — по высоте образца 12 px).
function swatch(i, w = 34, h = 12) {
  const c = `var(--curve-${i}, var(--c${i}))`, [tag, a] = markerShape(MARK[i], w / 2, h / 2, 3.6), open = a.open; delete a.open;
  const attrs = Object.entries(a).map(([k, v]) => `${k}="${v}"`).join(' ');
  const mk = `<${tag} ${attrs} fill="${open ? 'none' : i === 0 ? c : 'var(--plot-bg)'}" stroke="${c}" stroke-width="${open ? 1.8 : 1.4}" data-nt="marker"/>`;
  return `<svg class="sw" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" aria-hidden="true"><line x1="1" y1="${h / 2}" x2="${w - 1}" y2="${h / 2}" stroke="${c}" stroke-width="${i === 0 ? 'var(--plot-lw-current, 2.3)' : 'var(--plot-lw, 1.7)'}" stroke-dasharray="${DASH[i]}" data-nt="curve"/>${mk}</svg>`;
}
function legendItems() { return FAM.map((f, i) => ({ i, label: `A = ${fmtA(f.A)}`, state: f.cur ? t('lg.cur') : t('lg.held'), g: f.g })); }
// Вывод по знаку γ (UC-04: устойчивы первые три τ, в том числе γ = 1,0752°). Порога «около границы» нет.
function stabWord(g) { return g > 0 ? t('ind.stable') : t('ind.unstable'); }

// ---------- схема (свой рисунок, не копия оригинала) ----------
// f → ⊖(H) → ⊖(G) → R → x (+v) → N → u → W → (+g) → y; G: u → второй сумматор; H: y (+z) → h → первый сумматор.
function schemeSVG(o = {}) {
  const sel = o.sel || 'W';
  const sub = o.sub !== false;
  const k = o.k || 1;                                   // экранный кегль / кегль рисунка (3.4: подписи схемы не мельче 12 px)
  const subY = 2 + 11 * k;                             // подпись под блоком — ниже на высоту своего кегля
  const B = (id, x, y, w, h, label, s) => `<g class="blk${sel === id ? ' sel' : ''}" data-blk="${id}" tabindex="${o.focusable ? 0 : -1}" role="button" aria-label="${id}">`
    + `<rect class="hit" x="${x - 4}" y="${y - 7}" width="${w + 8}" height="${h + 14}" fill="transparent" stroke="none"/><rect data-nt="block" x="${x}" y="${y}" width="${w}" height="${h}" rx="4"/><text x="${x + w / 2}" y="${y + h / 2}" dominant-baseline="central" class="bl">${id}</text>`
    + (sub && s ? `<text x="${x + w / 2}" y="${y + h + subY}" class="bs">${s}</text>` : '') + '</g>';
  const S = (x, y) => `<circle data-nt="line" class="sum" cx="${x}" cy="${y}" r="8"/><path data-nt="line" class="ln" d="M${x - 5.6},${y - 5.6}L${x + 5.6},${y + 5.6}M${x - 5.6},${y + 5.6}L${x + 5.6},${y - 5.6}"/>`;
  const A = (d) => `<path data-nt="line" class="ln ar" d="${d}"/>`;
  const L = (x, y, s, cls = 'lab') => `<text x="${x}" y="${y}" class="${cls}">${s}</text>`;
  const dsep = LANG === 'ru' ? ',' : '.';
  return `<svg class="scheme" viewBox="0 0 475 210" preserveAspectRatio="xMidYMid meet" role="group" aria-label="${t('area.scheme')}" style="--scheme-k:${k.toFixed(3)}">
  <defs><marker id="ah" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0L8,4L0,8Z" class="ah"/></marker></defs>
  ${L(4, 56, 'f', 'lab in')}${A('M14,60H50')}${S(58, 60)}${A('M66,60H95')}${S(103, 60)}${A('M111,60H128')}
  ${B('R', 128, 44, 56, 32, 'R', sub ? 'K/(Tp+1)' : '')}
  ${A('M184,60H222')}<circle class="pt" cx="196" cy="60" r="3"/>${L(191, 50, 'x')}
  ${S(230, 60)}${L(225, 22, 'v', 'lab in')}${A('M230,26V50')}${A('M238,60H252')}
  ${B('N', 252, 44, 50, 32, 'N', sub ? '—' : '')}
  ${A('M302,60H340')}<circle class="pt" cx="318" cy="60" r="3"/>${L(313, 50, 'u')}
  ${B('W', 340, 44, 56, 32, 'W', sub ? `e⁻ᴬᵖ/(…)` : '')}
  ${A('M396,60H414')}${S(422, 60)}${L(417, 22, 'g', 'lab in')}${A('M422,26V50')}${A('M430,60H470')}${L(458, 50, 'y')}
  <path data-nt="line" class="ln" d="M318,60V118H262"/>${B('G', 206, 104, 56, 28, 'G', '')}${A('M206,118H103V70')}${L(93, 92, '−', 'sg')}
  <path data-nt="line" class="ln" d="M448,60V178H318"/>${S(310, 178)}${L(334, 207, 'z', 'lab in')}${A('M330,203H310V188')}
  ${A('M302,178H262')}${B('H', 206, 164, 56, 28, 'H', '')}${A('M206,178H58V70')}<circle class="pt" cx="170" cy="178" r="3"/>${L(165, 170, 'h')}${L(46, 92, '−', 'sg')}
  </svg>`;
}

// ---------- каркасы других вкладок ----------
const TABS = ['system', 'roots', 'routh', 'freq', 'process', 'minimum', 'analysis'];
// поля полосы настроек: [ключ подписи, значение, ширина в знаках, вид]
function tabSettings(id) {
  const n = (x, s = 5) => fmt(x, s);
  switch (id) {
    case 'system': return [['set.open', 'h', 3, 'seg:h|x']];
    case 'roots': return [['set.view', t('view.locus'), 0, 'seg2:view.locus|view.rtable'], ['set.by', 'K', 3, 'select'], ['K ' + t('set.from'), n(1, 1), 4], [t('set.to'), n(12, 2), 4], [t('set.step'), n(1, 1), 4], ['set.whose', t('set.closed'), 9, 'select']];
    case 'routh': return [['set.view', '', 0, 'seg2:view.routh|view.hurwitz'], ['A ' + t('set.from'), '', 4], [t('set.to'), '', 4], [t('set.step'), '', 4], ['B ' + t('set.from'), '', 4], [t('set.to'), '', 4], [t('set.step'), '', 4]];
    case 'process': return [['set.second', 'u', 3, 'select'], ['set.tto', n(10, 2), 4], ['set.yfrom', n(-0.5, 2), 4], [t('set.to'), n(2, 1), 4]];
    case 'minimum': return [['A ' + t('set.from'), n(0, 1), 4], [t('set.to'), n(0.35, 2), 4], [t('set.step'), n(0.05, 1), 4], ['set.treg', n(20, 2), 4], ['set.cd', '', 0, 'note'], ['set.count', 'F9', 0, 'button']];
    case 'analysis': return [['set.kind', t('an.3'), 16, 'select'], ['set.open', 'h', 3, 'seg:h|x']];
    default: return [];
  }
}
function sketch(id) {
  const S = (inner, vb = '0 0 400 220') => `<svg class="sk" viewBox="${vb}" preserveAspectRatio="xMidYMid meet" aria-hidden="true">${inner}</svg>`;
  const ax = '<path class="ska" d="M20,200H390M40,10V210"/>';
  switch (id) {
    // Годограф по K в равном масштабе (40 px на единицу по обеим осям, начало координат — (340; 150)).
    // Полюсы −0,855; −1,370; −2,703; точка схода −1,092; центр асимптот −1,642; асимптоты ±60° и 180°; выход на мнимую ось ±j2,680 при Kкр = 10,185.
    case 'roots': return S('<path class="ska" d="M10,150H392M340,4V296"/><path class="skb" d="M274.3,150L362,-2M274.3,150L362,302"/><path class="skc" d="M10,150H231.9M285.2,150H305.8M296.3,150C296,118 322,70 340,42.8L356,14M296.3,150C296,182 322,230 340,257.2L356,286"/><path class="skx" d="M225.9,144l12,12m0-12l-12,12M279.2,144l12,12m0-12l-12,12M299.8,144l12,12m0-12l-12,12"/><circle class="skc" cx="340" cy="42.8" r="4"/><circle class="skc" cx="340" cy="257.2" r="4"/>', '0 0 400 300');
    case 'routh': { let s = ''; for (let r = 0; r < 6; r++) for (let c = 0; c < 9; c++) s += `<rect class="${(r * 9 + c) % 7 < 4 ? 'skf' : 'ske'}" x="${30 + c * 38}" y="${20 + r * 30}" width="34" height="26"/>`; return S(s); }
    case 'process': { let d = 'M40,200'; for (let i = 0; i <= 340; i += 4) { const tt = i / 340 * 10; const y = 1 - Math.exp(-0.4 * tt) * (Math.cos(1.93 * tt) + 0.2 * Math.sin(1.93 * tt)); d += `L${40 + i},${200 - y * 120}`; } return S(ax + '<path class="skb" d="M40,74H390M40,86H390"/>' + `<path class="skc" d="${d}"/>`); }
    case 'minimum': { let s = ax; for (let k = 0; k < 5; k++) { let d = 'M40,40'; for (let i = 0; i <= 340; i += 10) d += `L${40 + i},${40 + 150 * (1 - Math.exp(-i / (40 + 30 * k)))}`; s += `<path class="skc" style="opacity:${1 - k * 0.15}" d="${d}"/>`; } return S(s); }
    case 'analysis': return S('<rect class="ske" x="10" y="10" width="110" height="200"/>' + [0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map(i => `<rect class="${i === 2 ? 'skf' : 'skl'}" x="16" y="${16 + i * 19}" width="98" height="14"/>`).join('') + '<path class="ska" d="M140,190H390M160,10V200"/><path class="skc" d="M170,30C230,60 260,150 380,180"/><rect class="ske" x="140" y="196" width="250" height="0"/>');
    default: return '';
  }
}
function sysFormulas() {
  const n = (x, s = 6) => fmt(x, s);
  return [
    ['W(p)', `e<sup>−Ap</sup> / ((${n(0.73, 2)}p + 1)(${n(0.37, 2)}p + 1))`],
    ['R(p)', `${n(4.07396)} / (${n(1.17, 3)}p + 1)`],
    ['H(p)', '1'], ['G(p)', '0'], ['N', LANG === 'ru' ? 'нет (линейная)' : 'none (linear)'],
    ['W<sub>раз</sub>(p)'.replace('раз', LANG === 'ru' ? 'раз' : 'open'), 'R·W·H'],
    ['D(p)', `${n(0.316017)}p³ + ${fmt(1.5571)}p² + ${n(2.27, 3)}p + 1 + ${n(4.07396)}·e<sup>−Ap</sup>`],
  ];
}
function tabIndicators(id) {   // [подпись, значение] для каркасов
  switch (id) {
    case 'system': return [[t('w.sys.order'), t('w.sys.stable')], ['Φ(0)', fmt(ROOTS.phi0)]];
    case 'roots': return [[t('ind.eta'), fmt(ROOTS.eta)], [t('ind.mu'), fmt(ROOTS.mu)], ['p₁', fmt(ROOTS.r1)], ['p₂,₃', `${fmt(ROOTS.re)} ± j${fmt(ROOTS.im)}`], [t('ind.kcr'), fmt(10.1849)], [t('ind.wcr') + ', ' + t('u.rads'), fmt(2.6801)]];
    case 'routh': return [['', t('w.state.grid')]];
    case 'process': return [[t('ind.sigma'), fmt(PROC.sigma) + ' %'], [t('ind.tr'), fmt(PROC.tr) + ' ' + t('u.s')], [t('ind.yinf'), fmt(PROC.yinf)]];
    case 'minimum': return [['', t('w.state.min')]];
    case 'analysis': return [['', t('w.state.choose')]];
    default: return [];
  }
}

const MORE_ICON = '<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><circle cx="3" cy="8" r="1.4"/><circle cx="8" cy="8" r="1.4"/><circle cx="13" cy="8" r="1.4"/></svg>';
// Полоса настроек — одна строка; что не помещается, уходит в «⋯» (3.2 §2.1). Сначала элементы с data-opt по возрастанию,
// потом остальные с конца. Имена скрытого — в подсказке «⋯».
function fitBars(root) {
  // Строка курсора и легенда тоже в одну строку: сначала уходят второстепенные части (data-opt), числа курсора остаются.
  for (const bar of root.querySelectorAll('.cbar, .legend')) {
    const over = () => bar.scrollWidth > bar.clientWidth + 1;
    for (const e of [...bar.querySelectorAll('[data-opt]')].sort((a, b) => a.dataset.opt - b.dataset.opt)) { if (!over()) break; e.style.display = 'none'; }
  }
  for (const bar of root.querySelectorAll('.setbar')) {
    let more = bar.querySelector('.more');
    if (!more) { bar.insertAdjacentHTML('beforeend', `<button class="ib more" aria-label="${t('cmd.more')}" title="${t('cmd.more')}">${MORE_ICON}</button>`); more = bar.querySelector('.more'); }
    const hidden = [], over = () => bar.scrollWidth > bar.clientWidth + 1;
    const opt = [...bar.querySelectorAll('[data-opt]')].sort((a, b) => a.dataset.opt - b.dataset.opt);
    for (const e of opt) {
      if (!over()) break;
      if (e.dataset.short) { e.title = e.textContent; e.textContent = e.dataset.short; continue; }   // подпись поля остаётся видимой, короче
      e.style.display = 'none'; hidden.push(e.textContent.trim());
    }
    const kids = [...bar.children].filter(e => e !== more && !e.dataset.opt);
    while (over() && kids.length > 1) { const e = kids.pop(); e.style.display = 'none'; hidden.push(e.textContent.trim() || e.getAttribute('aria-label') || ''); }
    if (hidden.length) { more.title = t('cmd.more') + ': ' + hidden.filter(Boolean).join(', '); more.setAttribute('aria-label', more.title); }
  }
}
// ---------- общий запуск ----------
function applyI18n(root = document) {
  document.documentElement.lang = LANG;
  root.querySelectorAll('[data-t]').forEach(e => { e.textContent = t(e.dataset.t); });
  root.querySelectorAll('[data-tt]').forEach(e => { e.title = t(e.dataset.tt); });
  root.querySelectorAll('[data-n]').forEach(e => { e.textContent = fmt(parseFloat(e.dataset.n), parseInt(e.dataset.sig || '5', 10)); });
  root.querySelectorAll('[data-lang]').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.lang === LANG)));
}
function setLang(l) { LANG = l; render(); }
function onTablistKeys(list, select) {
  list.addEventListener('keydown', e => {
    const tabs = [...list.querySelectorAll('[role=tab]')], i = tabs.indexOf(document.activeElement);
    if (i < 0) return;
    let j = null;
    if (e.key === 'ArrowRight') j = (i + 1) % tabs.length; else if (e.key === 'ArrowLeft') j = (i - 1 + tabs.length) % tabs.length;
    else if (e.key === 'Home') j = 0; else if (e.key === 'End') j = tabs.length - 1;
    if (j !== null) { e.preventDefault(); tabs[j].focus(); select(tabs[j].dataset.tab); }
  });
}
let RZ = null;
window.addEventListener('resize', () => { clearTimeout(RZ); RZ = setTimeout(() => render(), 60); });
document.addEventListener('click', e => { const b = e.target.closest('[data-lang]'); if (b) setLang(b.dataset.lang); });
// Для снимка с фокусом: ?focus=<селектор> ставит фокус с клавиатуры на элемент после загрузки.
window.addEventListener('load', () => { const f = P.get('focus'); if (f) { const e = document.querySelector(f); if (e) e.focus({ focusVisible: true }); } });
// Рамка фокуса на диаграмме — внутри поля, чтобы её не обрезал overflow.
document.head.insertAdjacentHTML('beforeend', '<style>svg[tabindex]:focus-visible{outline:3px solid var(--color-focus, var(--focus));outline-offset:-3px;border-radius:4px}</style>');
// ?audit=1 — проверка по отрисованному экрану (WCAG 2.2: 1.4.3, 1.4.11, 2.5.8). Итог — в <pre id="audit"> (читает audit.py).
// С 3.4 (R-3.3-22): фон под текстом берётся из стопки элементов под точкой (document.elementsFromPoint), с заливками фигур SVG,
// прозрачностью цвета и opacity элемента и предков; невидимый текст (перекрыт, обрезан, opacity 0) не считается;
// выключенные элементы (WCAG их не нормирует) считаются отдельно. Нетекстовые элементы: рамки полей и кнопок, дорожка
// и ползунок переключателя, отметка выбранной вкладки и сегмента, значки без текста, рамка фокуса каждого элемента,
// кривые, маркеры, оси, курсор и линии схемы (data-nt) — не меньше 3 : 1 к соседнему цвету.
function auditScreen() {
  const rgb = c => {
    const m = (c || '').match(/-?[\d.]+(e-?\d+)?/g); if (!m || c === 'transparent' || c === 'none') return [0, 0, 0, 0];
    const v = m.map(Number);
    if (c.startsWith('color(')) return [v[0] * 255, v[1] * 255, v[2] * 255, v[3] === undefined ? 1 : v[3]];
    return [v[0], v[1], v[2], v[3] === undefined ? 1 : v[3]];
  };
  const lin = v => { v /= 255; return v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); };
  const lum = ([r, g, b]) => 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
  const mix = (f, b) => { const a = f[3] === undefined ? 1 : f[3]; return [0, 1, 2].map(i => f[i] * a + b[i] * (1 - a)); };
  const ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  const cs = e => getComputedStyle(e);
  const opac = e => { let o = 1; for (let n = e; n && n.nodeType === 1; n = n.parentElement) o *= parseFloat(cs(n).opacity); return o; };
  const isSvgShape = e => e instanceof SVGGeometryElement;
  // Цвет, которым слой закрашивает точку (x, y), или null.
  function paint(e, x, y) {
    const st = cs(e), o = opac(e);
    if (!(e instanceof SVGElement) || e.tagName.toLowerCase() === 'svg' || e instanceof SVGForeignObjectElement) {
      const c = rgb(st.backgroundColor); return c[3] > 0 ? [c[0], c[1], c[2], c[3] * o] : null;
    }
    if (!isSvgShape(e)) return null;
    let pt; try { const m = e.getScreenCTM().inverse(); pt = new DOMPoint(x, y).matrixTransform(m); } catch (_) { return null; }
    if (st.fill !== 'none' && !st.fill.startsWith('url') && e.isPointInFill(pt)) { const c = rgb(st.fill); return [c[0], c[1], c[2], c[3] * parseFloat(st.fillOpacity) * o]; }
    // Тонкие линии (кривые, сетка) — не фон: текст поверх линии читается по полю вокруг неё.
    if (st.stroke !== 'none' && parseFloat(st.strokeWidth) >= 3 && e.isPointInStroke(pt)) { const c = rgb(st.stroke); return [c[0], c[1], c[2], c[3] * parseFloat(st.strokeOpacity) * o]; }
    return null;
  }
  function canvasColor() {
    for (const n of [document.documentElement, document.body]) { const c = rgb(cs(n).backgroundColor); if (c[3] > 0) return c.slice(0, 3); }
    return matchMedia('(prefers-color-scheme: dark)').matches ? [18, 18, 18] : [255, 255, 255];
  }
  // Фон под точкой без самого элемента `self` (и без всего, что над ним); includeSelf — с заливкой самого элемента.
  function bgAt(x, y, self, includeSelf) {
    const stack = document.elementsFromPoint(x, y);
    let i = self ? stack.indexOf(self) : -1;
    if (self && i < 0 && self instanceof SVGElement && self.ownerSVGElement && !(self instanceof SVGGeometryElement || self instanceof SVGTextContentElement)) {
      i = stack.indexOf(self.ownerSVGElement); includeSelf = true;   // <g> в стопку не попадает: берём его <svg>
    }
    if (self && i < 0) return null;                          // элемента в точке не видно: перекрыт или обрезан
    const below = stack.slice(i < 0 ? 0 : includeSelf ? i : i + 1).reverse();
    let bg = canvasColor();
    for (const l of below) { const c = paint(l, x, y); if (c && c[3] > 0) bg = mix(c, bg); }
    return bg;
  }
  const keep = document.createElement('style'); keep.textContent = '*{pointer-events:auto!important}'; document.head.appendChild(keep);
  const res = { text: 0, textFail: [], hidden: 0, disabled: 0, nonText: 0, nonTextFail: [], focus: 0, focusFail: [], targets: 0, small: [], smallText: [] };
  const MIN_FONT = 12;   // 3.4: наименьший кегль на экране — --font-size-sm (R-3.4-1)
  const isLarge = st => { const size = parseFloat(st.fontSize), bold = parseInt(st.fontWeight, 10) >= 700; return size >= 24 || (bold && size >= 18.66); };
  // Проверка одного «текста» по точкам: fg — цвет текста, e — элемент, includeSelf — фон самого элемента под текстом.
  function textCheck(label, fg, e, rects, includeSelf, st, scale = 1) {
    let worst = Infinity, seen = false;
    for (const r of rects) for (const [fx, fy] of [[0.5, 0.5], [0.2, 0.5], [0.8, 0.5]]) {
      const x = r.left + r.width * fx, y = r.top + r.height * fy;
      if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) continue;
      const bg = bgAt(x, y, e, includeSelf); if (!bg) continue;
      seen = true; worst = Math.min(worst, ratio(mix(fg, bg), bg));
    }
    if (!seen) { res.hidden++; return; }
    if (disabled(e)) { res.disabled++; return; }
    res.text++;
    if (worst < (isLarge(st) ? 3 : 4.5)) res.textFail.push(`${label.slice(0, 30)} ${worst.toFixed(2)}`);
    const px = parseFloat(st.fontSize) * scale;
    if (px < MIN_FONT - 0.05) res.smallText.push(`${label.slice(0, 24)} ${px.toFixed(1)}px`);
  }
  const disabled = e => !!e.closest(':disabled, [aria-disabled=true]');
  // --- 1.4.3: текст ---
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const e = n.parentElement; if (!e || !n.textContent.trim() || e.closest('#audit, script, style, title')) continue;
    const st = cs(e); if (st.visibility === 'hidden' || st.display === 'none') continue;
    const o = opac(e); if (o === 0) { res.hidden++; continue; }
    const svgText = e instanceof SVGElement;
    let rects; if (svgText) rects = [e.getBoundingClientRect()]; else { const r = document.createRange(); r.selectNodeContents(n); rects = [...r.getClientRects()]; }
    rects = rects.filter(r => r.width > 0.5 && r.height > 0.5);
    let fg; if (svgText) { if (!st.fill || st.fill === 'none' || st.fill.startsWith('url')) continue; fg = rgb(st.fill); fg[3] *= parseFloat(st.fillOpacity); } else fg = rgb(st.color);
    fg[3] = (fg[3] === undefined ? 1 : fg[3]) * o;
    // кегль на экране: у SVG — с масштабом рисунка (схема сжимается под колонку)
    let scale = 1; if (svgText) { const m = e.getScreenCTM(); if (m) scale = Math.hypot(m.a, m.b); }
    textCheck(n.textContent.trim(), fg, e, rects, !svgText, st, scale);
  }
  // Значения полей ввода — не текстовые узлы, но это главные числа экрана (R-3.4-3)
  for (const e of document.querySelectorAll('input:not([type=hidden]):not([type=checkbox]):not([type=radio]), textarea')) {
    const v = (e.value || e.placeholder || '').trim(); if (!v) continue;
    const st = cs(e); if (st.visibility === 'hidden' || st.display === 'none') continue;
    const fg = rgb(e.value ? st.color : getComputedStyle(e, '::placeholder').color); fg[3] = (fg[3] === undefined ? 1 : fg[3]) * opac(e);
    const r = e.getBoundingClientRect(); if (!r.width || !r.height) continue;
    textCheck('[поле] ' + v, fg, e, [r], true, st);
  }
  // Текст из content: у ::before и ::after (знак «!» ошибки поля и т. п.)
  for (const e of document.body.querySelectorAll('*')) {
    if (e.closest('#audit, script, style')) continue;
    for (const pe of ['::before', '::after']) {
      const ps = getComputedStyle(e, pe), c = ps.content;
      if (!c || c === 'none' || c === 'normal' || !/^["'].*\S.*["']$/.test(c)) continue;
      if (ps.display === 'none' || ps.visibility === 'hidden') continue;
      const r = e.getBoundingClientRect(); if (!r.width || !r.height) continue;
      const fg = rgb(ps.color); fg[3] = (fg[3] === undefined ? 1 : fg[3]) * opac(e);
      const own = rgb(ps.backgroundColor);
      const pt = [r.left + Math.min(r.width, parseFloat(ps.width) || 8) / 2, r.top + r.height / 2];
      let bg = bgAt(pt[0], pt[1], e, true); if (!bg) { res.hidden++; continue; }
      if (own[3] > 0) bg = mix(own, bg);
      if (disabled(e)) { res.disabled++; continue; }
      res.text++; const k = ratio(mix(fg, bg), bg);
      if (k < (isLarge(ps) ? 3 : 4.5)) res.textFail.push(`[${pe} ${c.slice(1, -1)}] ${k.toFixed(2)}`);
      if (parseFloat(ps.fontSize) < MIN_FONT - 0.05) res.smallText.push(`[${pe}] ${parseFloat(ps.fontSize).toFixed(1)}px`);
    }
  }
  // --- 1.4.11: нетекстовые элементы ---
  const center = e => { const r = e.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2, r]; };
  const visible = e => { const [x, y, r] = center(e); return r.width > 0 && r.height > 0 && x >= 0 && y >= 0 && x < innerWidth && y < innerHeight && cs(e).visibility !== 'hidden'; };
  function nt(e, what, c, against) {
    if (!against) return; res.nonText++;
    const k = ratio(mix(c, against), against);
    if (k < 3) res.nonTextFail.push(`${what} «${(e.textContent || e.getAttribute('aria-label') || e.tagName).trim().slice(0, 20)}» ${k.toFixed(2)}`);
  }
  const outerBg = e => { const [x, y] = center(e); return bgAt(x, y, e, false); };
  const ownBg = e => { const [x, y] = center(e); return bgAt(x, y, e, true); };
  // рамка обязательна: поля, списки, кнопки с рамкой, сегменты, «i»
  for (const e of document.querySelectorAll('input:not([type=hidden]):not(.palette input), select, textarea, .tsel, .pill, .seg, .btn, .info, .num, .pal')) {
    if (!visible(e) || disabled(e)) continue;
    const st = cs(e), bw = parseFloat(st.borderTopWidth) || parseFloat(st.borderLeftWidth), bc = rgb(st.borderTopColor || st.borderLeftColor);
    const out = outerBg(e); if (!out) continue;
    const own = ownBg(e), byBorder = bw >= 1 && ratio(mix(bc, out), out) >= 3, byFill = own && ratio(own, out) >= 3;
    res.nonText++; if (!byBorder && !byFill) res.nonTextFail.push(`рамка ${e.className || e.tagName} ${bw ? ratio(mix(bc, out), out).toFixed(2) : 'нет'}`);
  }
  // переключатель: дорожка к фону и ползунок к дорожке
  for (const e of document.querySelectorAll('[role=switch]')) {
    const tr = e.querySelector('.sw2'); if (!tr || !visible(tr) || disabled(e)) continue;
    const [x, y] = center(tr), out = bgAt(x, y, tr, false), trc = rgb(cs(tr).backgroundColor);
    const bs = cs(tr).boxShadow, inset = bs.includes('inset') ? bs.match(/rgba?\([^)]*\)|color\([^)]*\)/) : null;
    nt(e, 'дорожка', inset ? rgb(inset[0]) : trc, out);   // у полой дорожки (контрастная тема) граница — кольцо box-shadow
    const th = rgb(getComputedStyle(tr, '::after').backgroundColor); nt(e, 'ползунок', th, mix(trc, out || [255, 255, 255]));
  }
  // выбранная вкладка — подчёркивание; нажатый сегмент — заливка к соседнему фону
  for (const e of document.querySelectorAll('[role=tab][aria-selected=true]')) if (visible(e)) nt(e, 'вкладка', rgb(cs(e).borderBottomColor), outerBg(e));
  for (const e of document.querySelectorAll('.seg [aria-pressed=true]')) if (visible(e)) { const o = outerBg(e.parentElement); const sib = [...e.parentElement.children].find(b => b !== e && b.getAttribute('aria-pressed') !== 'true'); nt(e, 'сегмент', ownBg(e), sib ? ownBg(sib) : o); }
  // значки без текста
  for (const e of document.querySelectorAll('button, [role=button]')) {
    if (!visible(e) || disabled(e) || e.textContent.trim() || !e.querySelector('svg')) continue;
    nt(e, 'значок', rgb(cs(e).color), ownBg(e));
  }
  // графика: кривые, маркеры, оси, курсор, точка (−1; j0), линии схемы
  for (const e of document.querySelectorAll('[data-nt]')) {
    const r = e.getBoundingClientRect(); if (!r.width && !r.height) continue;
    if (r.right < 0 || r.bottom < 0 || r.left > innerWidth || r.top > innerHeight) continue;
    const st = cs(e), o = opac(e);
    // Фигура видна по обводке или по заливке: берётся та, что контрастнее к фону (полый маркер — по обводке).
    const paints = [];
    if (st.stroke !== 'none' && parseFloat(st.strokeWidth) > 0) { const c = rgb(st.stroke); c[3] *= o * parseFloat(st.strokeOpacity); paints.push(c); }
    if (st.fill !== 'none' && !st.fill.startsWith('url') && e.tagName.toLowerCase() !== 'line' && e.tagName.toLowerCase() !== 'polyline') { const c = rgb(st.fill); c[3] *= o * parseFloat(st.fillOpacity); paints.push(c); }
    if (!paints.length) continue;
    const sv = e.ownerSVGElement; const bgc = sv && sv.dataset.bg ? rgb(sv.dataset.bg) : null;
    let against = bgc ? bgc.slice(0, 3) : null;
    if (!against) { const [x, y] = center(sv || e); against = bgAt(x, y, sv || e, false) || bgAt(x, y, null); }   // фон под рисунком, без его собственных фигур
    if (e.dataset.nt === 'block') { const f = rgb(st.fill); const inner = mix(f, against); against = ratio(paints[0], against) < ratio(paints[0], inner) ? against : inner; paints.length = 1; }
    const c = paints.reduce((best, p) => ratio(mix(p, against), against) > ratio(mix(best, against), against) ? p : best);
    nt(e, e.dataset.nt, c, against);
  }
  // рамка фокуса: каждый элемент в порядке Tab получает фокус с клавиатуры
  const was = document.activeElement;
  for (const e of document.querySelectorAll('button, input, select, a[href], [tabindex="0"], [role=tab][tabindex="0"]')) {
    if (!visible(e) || disabled(e)) continue;
    e.focus({ focusVisible: true, preventScroll: true }); if (document.activeElement !== e) continue;
    const st = cs(e); res.focus++;
    const ow = parseFloat(st.outlineWidth), oc = rgb(st.outlineColor), on = st.outlineStyle !== 'none' && ow >= 2;
    let adj = ownBg(e); const ring = st.boxShadow.match(/(rgba?\([^)]*\)|color\([^)]*\)) 0px 0px 0px [3-9]px inset|inset 0px 0px 0px [3-9]px (rgba?\([^)]*\))/);
    if (ring) adj = rgb(ring[1] || ring[2]).slice(0, 3);
    let k = on && adj ? ratio(mix(oc, adj), adj) : 0;
    if (!on && e.parentElement && e.parentElement.matches(':focus-within')) {   // рамка у обёртки (поле палитры команд)
      const ps = cs(e.parentElement), pa = ownBg(e.parentElement);
      if (ps.outlineStyle !== 'none' && parseFloat(ps.outlineWidth) >= 2 && pa) k = ratio(mix(rgb(ps.outlineColor), pa), pa);
    }
    if (e instanceof SVGElement && e.querySelector && e.querySelector('rect.hit')) {   // блок схемы: рамка — обводка невидимого прямоугольника
      const h = e.querySelector('rect.hit'); const hs = cs(h); k = hs.stroke !== 'none' ? ratio(rgb(hs.stroke), outerBg(e) || [255, 255, 255]) : 0;
    }
    if (k < 3) res.focusFail.push(`${(e.textContent || e.getAttribute('aria-label') || e.tagName).trim().slice(0, 20)} ${k.toFixed(2)}`);
  }
  if (was && was.focus) was.focus(); else document.activeElement && document.activeElement.blur();
  keep.remove();
  // --- 2.5.8: мишени ---
  for (const e of document.querySelectorAll('button, input, select, a[href], [role=switch], [role=tab], [tabindex="0"]')) {
    const r = e.getBoundingClientRect(); if (!r.width || !r.height) continue; res.targets++;
    if (r.width < 24 || r.height < 24) res.small.push(`${(e.textContent || e.value || e.getAttribute('aria-label') || e.tagName).trim().slice(0, 24)} ${Math.round(r.width)}×${Math.round(r.height)}`);
  }
  // Обрезка содержимого полос (3.2: полоса — одна строка, лишнее — в «⋯»; подписи не обрезаются)
  res.overflow = [];
  for (const e of document.querySelectorAll('.setbar, .cbar, .legend, .tabs, .toolbar, .cmdbar')) {
    if (e.offsetParent && e.scrollWidth > e.clientWidth + 1) res.overflow.push(`${e.className.split(' ')[0]} ${e.scrollWidth}/${e.clientWidth}`);
  }
  res.layout = {};
  for (const sel of ['.menubar', '.cmdbar', '.toolbar', '.top', '.status', '.panel', '.left', '.rail', '.task', '.ind', '.right', '.tabs', '.setbar', '.cbar', '.legend', 'svg.scheme']) {
    const e = document.querySelector(sel); if (e) { const r = e.getBoundingClientRect(); res.layout[sel] = Math.round(r.width) + '×' + Math.round(r.height); }
  }
  res.forced = matchMedia('(forced-colors: active)').matches;
  const pre = document.createElement('pre'); pre.id = 'audit'; pre.hidden = true; pre.textContent = JSON.stringify(res); document.body.appendChild(pre);
}
window.addEventListener('load', () => { if (P.get('audit') === '1') setTimeout(auditScreen, 50); });
// ===== конец общей части =====
