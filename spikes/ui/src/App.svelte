<script lang="ts">
  // Окно наброска 2.4: схема слева, вкладки ЛАЧХ/Найквист в центре,
  // показатели справа (раскладка — docs/design/3.2-ia.md, раздел 2).
  import { onMount, tick } from 'svelte';
  import katex from 'katex';
  import 'katex/dist/katex.min.css';
  import type { Backend, Spec } from './lib/backend';
  import { Plot, type Kind } from './lib/plot';
  import { fpsBench, transferBench, type FpsRow, type TransferRow } from './lib/bench';
  import { keyLabel, keyLog, runKeyTest } from './lib/keytest';

  let { backend, flags }: { backend: Backend; flags: URLSearchParams } = $props();

  type Pos = 'R' | 'W' | 'H';
  const names: Record<Pos, string> = { R: 'R — регулятор', W: 'W — объект', H: 'H — обратная связь' };
  let text = $state<Record<Pos, { num: string; den: string }>>({
    R: { num: '2', den: '1' },
    W: { num: '1', den: '0.316017 1.5571 2.27 1' },
    H: { num: '1', den: '1' },
  });
  let sel = $state<Pos>('W');
  let tab = $state<Kind>('bode');
  let npts = $state(100000);
  let variant = $state(backend.variants[0]);
  let decimate = $state(true);
  let margins = $state<number[]>([NaN, NaN, NaN, NaN]);
  let timing = $state({ core: 0, total: 0, draw: 0 });
  let cursorText = $state('Курсор: щелчок по кривой, стрелки ← →');
  let status = $state('');
  let lastKey = $state('');
  let error = $state('');
  let uiScale = $state(1);
  let printSvg = $state('');
  let benchRows = $state<{ transfer: TransferRow[]; fps: FpsRow[] } | null>(null);
  let busy = $state(false);

  let canvas: HTMLCanvasElement;
  let plot: Plot;
  let data: Float64Array | null = null;
  let firstFrame = false;
  const keysDefault = flags.get('keys') === 'default';

  function parse(s: string): number[] {
    const a = s.trim().split(/[\s;]+/).filter(Boolean).map((x) => Number(x.replace(',', '.')));
    if (!a.length || a.some((x) => !Number.isFinite(x))) throw new Error(`не число: «${s}»`);
    return a;
  }

  function spec(): Spec {
    return { blocks: (['R', 'W', 'H'] as Pos[]).map((p) => ({ num: parse(text[p].num), den: parse(text[p].den) })) };
  }

  function polyTex(a: number[]): string {
    const n = a.length - 1;
    const parts: string[] = [];
    a.forEach((c, i) => {
      const k = n - i;
      if (c === 0) return;
      const abs = Math.abs(c);
      const cs = abs === 1 && k > 0 ? '' : String(abs).replace('.', '{,}');
      const ps = k === 0 ? '' : k === 1 ? 'p' : `p^{${k}}`;
      parts.push(`${c < 0 ? '-' : parts.length ? '+' : ''}${cs}${ps}`);
    });
    return parts.join(' ') || '0';
  }

  let formula = $derived.by(() => {
    try {
      const t = `${sel}(p) = \\dfrac{${polyTex(parse(text[sel].num))}}{${polyTex(parse(text[sel].den))}}`;
      return katex.renderToString(t, { throwOnError: false, output: 'html', displayMode: true });
    } catch (e) {
      return `<span class="err">${String(e)}</span>`;
    }
  });

  function show(kind: Kind) {
    if (!data) return;
    const n = data.length / 5;
    const w = data.subarray(0, n);
    if (kind === 'bode') {
      const lg = new Float64Array(n);
      for (let i = 0; i < n; i++) lg[i] = Math.log10(w[i]);
      plot.setData('bode', w, lg, [data.subarray(n, 2 * n), data.subarray(2 * n, 3 * n)], ['L, дБ', 'φ, °']);
    } else {
      plot.setData('nyquist', w, data.subarray(3 * n, 4 * n), [data.subarray(4 * n, 5 * n)], ['Im']);
    }
    plot.decimate = decimate;
    timing.draw = plot.draw();
  }

  async function recompute() {
    error = '';
    try {
      const s = spec();
      const r = await backend.freq(s, npts, 0.01, 100, variant);
      data = r.data;
      timing.core = r.coreMs;
      timing.total = r.totalMs;
      margins = await backend.margins(s, 4000, 0.01, 100);
      show(tab);
      printSvg = await backend.diagramSvg(s, tab);
      status = `Посчитано: ${npts} точек, ${r.variant}`;
      if (!firstFrame) {
        firstFrame = true;
        // первый кадр — после показа: два requestAnimationFrame после рисования (R-2.4-6).
        // Если кадров нет (скрытое или закрытое окно), это явный признак raf: false,
        // а не время с запасом (R-2.4-17): launch.py такой замер не принимает
        const raf = await Promise.race([
          new Promise<boolean>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(true)))),
          new Promise<boolean>((r) => setTimeout(() => r(false), 1000)),
        ]);
        await backend.report?.('first-frame', JSON.stringify({ epoch_ms: Date.now(), perf_ms: performance.now(), raf }));
      }
    } catch (e) {
      error = String(e);
    }
  }

  async function setTab(k: Kind) {
    tab = k;
    await tick();
    show(k);
    try {
      printSvg = await backend.diagramSvg(spec(), k);
    } catch {
      /* ошибка ввода уже показана */
    }
  }

  function onCursor(i: number | null) {
    if (i === null || !data) {
      cursorText = 'Курсор снят';
      return;
    }
    const n = data.length / 5;
    const f = (x: number) => x.toPrecision(6).replace('-', '−');
    cursorText =
      tab === 'bode'
        ? `ω = ${f(data[i])}   L = ${f(data[n + i])} дБ   φ = ${f(data[2 * n + i])}°   |W| = ${f(10 ** (data[n + i] / 20))}`
        : `ω = ${f(data[i])}   Re = ${f(data[3 * n + i])}   Im = ${f(data[4 * n + i])}`;
  }

  async function doPrint(how: 'preview' | 'system' | 'window') {
    printSvg = await backend.diagramSvg(spec(), tab);
    await tick();
    if (how === 'window' || !backend.print) {
      window.print();
      status = 'Печать: window.print()';
      return;
    }
    status = `Печать: ${await backend.print(how)}`;
  }

  async function doExport() {
    if (!backend.exportDiagram) return;
    status = `Рисунок: ${await backend.exportDiagram(spec(), tab)}`;
  }

  async function bench() {
    busy = true;
    const was = tab;
    const transfer = await transferBench(backend, spec());
    npts = 100000;
    await recompute();
    const fps = await fpsBench(
      plot,
      async (k) => {
        tab = k;
        await tick();
        show(k);
      },
      Number(flags.get('frames') ?? 240),
    );
    benchRows = { transfer, fps };
    await setTab(was);
    busy = false;
    return benchRows;
  }

  // Клавиши программы (3.2-ia, раздел 6). В режиме keys=default страница
  // клавиши не гасит: так видно, что оболочка делает сама.
  function onKey(e: KeyboardEvent) {
    const label = keyLabel(e);
    const mine = [
      'F1', 'F3', 'F5', 'F7', 'F9', 'F12', 'Ctrl+R', 'Ctrl+P', 'Ctrl+F', 'Ctrl+=', 'Ctrl+-', 'Ctrl+0',
      'Ctrl+1', 'Ctrl+2', 'Alt+Shift+1', 'Alt+Shift+2', 'Ctrl+Shift+I',
    ];
    const handled = mine.includes(label);
    if (handled && !keysDefault) {
      e.preventDefault();
      e.stopPropagation();
    }
    keyLog().push({ key: label, prevented: e.defaultPrevented });
    if (!handled) return;
    lastKey = `${label}${keysDefault ? ' (не перехвачена)' : ''}`;
    if (keysDefault) return;
    if (label === 'F9' || label === 'Ctrl+R') recompute();
    else if (label === 'Ctrl+P') doPrint('preview');
    else if (label === 'F7') doExport();
    else if (label === 'Ctrl+1' || label === 'Alt+Shift+1') setTab('bode');
    else if (label === 'Ctrl+2' || label === 'Alt+Shift+2') setTab('nyquist');
    else if (label === 'Ctrl+=') uiScale = Math.min(2, uiScale + 0.1);
    else if (label === 'Ctrl+-') uiScale = Math.max(0.6, uiScale - 0.1);
    else if (label === 'Ctrl+0') uiScale = 1;
    else status = `${label}: команда программы (в наброске — заглушка)`;
  }

  // какой графический процессор рисует (на ноутбуке с двумя ГП это важно)
  function gpuName(): string {
    const gl = document.createElement('canvas').getContext('webgl');
    const ext = gl?.getExtension('WEBGL_debug_renderer_info');
    return gl && ext ? String(gl.getParameter(ext.UNMASKED_RENDERER_WEBGL)) : '?';
  }

  // Ctrl+колесо над любой частью окна — масштаб интерфейса программы, а не
  // страницы движка (R-2.4-9); над канвой колесо и так занято зумом диаграммы
  function onWheel(e: WheelEvent) {
    if (!e.ctrlKey) return;
    if (!keysDefault) e.preventDefault();
    keyLog().push({ key: 'Ctrl+колесо', prevented: e.defaultPrevented });
    if (keysDefault || e.target === canvas) return;
    uiScale = Math.max(0.6, Math.min(2, uiScale + (e.deltaY < 0 ? 0.1 : -0.1)));
  }

  const fmt = (x: number, d = 4) => (Number.isFinite(x) ? x.toFixed(d).replace('-', '−') : '—');

  onMount(() => {
    plot = new Plot(canvas);
    plot.onCursor = onCursor;
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('wheel', onWheel, { capture: true, passive: false });
    (async () => {
      await recompute();
      if (flags.get('tab') === 'nyquist') await setTab('nyquist');
      if (flags.get('bench') === 'transfer') {
        // только цена передачи: кадры экрана не нужны, годится и скрытое окно
        const transfer = await transferBench(backend, spec());
        const info = backend.info ? await backend.info() : {};
        await backend.report?.('bench', JSON.stringify({ backend: backend.name, info, transfer, fps: [] }, null, 1));
        if (flags.get('autoquit') === '1') await backend.quit?.();
      } else if (flags.get('bench') === '1') {
        const r = await bench();
        const info = backend.info ? await backend.info() : {};
        await backend.report?.('bench', JSON.stringify(
            {
              backend: backend.name,
              info,
              gpu: gpuName(),
              dpr: devicePixelRatio,
              // размеры для сравнения HiDPI (R-2.4-5): CSS-окно и канва в физических точках
              inner: [innerWidth, innerHeight],
              canvas: [canvas.width, canvas.height],
              ua: navigator.userAgent,
              ...r,
            },
            null,
            1,
          ));
        if (flags.get('autoquit') === '1') await backend.quit?.();
      } else if (flags.get('export') === '1') {
        await doExport();
        await backend.report?.('export', JSON.stringify({ status }));
      } else if (flags.get('print')) {
        await doPrint(flags.get('print') as 'preview' | 'system' | 'window');
      } else if (flags.get('keytest') === '1') {
        await runKeyTest(backend, keysDefault ? 'default' : 'app');
        if (flags.get('autoquit') === '1') await backend.quit?.();
      }
    })();
    return () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('wheel', onWheel, true);
    };
  });

  $effect(() => {
    if (plot) {
      plot.decimate = decimate;
      plot.request();
    }
  });
</script>

<div class="app" style:zoom={uiScale}>
  <header class="toolbar">
    <button onclick={recompute} title="Пересчитать (F9, Ctrl+R)">Пересчитать</button>
    <button onclick={() => doPrint('preview')} title="Печать с предпросмотром (Ctrl+P)">Печать…</button>
    <button onclick={() => doPrint('system')}>Системный диалог</button>
    <button onclick={() => doPrint('window')}>window.print()</button>
    <button onclick={doExport} title="Рисунок: SVG и PDF из ядра (F7)">Рисунок</button>
    <span class="sep"></span>
    <label>Точек <select bind:value={npts} onchange={recompute}>
      <option value={1000}>1 000</option><option value={10000}>10 000</option><option value={100000}>100 000</option>
    </select></label>
    <label>Передача <select bind:value={variant} onchange={recompute}>
      {#each backend.variants as v (v)}<option value={v}>{v}</option>{/each}
    </select></label>
    <label><input type="checkbox" bind:checked={decimate} /> прореживание</label>
    <span class="sep"></span>
    <button onclick={bench} disabled={busy}>{busy ? 'Замер…' : 'Замер'}</button>
  </header>

  <aside class="left">
    <section>
      <h2>Схема</h2>
      <svg viewBox="0 0 330 150" class="scheme" role="group" aria-label="Структурная схема">
        <defs><marker id="ar" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto"><path d="M0,0 L8,4 L0,8 z" fill="#333" /></marker></defs>
        <text x="4" y="44">f</text>
        <line x1="12" y1="40" x2="44" y2="40" marker-end="url(#ar)" />
        <circle cx="52" cy="40" r="8" fill="#fff" /><text x="47" y="58" font-size="10">−</text>
        <line x1="60" y1="40" x2="88" y2="40" marker-end="url(#ar)" />
        {#each [['R', 90], ['W', 190]] as [p, x] (p)}
          <g class="blk" class:sel={sel === p} role="button" tabindex="0" aria-label={names[p as Pos]}
             onclick={() => (sel = p as Pos)} onkeydown={(e) => e.key === 'Enter' && (sel = p as Pos)}>
            <rect x={x} y="24" width="60" height="32" rx="3" /><text x={Number(x) + 30} y="45" text-anchor="middle">{p}</text>
          </g>
        {/each}
        <line x1="150" y1="40" x2="188" y2="40" marker-end="url(#ar)" />
        <line x1="250" y1="40" x2="318" y2="40" marker-end="url(#ar)" /><text x="300" y="34">y</text>
        <line x1="290" y1="40" x2="290" y2="110" />
        <line x1="290" y1="110" x2="182" y2="110" marker-end="url(#ar)" />
        <g class="blk" class:sel={sel === 'H'} role="button" tabindex="0" aria-label={names.H}
           onclick={() => (sel = 'H')} onkeydown={(e) => e.key === 'Enter' && (sel = 'H')}>
          <rect x="120" y="94" width="60" height="32" rx="3" /><text x="150" y="115" text-anchor="middle">H</text>
        </g>
        <line x1="120" y1="110" x2="52" y2="110" /><line x1="52" y1="110" x2="52" y2="50" marker-end="url(#ar)" />
        <text x="232" y="140" font-size="10">Wраз = R·W·H</text>
      </svg>
    </section>
    <section>
      <h2>Свойства звена: {names[sel]}</h2>
      <div class="formula">{@html formula}</div>
      <label class="row">Числитель <input bind:value={text[sel].num} onchange={recompute} /></label>
      <label class="row">Знаменатель <input bind:value={text[sel].den} onchange={recompute} /></label>
      <p class="hint">Коэффициенты по убыванию степеней p через пробел. Enter или уход из поля — пересчёт.</p>
      {#if error}<p class="err">{error}</p>{/if}
    </section>
  </aside>

  <main class="center">
    <div class="tabs" role="tablist">
      <button role="tab" aria-selected={tab === 'bode'} class:on={tab === 'bode'} onclick={() => setTab('bode')}>ЛАЧХ, ЛФЧХ</button>
      <button role="tab" aria-selected={tab === 'nyquist'} class:on={tab === 'nyquist'} onclick={() => setTab('nyquist')}>Найквист</button>
      <span class="hint">Колесо — зум, левая кнопка — сдвиг, Backspace — назад, Home — исходный</span>
    </div>
    <canvas bind:this={canvas} tabindex="0" aria-label="Диаграмма"></canvas>
    <div class="cursor">{cursorText}</div>
  </main>

  <aside class="right" aria-label="Показатели">
    <h2>Показатели</h2>
    <dl>
      <dt>ωс</dt><dd>{fmt(margins[0])} с⁻¹</dd>
      <dt>γ</dt><dd>{fmt(margins[1], 2)}°</dd>
      <dt>ω180</dt><dd>{fmt(margins[2])} с⁻¹</dd>
      <dt>Gm</dt><dd>{fmt(margins[3], 2)} дБ</dd>
    </dl>
    <h2>Замер</h2>
    <dl>
      <dt>ядро</dt><dd>{timing.core.toFixed(2)} мс</dd>
      <dt>вызов</dt><dd>{timing.total.toFixed(2)} мс</dd>
      <dt>передача</dt><dd>{(timing.total - timing.core).toFixed(2)} мс</dd>
      <dt>кадр</dt><dd>{timing.draw.toFixed(2)} мс</dd>
    </dl>
    {#if benchRows}
      <table class="bench">
        <thead><tr><th>вид</th><th>режим</th><th>к/с</th><th>мс</th></tr></thead>
        <tbody>
          {#each benchRows.fps as r, i (i)}<tr><td>{r.kind === 'bode' ? 'ЛАЧХ' : 'Найкв.'} {r.action}</td><td>{r.mode === 'all' ? 'все' : 'прор.'}</td><td>{r.fps_med}</td><td>{r.draw_ms_med}</td></tr>{/each}
        </tbody>
      </table>
    {/if}
  </aside>

  <footer class="status">
    <span>Оболочка: {backend.name}</span><span>Передача: {variant}</span><span>{status}</span><span>Клавиша: {lastKey}</span>
  </footer>
</div>

<div class="print-only">
  <h1>ТАУ-4 — {tab === 'bode' ? 'ЛАЧХ и ЛФЧХ' : 'годограф Найквиста'}</h1>
  <div class="formula">{@html formula}</div>
  <div class="psvg">{@html printSvg}</div>
  <p>ωс = {fmt(margins[0])} с⁻¹; γ = {fmt(margins[1], 2)}°; ω180 = {fmt(margins[2])} с⁻¹; Gm = {fmt(margins[3], 2)} дБ</p>
</div>

<style>
  :global(html, body) { margin: 0; height: 100%; font: 13px system-ui, 'Segoe UI', sans-serif; color: #1c1c1c; background: #f3f3f3; }
  :global(#app) { height: 100%; }
  .app { display: grid; height: 100vh; grid-template-columns: 340px 1fr 250px; grid-template-rows: 36px 1fr 24px; }
  .toolbar { grid-column: 1 / 4; display: flex; gap: 6px; align-items: center; padding: 0 8px; background: #fff; border-bottom: 1px solid #ccc; }
  .sep { width: 1px; height: 20px; background: #ccc; margin: 0 4px; }
  .left { overflow: auto; border-right: 1px solid #ccc; background: #fafafa; }
  .left section { padding: 6px 10px; border-bottom: 1px solid #ddd; }
  h2 { font-size: 12px; margin: 4px 0 6px; text-transform: uppercase; letter-spacing: 0.04em; color: #555; }
  .scheme { width: 100%; height: auto; }
  .scheme line { stroke: #333; stroke-width: 1.4; }
  .scheme circle { stroke: #333; stroke-width: 1.4; }
  .scheme text { font: 13px system-ui, sans-serif; }
  .blk rect { fill: #fff; stroke: #333; stroke-width: 1.4; cursor: pointer; }
  .blk.sel rect { fill: #dbe8ff; stroke: #1f4e9c; stroke-width: 2.4; }
  .blk:focus-visible rect { outline: 2px solid #1f4e9c; }
  .formula { min-height: 48px; font-size: 15px; padding: 4px 0; overflow-x: auto; }
  .row { display: grid; grid-template-columns: 90px 1fr; align-items: center; margin: 4px 0; }
  .row input { font: inherit; padding: 3px 5px; }
  .hint { color: #666; font-size: 11px; margin: 4px 0; }
  .err { color: #a00; }
  .center { display: grid; grid-template-rows: 32px 1fr 24px; min-width: 0; min-height: 0; background: #fff; }
  .tabs { display: flex; gap: 2px; align-items: end; padding: 0 6px; border-bottom: 1px solid #ccc; }
  .tabs button { border: 1px solid #ccc; border-bottom: none; background: #eee; padding: 5px 12px; font: inherit; }
  .tabs button.on { background: #fff; font-weight: 600; }
  .tabs .hint { margin-left: auto; align-self: center; }
  canvas { width: 100%; height: 100%; display: block; min-height: 0; outline: none; }
  canvas:focus-visible { box-shadow: inset 0 0 0 2px #1f4e9c; }
  .cursor { padding: 3px 8px; font-variant-numeric: tabular-nums; border-top: 1px solid #ddd; white-space: nowrap; overflow: hidden; }
  .right { padding: 6px 10px; overflow: auto; border-left: 1px solid #ccc; background: #fafafa; }
  dl { display: grid; grid-template-columns: 60px 1fr; gap: 2px 6px; margin: 0 0 10px; font-variant-numeric: tabular-nums; }
  dt { color: #555; }
  dd { margin: 0; }
  .bench { font-size: 11px; border-collapse: collapse; }
  .bench td, .bench th { border: 1px solid #ddd; padding: 1px 3px; }
  .status { grid-column: 1 / 4; display: flex; gap: 18px; align-items: center; padding: 0 8px; border-top: 1px solid #ccc; background: #fff; font-size: 12px; }
  .print-only { display: none; }
  @media print {
    .app { display: none; }
    .print-only { display: block; }
    .psvg :global(svg) { width: 100%; height: auto; max-height: 120mm; }
    :global(html, body), :global(#app) { background: #fff; height: auto; }
  }
</style>
