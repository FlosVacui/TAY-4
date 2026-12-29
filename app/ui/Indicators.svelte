<script lang="ts">
  import { t, useView } from '../view';
  import RichText from './RichText.svelte';

  const { indicators } = useView();
  const SOURCES = { exactLimit: 'ind.sourceExact', tail: 'ind.sourceTail' } as const;
  const sourceOf = (source?: string) =>
    source && source in SOURCES ? t(SOURCES[source as keyof typeof SOURCES]) : undefined;
</script>

<section class="area" data-area="indicators" aria-label={t('area.indicators')}>
  <h2>{t('area.indicators')}</h2>
  {#each $indicators.sections as section (section.tab)}
    <h3>
      {section.title}
      {#if section.held}<small>({t('cmd.keepInView')})</small>{/if}
      {#if section.stale}<small>↻ {t('state.stale')}</small>{/if}
    </h3>
    {#if section.empty}<p class="muted">{section.empty}</p>{/if}
    {#each section.rows as row, r (r)}
      <p class={['curve', { strong: row.current }]}>
        <span class="swatch" style:background="var(--curve-{row.style.index})"></span>
        <RichText value={row.caption} />
      </p>
      <dl>
        {#each section.columns as column, i (column.id)}
          {#each row.cells.slice(i, i + 1) as cell, only (only)}
            <dt title={column.info}><RichText value={column.label} /></dt>
            <dd data-indicator={column.id} title={cell.reason ?? sourceOf(cell.source)}>
              {#if cell.text === null}
                <span class="muted">{cell.reason ?? ''}</span>
              {:else if cell.goTo}
                <button class="plain" onclick={cell.goTo}>{cell.text}</button>
              {:else}{cell.text}{/if}
            </dd>
          {/each}
        {/each}
      </dl>
    {/each}
  {/each}
</section>

<style>
  h3 {
    font: var(--typo-heading);
    margin: var(--space-6) 0 var(--space-2);
  }
  dl {
    display: grid;
    gap: var(--space-1) var(--space-4);
    grid-template-columns: max-content 1fr;
    margin: 0;
  }
  dd {
    margin: 0;
    text-align: right;
  }
  /* В одном столбце могут соседствовать числа, ссылки на точки и причины пропусков. */
  section:has(dd button) dl {
    align-items: center;
    grid-auto-rows: minmax(var(--size-target-min), auto);
    row-gap: 0;
  }
  dd button {
    display: block;
    margin-inline-end: calc(-1 * (var(--space-2) + var(--border-hairline)));
    margin-inline-start: auto;
    min-height: var(--size-target-min);
    padding-inline: var(--space-2);
    text-align: inherit;
  }
  .curve {
    margin: var(--space-3) 0 var(--space-1);
  }
  .strong {
    font-weight: var(--font-weight-semibold);
  }
  .swatch {
    display: inline-block;
    height: var(--border-focus-plot);
    vertical-align: middle;
    width: var(--size-icon);
  }
</style>
