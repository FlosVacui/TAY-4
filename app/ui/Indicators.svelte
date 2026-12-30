<script lang="ts">
  import { untrack } from 'svelte';
  import { CURRENT, t, useTab, useView } from '../view';
  import RichText from './RichText.svelte';

  import Sample from './plot/Sample.svelte';
  import { sampleKind } from './plot/draw';

  const { indicators, tabs } = useView();
  const tab = useTab(untrack(() => $tabs.active));
  const selected = $derived($tab.noCompare ? CURRENT : $tab.selected);
  const own = $derived($tab.series.find((item) => item.id === selected));
  const SOURCES = { exactLimit: 'ind.sourceExact', tail: 'ind.sourceTail' } as const;
  const sourceOf = (source?: string) =>
    source && source in SOURCES ? t(SOURCES[source as keyof typeof SOURCES]) : undefined;
</script>

<section class="area" data-area="indicators" aria-label={t('area.indicators')}>
  <h2>{t('area.indicators')}</h2>
  {#each $indicators.sections as section (section.tab)}
    {const active = $derived(section.tab === $tabs.active)}
    {const rows = $derived(active ? section.rows.filter((row) => row.series === selected) : section.rows)}
    {#if !active || section.held || section.stale}
    <h3>
      {section.title}
      {#if section.held}<small>({t('cmd.keepInView')})</small>{/if}
      {#if section.stale && (!active || selected === CURRENT)}<small>↻ {t('state.stale')}</small>{/if}
    </h3>
    {/if}
    {#if section.empty}<p class="muted">{section.empty}</p>{/if}
    {#if active && own}
      <p class="source" data-part="source">
        <Sample style={own.style} selected kind={sampleKind($tab.plot, selected)} />
        <strong>{#if $tab.noCompare}{t('series.current')}{:else}<RichText value={$tab.whose} />{/if}</strong>
        {#if rows.length > 1}<span>· <RichText value={rows[0]?.caption ?? []} /></span>{/if}
      </p>
    {/if}
    {#each rows as row, r (r)}
      {#snippet values()}
        <dl class={{ stale: section.stale && row.current }}>
          {#each section.columns as column, i (column.id)}
            {#each row.cells.slice(i, i + 1) as cell, only (only)}
              <dt title={column.info}><RichText value={column.label} /></dt>
              <dd data-indicator={column.id} title={cell.reason ?? sourceOf(cell.source)}>
                {#if cell.text === null}
                  <span class="muted">— {cell.reason ?? ''}</span>
                {:else if cell.goTo}
                  <button class="plain" onclick={cell.goTo}>{cell.text}</button>
                {:else}{cell.text}{/if}
              </dd>
            {/each}
          {/each}
        </dl>
      {/snippet}
      {#if active && r > 0 && $tab.activeView === 'rootLocus'}
        <details>
          <summary><RichText value={row.caption} /></summary>
          {@render values()}
        </details>
      {:else}
        {#if !active || r > 0}
          <p class={['curve', { strong: row.current }]}>
            {#if !active}<Sample style={row.style} />{/if}
            <RichText value={row.caption} />
          </p>
        {/if}
        {@render values()}
      {/if}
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
  summary {
    cursor: pointer;
    min-height: var(--size-target-min);
    margin-block-start: var(--space-2);
    color: var(--color-accent-text);
  }
  .curve {
    margin: var(--space-3) 0 var(--space-1);
  }
  .strong {
    font-weight: var(--font-weight-semibold);
  }
  .source {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin-block: var(--space-2);
    flex-wrap: wrap;
    overflow-wrap: anywhere;
  }
  .stale { color: var(--color-text-muted); }
</style>
