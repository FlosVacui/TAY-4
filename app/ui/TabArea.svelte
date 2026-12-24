<script lang="ts">
  import TabButton from './TabButton.svelte';
  import type { TabId } from '../view';
  import { t, useTab, useView } from '../view';
  import DataTable from './DataTable.svelte';
  import Field from './Field.svelte';
  import Formula from './Formula.svelte';
  import ProblemBox from './ProblemBox.svelte';
  import RichText from './RichText.svelte';
  import PlotCanvas from './plot/PlotCanvas.svelte';

  let { id }: { id: TabId } = $props();
  const view = useView();
  const tab = $derived(useTab(id));
  // Определяем перенос по высоте ряда. Отступ по вертикали меняется только при переносе.
  let wrapped = $state(false);
  function observeRows(row: HTMLElement) {
    const observer = new ResizeObserver(([entry]) => {
      const first = row.firstElementChild;
      if (first && entry) wrapped = entry.contentRect.height > first.getBoundingClientRect().height;
    });
    observer.observe(row);
    return () => observer.disconnect();
  }

  /** Состояние видно и без цвета: знак рядом со словом. */
  const SIGNS = { empty: '○', computing: '…', ready: '', stale: '↻', partial: '◐', error: '!' };
</script>

<div class="tab" data-part="tab" data-status={$tab.status}>
  {#if $tab.views.length === 1}
    <h2 class="single">{$tab.views[0]?.label}</h2>
  {:else if $tab.views.length > 1}
    <div class={["views", { wrapped }]} role="tablist" {@attach observeRows} aria-label={$tab.views.find((v) => v.id === $tab.activeView)?.label}>
      {#each $tab.views as item (item.id)}
        <TabButton
          label={item.label}
          active={item.id === $tab.activeView}
          select={() => view.selectView(id, item.id)}
        />
      {/each}
    </div>
  {/if}
  {#if $tab.settings.length > 0}
    <div class="settings" data-area="settings" role="group" aria-label={t('area.settings')}>
      {#each $tab.settings as field (field.id)}<Field {field} />{/each}
    </div>
  {/if}
  <div class={['state', { strong: $tab.status !== 'ready' }]} role="status">
    <span aria-hidden="true">{SIGNS[$tab.status]}</span>
    {$tab.statusText}
    {#if $tab.progress}
      <progress max={$tab.progress.total} value={$tab.progress.done}></progress>
      {$tab.progress.text}
      <button onclick={() => view.run('calc.stop')}>{t('cmd.stop')}</button>
    {/if}
    {#if $tab.status === 'stale' || ($tab.status === 'empty' && !$tab.problem) || $tab.status === 'partial'}
      <button onclick={() => view.recalc()}>{t('cmd.recalc')}</button>
    {/if}
    {#each $tab.notes as note (note)}<span class="muted">{note}</span>{/each}
  </div>
  {#if $tab.problem}<ProblemBox problem={$tab.problem} />{/if}
  <div class={['body', { faded: $tab.status === 'stale' || $tab.status === 'error' }]}>
    {#if $tab.formulas}
      <dl>
        {#each $tab.formulas as formula, i (i)}
          <dt><RichText value={formula.name} /></dt>
          <dd><Formula latex={formula.latex} block /></dd>
        {/each}
      </dl>
    {:else if $tab.table}
      <DataTable table={$tab.table} />
    {:else}
      <PlotCanvas tab={$tab} />
    {/if}
  </div>
  {#if $tab.plot}
    <div class="cursor" data-part="cursor" aria-label={t('area.cursor')} role="status">
      {#each $tab.plot.cursors as cursor, i (i)}<span>{cursor.text}</span>{/each}
    </div>
    <ul class="legend" aria-label={t('area.legend')}>
      {#each $tab.legend as item, i (i)}
        <li>
          <span class="swatch" style:background="var(--curve-{item.style.index})"></span>
          <RichText value={item.text} />
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .tab {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
  }
  .views,
  .settings,
  .state,
  .cursor,
  .legend {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-4);
    margin: 0;
    padding: var(--space-1) var(--space-4);
  }
  .settings {
    column-gap: var(--space-3);
  }
  .views {
    gap: 0;
    padding-block: var(--space-2);
  }
  .views.wrapped {
    gap: var(--space-2);
  }
  .single {
    padding: var(--space-3) var(--space-4);
  }
  .state {
    min-height: var(--layout-cursorbar);
  }
  .state.strong {
    background: var(--color-warning-subtle);
    font-weight: var(--font-weight-semibold);
  }
  .body {
    flex: 1;
    min-height: var(--layout-view-min-h);
    overflow: auto;
  }
  .faded :global(table),
  .faded dl {
    opacity: 0.6;
  }
  .cursor {
    min-height: var(--layout-cursorbar);
  }
  .legend {
    list-style: none;
  }
  .swatch {
    display: inline-block;
    height: var(--border-focus-plot);
    vertical-align: middle;
    width: var(--size-separator);
  }
  dl {
    margin: 0;
    padding: var(--space-6);
  }
  dd {
    margin: var(--space-3) 0 var(--space-7);
  }
</style>
