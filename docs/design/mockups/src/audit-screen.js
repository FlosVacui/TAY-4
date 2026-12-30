// Проверка по отрисованному экрану (WCAG 2.2: 1.4.3, 1.4.11, 2.5.8), правила — 3.4, раздел 12. Экземпляр один: в макеты его
// вставляет build.py, на страницах программы запускает app/tests/e2e/audit.spec.ts. Внешнего здесь ничего нет.
// `where` — чем страница отличается от макетов: `skip` — чего не смотреть, `bordered` — у чего обязана быть рамка,
// `contrast: false` — без цвета и рамок: он от размера окна не зависит. `app` — ещё и обрезанный текст, и кнопки с полями без имени: макеты этого не обещали. В `found` у каждого нарушения —
// место: по нему сверяют список исключений.
// С 3.4 (R-3.3-22): фон под текстом берётся из стопки элементов под точкой (document.elementsFromPoint), с заливками фигур SVG,
// прозрачностью цвета и opacity элемента и предков; невидимый текст (перекрыт, обрезан, opacity 0) не считается;
// выключенные элементы (WCAG их не нормирует) считаются отдельно. Нетекстовые элементы: рамки полей и кнопок, дорожка
// и ползунок переключателя, отметка выбранной вкладки и сегмента, значки без текста, рамка фокуса каждого элемента,
// кривые, маркеры, оси, курсор и линии схемы (data-nt) — не меньше 3 : 1 к соседнему цвету.
function auditScreen({
  skip = '#audit',
  bordered = 'input:not([type=hidden]):not(.palette input), select, textarea, .tsel, .pill, .seg, .btn, .info, .num, .pal',
  contrast = true,
  app = false,
} = {}) {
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
  // Плавная смена темы не должна попасть в замер на полпути
  for (const a of document.getAnimations()) try { a.finish(); } catch (_) { a.cancel(); }   // у бесконечной конца нет
  const seenOpacity = new Map();
  const opac = e => {
    if (!e || e.nodeType !== 1) return 1;
    let o = seenOpacity.get(e);
    if (o === undefined) { o = parseFloat(cs(e).opacity) * opac(e.parentElement); seenOpacity.set(e, o); }
    return o;
  };
  const isSvgShape = e => e instanceof SVGGeometryElement;
  // Цвет, которым слой закрашивает точку (x, y), или null.
  let fills = new Map();
  function paint(e, x, y) {
    if (!(e instanceof SVGElement) || e.tagName.toLowerCase() === 'svg' || e instanceof SVGForeignObjectElement) {
      let own = fills.get(e);   // заливка HTML от точки не зависит
      if (own === undefined) { const c = rgb(cs(e).backgroundColor); own = c[3] > 0 ? [c[0], c[1], c[2], c[3] * opac(e)] : null; fills.set(e, own); }
      return own;
    }
    if (!isSvgShape(e)) return null;
    const st = cs(e), o = opac(e);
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
  // Чужой — не предок, не потомок и не сосед по тому же рисунку
  const alien = (l, self) => !self.contains(l) && !l.contains(self) && !(self.ownerSVGElement && self.ownerSVGElement === l.ownerSVGElement);
  // Фон под точкой без самого элемента `self` (и без всего, что над ним); includeSelf — с заливкой самого элемента.
  function bgAt(x, y, self, includeSelf) {
    const stack = document.elementsFromPoint(x, y);
    let i = self ? stack.indexOf(self) : -1;
    if (self && i < 0 && self instanceof SVGElement && self.ownerSVGElement && !(self instanceof SVGGeometryElement || self instanceof SVGTextContentElement)) {
      i = stack.indexOf(self.ownerSVGElement); includeSelf = true;   // <g> в стопку не попадает: берём его <svg>
    }
    if (self && i < 0) return null;                          // элемента в точке не видно: обрезан или под диалогом
    if (self && stack.slice(0, i).some(l => alien(l, self) && (paint(l, x, y)?.[3] ?? 0) > 0.95)) return null;   // закрыт чужим слоем
    const below = stack.slice(i < 0 ? 0 : includeSelf ? i : i + 1).reverse();
    let bg = canvasColor();
    for (const l of below) { const c = paint(l, x, y); if (c && c[3] > 0) bg = mix(c, bg); }
    return bg;
  }
  const keep = new CSSStyleSheet(); keep.replaceSync('*{pointer-events:auto!important}'); document.adoptedStyleSheets.push(keep);
  const res = { text: 0, textFail: [], hidden: 0, disabled: 0, nonText: 0, nonTextFail: [], focus: 0, focusFail: [], targets: 0, unseen: [], small: [], smallText: [], found: [] };
  const skipped = e => !!e.closest(skip);
  // Место: область или часть окна и сам элемент. Классы Svelte с хешем не годятся: они меняются.
  const placeOf = e => {
    const zone = e.closest('[data-area]')?.dataset.area ?? e.closest('[data-part]')?.dataset.part ?? 'page';
    if (e.closest('.katex')) return `${zone} katex`;
    const own = [...e.classList].find(c => !c.startsWith('svelte-'));
    return `${zone} ${e.getAttribute('role') ?? e.tagName.toLowerCase()}${own ? '.' + own : ''}`;
  };
  const bad = (rule, e, text) => { res[rule].push(text); res.found.push({ rule, place: placeOf(e), text }); };
  const MIN_FONT = 12;   // 3.4: наименьший кегль на экране — --font-size-sm (R-3.4-1)
  const isLarge = st => { const size = parseFloat(st.fontSize), bold = parseInt(st.fontWeight, 10) >= 700; return size >= 24 || (bold && size >= 18.66); };
  // Проверка одного «текста» по точкам: fg — цвет текста, e — элемент, includeSelf — фон самого элемента под текстом.
  function textCheck(label, fg, e, rects, includeSelf, st, scale = 1) {
    // Кегль от места не зависит: проверяется и то, что ушло за край прокрутки. Так число нарушений одно на всех системах
    const px = parseFloat(st.fontSize) * scale;
    if (rects.length && px < MIN_FONT - 0.05 && !disabled(e)) bad('smallText', e, `${label.slice(0, 24)} ${px.toFixed(1)}px`);
    let worst = Infinity, seen = false;
    // Одному знаку хватает центра: до краёв от него несколько точек
    for (const r of rects) for (const [fx, fy] of r.width < 16 ? [[0.5, 0.5]] : [[0.5, 0.5], [0.2, 0.5], [0.8, 0.5]]) {
      const x = r.left + r.width * fx, y = r.top + r.height * fy;
      if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) continue;
      const bg = bgAt(x, y, e, includeSelf); if (!bg) continue;
      seen = true; worst = Math.min(worst, ratio(mix(fg, bg), bg));
    }
    if (!seen) { res.hidden++; return; }
    if (disabled(e)) { res.disabled++; return; }
    res.text++;
    if (worst < (isLarge(st) ? 3 : 4.5)) bad('textFail', e, `${label.slice(0, 30)} ${worst.toFixed(2)}`);
  }
  const disabled = e => !!e.closest(':disabled, [aria-disabled=true]');
  const center = e => { const r = e.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2, r]; };
  const visible = e => { const [x, y, r] = center(e); return !skipped(e) && r.width > 0 && r.height > 0 && x >= 0 && y >= 0 && x < innerWidth && y < innerHeight && cs(e).visibility !== 'hidden'; };
  function nt(e, what, c, against) {
    if (!against) return; res.nonText++;
    const k = ratio(mix(c, against), against);
    if (k < 3) bad('nonTextFail', e, `${what} «${(e.textContent || e.getAttribute('aria-label') || e.tagName).trim().slice(0, 20)}» ${k.toFixed(2)}`);
  }
  const outerBg = e => { const [x, y] = center(e); return bgAt(x, y, e, false); };
  const ownBg = e => { const [x, y] = center(e); return bgAt(x, y, e, true); };
  if (contrast) {
  // --- 1.4.3: текст ---
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const e = n.parentElement; if (!e || !n.textContent.trim() || e.closest('script, style, title, .katex-mathml') || skipped(e)) continue;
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
    const v = (e.value || e.placeholder || '').trim(); if (!v || e.type === 'range' || skipped(e)) continue;
    const st = cs(e); if (st.visibility === 'hidden' || st.display === 'none') continue;
    const fg = rgb(e.value ? st.color : getComputedStyle(e, '::placeholder').color); fg[3] = (fg[3] === undefined ? 1 : fg[3]) * opac(e);
    const r = e.getBoundingClientRect(); if (!r.width || !r.height) continue;
    textCheck('[поле] ' + v, fg, e, [r], true, st);
  }
  // Выбранное в списке — тоже не текстовый узел
  for (const e of document.querySelectorAll('select')) {
    if (skipped(e) || !e.selectedOptions[0]) continue;
    const st = cs(e), fg = rgb(st.color); fg[3] *= opac(e);
    const r = e.getBoundingClientRect(); if (r.width && r.height) textCheck('[список] ' + e.selectedOptions[0].text, fg, e, [r], true, st);
  }
  // Текст из content: у ::before и ::after (знак «!» ошибки поля и т. п.)
  for (const e of document.body.querySelectorAll('*:not(.katex *, script, style)')) {
    if (skipped(e)) continue;
    for (const pe of ['::before', '::after']) {
      const ps = getComputedStyle(e, pe), c = ps.content;
      if (!c || c === 'none' || c === 'normal' || !/^["'].*\S.*["']$/.test(c)) continue;
      if (ps.display === 'none' || ps.visibility === 'hidden') continue;
      const r = e.getBoundingClientRect(); if (!r.width || !r.height) continue;
      const fg = rgb(ps.color); fg[3] = (fg[3] === undefined ? 1 : fg[3]) * opac(e);
      const own = rgb(ps.backgroundColor);
      const pt = [r.left + Math.min(r.width, parseFloat(ps.width) || 8) / 2, r.top + r.height / 2];
      if (parseFloat(ps.fontSize) < MIN_FONT - 0.05 && !disabled(e)) bad('smallText', e, `[${pe}] ${parseFloat(ps.fontSize).toFixed(1)}px`);
      let bg = bgAt(pt[0], pt[1], e, true); if (!bg) { res.hidden++; continue; }
      if (own[3] > 0) bg = mix(own, bg);
      if (disabled(e)) { res.disabled++; continue; }
      res.text++; const k = ratio(mix(fg, bg), bg);
      if (k < (isLarge(ps) ? 3 : 4.5)) bad('textFail', e, `[${pe} ${c.slice(1, -1)}] ${k.toFixed(2)}`);
    }
  }
  // --- 1.4.11: нетекстовые элементы ---
  // рамка обязательна: поля, списки, кнопки с рамкой, сегменты, «i»
  for (const e of document.querySelectorAll(bordered)) {
    if (!visible(e) || disabled(e)) continue;
    const st = cs(e), bw = parseFloat(st.borderTopWidth) || parseFloat(st.borderLeftWidth), bc = rgb(st.borderTopColor || st.borderLeftColor);
    const out = outerBg(e); if (!out) continue;
    const own = ownBg(e), byBorder = bw >= 1 && ratio(mix(bc, out), out) >= 3, byFill = own && ratio(own, out) >= 3;
    res.nonText++; if (!byBorder && !byFill) bad('nonTextFail', e, `рамка ${e.className || e.tagName} ${bw ? ratio(mix(bc, out), out).toFixed(2) : 'нет'}`);
  }
  // переключатель: дорожка к фону и ползунок к дорожке
  for (const e of document.querySelectorAll('[role=switch]')) {
    if (e.matches('input')) {   // в программе дорожка и ползунок — псевдоэлементы самого поля
      const out = visible(e) && !disabled(e) && outerBg(e); if (!out) continue;
      const [trc, knob] = ['::before', '::after'].map(pe => rgb(getComputedStyle(e, pe).backgroundColor));
      nt(e, 'дорожка', trc, out); nt(e, 'ползунок', knob, mix(trc, out)); continue;
    }
    const tr = e.querySelector('.sw2'); if (!tr || !visible(tr) || disabled(e)) continue;
    const [x, y] = center(tr), out = bgAt(x, y, tr, false), trc = rgb(cs(tr).backgroundColor);
    const bs = cs(tr).boxShadow, inset = bs.includes('inset') ? bs.match(/rgba?\([^)]*\)|color\([^)]*\)/) : null;
    nt(e, 'дорожка', inset ? rgb(inset[0]) : trc, out);   // у полой дорожки (контрастная тема) граница — кольцо box-shadow
    const th = rgb(getComputedStyle(tr, '::after').backgroundColor); nt(e, 'ползунок', th, mix(trc, out || [255, 255, 255]));
  }
  // ползунок и ход счёта: цвет заполнения. Не задан — рисует браузер, и прочитать его нельзя
  for (const e of document.querySelectorAll('input[type=range], progress')) {
    const c = rgb(cs(e).accentColor); if (!/^(rgb|color)/.test(cs(e).accentColor) || !visible(e) || disabled(e)) continue;
    c[3] *= opac(e); nt(e, e.matches('progress') ? 'ход счёта' : 'ползунок', c, outerBg(e));
  }
  // выбранная вкладка — подчёркивание; нажатый сегмент — заливка к соседнему фону
  for (const e of document.querySelectorAll('[role=tab][aria-selected=true]')) {
    if (!visible(e)) continue;
    // Отметка — подчёркивание или заливка: берётся та, что заметнее
    const out = outerBg(e), line = rgb(cs(e).borderBottomColor), own = ownBg(e);
    nt(e, 'вкладка', out && own && ratio(own, out) > ratio(mix(line, out), out) ? own : line, out);
  }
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
  }
  // рамка фокуса: каждый элемент в порядке Tab получает фокус с клавиатуры
  const was = document.activeElement;
  for (const e of document.querySelectorAll('button, input, select, textarea, a[href], [tabindex="0"]')) {
    if (!visible(e) || disabled(e)) continue;
    // Прокрутка к элементу — как у человека: иначе за краем списка рамку сравнить не с чем
    e.focus({ focusVisible: true }); if (document.activeElement !== e) continue;
    fills = new Map();
    // Закрыт или обрезан: у макетов под открытой палитрой это обычное дело, в программе — нарушение, но другое:
    // оно от вёрстки, а рамка — от цвета
    if (!ownBg(e)) { if (app) bad('unseen', e, `${(e.textContent || e.getAttribute('aria-label') || e.tagName).trim().slice(0, 20)}`); continue; }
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
    if (k < 3) bad('focusFail', e, `${(e.textContent || e.getAttribute('aria-label') || e.tagName).trim().slice(0, 20)} ${k.toFixed(2)}`);
  }
  if (was && was.focus) was.focus(); else document.activeElement && document.activeElement.blur();
  document.adoptedStyleSheets = document.adoptedStyleSheets.filter(x => x !== keep);
  // --- 2.5.8: мишени ---
  for (const e of document.querySelectorAll('button, input, select, textarea, a[href], [role=switch], [role=tab], [tabindex="0"]')) {
    const r = e.getBoundingClientRect(); if (!r.width || !r.height || skipped(e)) continue; res.targets++;
    if (r.width < 24 || r.height < 24) bad('small', e, `${(e.textContent || e.value || e.getAttribute('aria-label') || e.tagName).trim().slice(0, 24)} ${Math.round(r.width)}×${Math.round(r.height)}`);
  }
  // Обрезка содержимого полос (3.2: полоса — одна строка, лишнее — в «⋯»; подписи не обрезаются)
  res.overflow = [];
  for (const e of document.querySelectorAll('.setbar, .cbar, .legend, .tabs, .toolbar, .cmdbar')) {
    if (e.offsetParent && e.scrollWidth > e.clientWidth + 1) bad('overflow', e, `${e.className.split(' ')[0]} ${e.scrollWidth}/${e.clientWidth}`);
  }
  // Обрезанный текст: виден не весь, и прокруткой не достать. Полный текст в подсказке обрезку извиняет.
  res.cut = [];
  if (app) {
    const clips = v => v === 'hidden' || v === 'clip', scrolls = v => v === 'auto' || v === 'scroll';
    // Закрыта ли часть прямоугольника предками, начиная с `from`
    const lost = (box, from, spare) => {
      let [x, y] = [true, true];
      for (let a = from; a && (x || y); a = a.parentElement) {
        const as = cs(a), root = a === document.documentElement;
        const b = root ? { left: 0, top: 0, right: innerWidth, bottom: innerHeight } : a.getBoundingClientRect();
        // Прокрутка достаёт всё, кроме того, что левее и выше её начала
        if (x && !root && scrolls(as.overflowX)) { x = false; if (box.left + a.scrollLeft < b.left - 2) return true; }
        if (y && !root && scrolls(as.overflowY)) { y = false; if (box.top + a.scrollTop < b.top - spare) return true; }
        if (x && (root || clips(as.overflowX)) && (box.right > b.right + 2 || box.left < b.left - 2)) return true;
        if (y && (root || clips(as.overflowY)) && (box.bottom > b.bottom + spare || box.top < b.top - spare)) return true;
        if (as.position === 'fixed') a = document.body;   // выше — только само окно
      }
      return false;
    };
    const unseen = e => { const st = cs(e); return st.visibility === 'hidden' || st.display === 'none' || opac(e) === 0; };
    const words = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n = words.nextNode(); n; n = words.nextNode()) {
      const e = n.parentElement, text = n.textContent.trim();
      if (!e || !text || skipped(e) || e.closest('script, style, title, option, .katex-mathml') || unseen(e)) continue;
      const range = document.createRange(); range.selectNodeContents(n);
      const box = range.getBoundingClientRect(); if (!box.width || !box.height) continue;
      // Строка выше букв: по вертикали прощается треть
      if (lost(box, e, Math.max(2, box.height * 0.35)) && !(e.closest('[title]')?.title ?? '').includes(text)) bad('cut', e, text.slice(0, 40));
    }
    // Сама прокручиваемая область ушла за край — вместе с ней и всё, что до неё не дотянулось
    for (const e of document.body.querySelectorAll('*:not(.katex *, .formula)')) {
      const st = cs(e); if (!scrolls(st.overflowX) && !scrolls(st.overflowY) || skipped(e) || unseen(e)) continue;
      const box = e.getBoundingClientRect(); if (!box.width || !box.height || !e.textContent.trim()) continue;
      if (lost(box, e.parentElement, 2)) bad('cut', e, `область ${Math.round(box.width)}×${Math.round(box.height)}`);
    }
  }
  // Имя — слово или число: одного знака мало
  res.nameFail = [];
  if (app) {
    const words = e => {
      if (e.nodeType === 3) return e.data;
      if (e.nodeType !== 1 || e.getAttribute('aria-hidden') === 'true') return '';
      return e.getAttribute('aria-label') ?? [...e.childNodes].map(words).join(' ');
    };
    const nameOf = e => (e.getAttribute('aria-labelledby') ?? '').split(/\s+/).map(id => id && document.getElementById(id)).filter(Boolean).map(words).join(' ')
      || e.getAttribute('aria-label') || [...(e.labels ?? [])].map(words).join(' ') || (e.matches('input, select, textarea') ? '' : words(e)) || e.title;
    for (const e of document.querySelectorAll('button, input:not([type=hidden]), select, textarea, a[href], dialog, [role=tab], [role=menuitem], [role=dialog], [tabindex="0"]')) {
      const r = e.getBoundingClientRect(); if (!r.width || !r.height || skipped(e) || cs(e).visibility === 'hidden') continue;
      res.named = (res.named ?? 0) + 1;
      if (!/[\p{L}\p{N}]/u.test(nameOf(e))) bad('nameFail', e, (nameOf(e) || e.outerHTML).slice(0, 80));
    }
  }
  res.layout = {};
  for (const sel of ['.menubar', '.cmdbar', '.toolbar', '.top', '.status', '.panel', '.left', '.rail', '.task', '.ind', '.right', '.tabs', '.setbar', '.cbar', '.legend', 'svg.scheme']) {
    const e = document.querySelector(sel); if (e) { const r = e.getBoundingClientRect(); res.layout[sel] = Math.round(r.width) + '×' + Math.round(r.height); }
  }
  res.forced = matchMedia('(forced-colors: active)').matches;
  return res;
}
