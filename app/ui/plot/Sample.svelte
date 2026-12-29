<script lang="ts">
  import type { CurveStyle } from '../../view';
  import { useView } from '../../view';
  import { sample, styleOf, type Sample } from './draw';

  let { style, selected = false, kind = 'line' }: { style: CurveStyle; selected?: boolean; kind?: Sample } = $props();
  const { options } = useView();
  let swatch: HTMLCanvasElement;
  let width = $state(0);
  let height = $state(0);
  $effect(() => {
    void $options.theme;
    const c = swatch.getContext('2d');
    if (!c || !width || !height) return;
    const density = window.devicePixelRatio;
    swatch.width = Math.round(width * density);
    swatch.height = Math.round(height * density);
    c.setTransform(density, 0, 0, density, 0, 0);
    sample(c, styleOf(swatch), style, selected, kind, width, height);
  });
</script>

<canvas aria-hidden="true" bind:this={swatch} bind:clientWidth={width} bind:clientHeight={height}></canvas>

<style>
  canvas { width: var(--layout-swatch); height: var(--size-icon); flex: none; vertical-align: middle; }
</style>
