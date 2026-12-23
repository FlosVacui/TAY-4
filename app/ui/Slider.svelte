<script lang="ts">
  import type { SliderModel } from '../view';
  import { t } from '../view';
  import Field from './Field.svelte';
  import ProblemBox from './ProblemBox.svelte';

  let { slider }: { slider: SliderModel } = $props();
  // Клавиатурой жест — одно нажатие; мышью — от нажатия до отпускания
  let held = false;
  const begin = () => {
    if (!held) slider.start();
    held = true;
  };
  const finish = () => {
    if (held) slider.end();
    held = false;
  };
</script>

<div class="slider">
  <Field field={slider.from} stay />
  <input
    type="range"
    min="0"
    max={slider.steps}
    value={slider.position}
    aria-label={t('slider.position')}
    onpointerdown={begin}
    onkeydown={begin}
    oninput={(e) => slider.move(e.currentTarget.valueAsNumber)}
    onchange={finish}
    onpointerup={finish}
    onkeyup={finish}
    onblur={finish}
  />
  <Field field={slider.to} stay />
  <button onclick={slider.revert}>{t('slider.revert')}</button>
  {#if slider.problem}<ProblemBox problem={slider.problem} />{/if}
</div>

<style>
  .slider {
    align-items: center;
    background: var(--color-surface-2);
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    padding: var(--space-3);
  }
  input[type='range'] {
    flex: 1;
    min-width: var(--size-palette-field-min);
  }
</style>
