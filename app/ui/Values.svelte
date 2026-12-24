<script lang="ts">
  import { t, useView } from '../view';
  import Field from './Field.svelte';
  import RichText from './RichText.svelte';
  import Slider from './Slider.svelte';

  const { values } = useView();
</script>

<section class="area" data-area="values" aria-label={t('area.values')}>
  <h2>{t('area.values')}</h2>
  {#each $values.letters as row (row.letter)}
    <div class={['row', { accepted: row.accepted }]}>
      <Field field={row.field} stay />
      <span class="muted" title={row.scope === 'process' ? t('value.processOnly') : undefined}>
        <RichText value={row.usedIn} />
      </span>
      {#if row.slider}
        <button
          class="plain"
          aria-expanded={row.slider.open}
          title={t('slider.open')}
          onclick={row.slider.toggle}>⇔</button
        >
      {/if}
    </div>
    {#if row.slider?.open}<Slider slider={row.slider} />{/if}
  {:else}
    <p class="muted">{t('value.none')}</p>
  {/each}
</section>

<style>
  .row {
    align-items: center;
    display: flex;
    gap: var(--space-4);
  }
  .accepted {
    background: var(--color-positive-subtle);
  }
</style>
