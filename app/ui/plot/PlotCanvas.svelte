<script lang="ts">
  import type { TabModel } from '../../view';
  import { t, useView } from '../../view';
  import { labelSize, margins, draw, styleOf } from './draw';

  let { tab }: { tab: TabModel } = $props();
  const view = useView();
  const { options } = view;
  const plot = $derived(tab.plot);
  const input = $derived(tab.input);
  const selected = $derived(tab.noCompare ? tab.series[0]?.id ?? tab.selected : tab.selected);
  const stale = $derived(tab.series.find((item) => item.id === selected)?.stale ?? false);
  let margin = $state({ left: 0, right: 0, top: 0, bottom: 0 });

  let host: HTMLDivElement;
  let canvas = $state<HTMLCanvasElement>();
  // Не показываем подписи временным шрифтом. Пока грузится Noto, область уже
  // передаёт размеры и принимает клавиши. При ошибке загрузки остаётся запасной шрифт.
  let fontsReady = $state(false);
  $effect(() => {

    const css = getComputedStyle(host);
    const font = css.getPropertyValue('--font-size-sm') + ' ' + css.getPropertyValue('--font-family-figure');
    void Promise.allSettled([document.fonts.load(font), document.fonts.load('italic ' + font)])
      .then(() => {
        fontsReady = true;
      });
  });

  /** Плотность экрана: канва — в физических точках. */
  let density = $state(1);
  let size = $state({ width: 0, height: 0 });
  /** Рамка Shift+мышь: только показ, область считает ядро. */
  let box = $state<{ x: number; y: number; w: number; h: number } | null>(null);
  let gesture: { mode: 'pan' | 'box'; x: number; y: number } | null = null;

  const twoAxes = $derived((plot?.yTicks.length ?? 1) > 1);
  const right = $derived(twoAxes ? margin.left : margin.right);
  const field = $derived({
    width: Math.max(0, size.width - margin.left - right),
    height: Math.max(0, size.height - margin.top - margin.bottom),
  });

  $effect(() => {
    const measure = () => {
      margin = margins(styleOf(host));
      density = window.devicePixelRatio;
      size = { width: host.clientWidth, height: host.clientHeight };
    };
    const watch = new ResizeObserver(measure);
    watch.observe(host, { box: 'device-pixel-content-box' });
    return () => watch.disconnect();
  });

  $effect(() => {
    if (!field.width || !field.height) return;
    const style = styleOf(host);
    input.metrics({
      markerStep: style.number('--plot-marker-step'),
      fontSize: labelSize(style, field.width),
      leastScript: style.number('--plot-sub-min'),
    });
    input.resize(field.width, field.height);
  });

  $effect(() => {
    const { theme, grid, thickLines } = $options;
    if (!canvas) return;
    const context = canvas.getContext('2d');
    if (!context) return;
    canvas.width = Math.round(size.width * density);
    canvas.height = Math.round(size.height * density);
    context.setTransform(density, 0, 0, density, 0, 0);
    void theme;
    if (!plot) return;
    // Тема меняет токены: цвета читаются при каждом рисовании
    draw(context, plot, styleOf(host), { grid, thick: thickLines, selected, faded: stale });
  });

  const at = (event: MouseEvent): [number, number] => {
    const frame = (event.currentTarget as HTMLCanvasElement).getBoundingClientRect();
    return [event.clientX - frame.left - margin.left, event.clientY - frame.top - margin.top];
  };

  function down(event: PointerEvent) {
    const [x, y] = at(event);
    host.focus();
    if (event.button === 0 && !event.shiftKey) {
      const series = input.click(x, y, event.ctrlKey || event.metaKey);
      if (series !== null) view.selectSeries(tab.id, series);
      return;
    }
    if (event.button !== 1 && !(event.button === 0 && event.shiftKey)) return;
    event.preventDefault();
    gesture = { mode: event.button === 1 ? 'pan' : 'box', x, y };
    (event.currentTarget as HTMLCanvasElement).setPointerCapture(event.pointerId);
    input.drag('start', x, y, gesture.mode);
  }
  function move(event: PointerEvent) {
    if (!gesture) return;
    const [x, y] = at(event);
    const { mode, x: x0, y: y0 } = gesture;
    if (mode === 'box') {
      box = { x: Math.min(x, x0), y: Math.min(y, y0), w: Math.abs(x - x0), h: Math.abs(y - y0) };
    }
    input.drag('move', x, y, mode);
  }
  function up(event: PointerEvent) {
    if (!gesture) return;
    input.drag(event.type === 'pointerup' ? 'end' : 'cancel', ...at(event), gesture.mode);
    gesture = null;
    box = null;
  }
  function wheel(event: WheelEvent) {
    if (event.ctrlKey || event.metaKey) return;
    event.preventDefault();
    input.wheel(...at(event), Math.sign(event.deltaY));
  }
  function keydown(event: KeyboardEvent) {
    const key = (
      { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down' } as const
    )[event.key];
    if (!key) return;
    event.preventDefault();
    const series = input.key(key, event.shiftKey);
    if (series !== null) view.selectSeries(tab.id, series);
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="plot"
  data-area="plot"
  data-points={plot?.drawnPoints ?? 0}
  bind:this={host}
  tabindex="0"
  role="application"
  aria-label={t('area.plot')}
  onkeydown={keydown}
>
  {#if fontsReady}
    <canvas
      bind:this={canvas}
      onpointerdown={down}
      onpointermove={move}
      onpointerup={up}
      onpointercancel={up}
      onwheel={wheel}
    ></canvas>
  {/if}
  {#if box}
    <div
      class="box"
      style:left="{box.x + margin.left}px"
      style:top="{box.y + margin.top}px"
      style:width="{box.w}px"
      style:height="{box.h}px"
    ></div>
  {/if}
</div>

<style>
  .plot {
    background: var(--plot-bg);
    height: 100%;
    overflow: hidden;
    position: relative;
    width: 100%;
  }
  canvas {
    height: 100%;
    inset: 0;
    position: absolute;
    touch-action: none;
    width: 100%;
  }
  @media (height < 30.9375em) {
    .plot {
      --plot-margin-top: var(--plot-short-top);
      --plot-margin-bottom: var(--plot-short-bottom);
    }
  }
  .plot:focus-visible {
    outline-offset: calc(-1 * var(--border-focus));
  }
  .box {
    border: var(--border-hairline) dashed var(--color-accent);
    pointer-events: none;
    position: absolute;
  }
</style>
