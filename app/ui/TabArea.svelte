<script lang="ts">
  import { untrack } from 'svelte';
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
  // App создаёт экземпляр для одного исследования через {#key}.
  // При быстрой смене вкладки старый экземпляр не должен читать новую модель.
  const tab = useTab(untrack(() => id));
  const current = $derived($tab.series[0]);
  const focused = $derived($tab.noCompare ? current : $tab.series.find((s) => s.id === $tab.selected));
  const { indicators } = view;
  const section = $derived($indicators.sections.find((s) => s.tab === id));
  const resultRows = $derived(section?.rows.filter((row) => row.series === focused?.id) ?? []);
  const reference = $derived($tab.activeView === 'rootLocus' && resultRows.length > 1 ? resultRows[0] : undefined);
  const summary = $derived($tab.summary.flatMap((name) => {
    const index = section?.columns.findIndex((column) => column.id === name) ?? -1;
    const column = section?.columns[index];
    const cell = resultRows.length === 1 || reference ? resultRows[0]?.cells[index] : undefined;
    return column && cell ? [{ column, cell }] : [];
  }));
  const missed = $derived($tab.plot?.missed?.filter((m) => m.reason !== 'moving' && m.reason !== 'repeated' && m.reason !== 'outside') ?? []);
  let list = $state<HTMLDetailsElement>();
  function closeNotes(event: KeyboardEvent) {
    if (event.key === 'Escape' && list?.open) {
      event.preventDefault();
      event.stopImmediatePropagation();
      dismiss();
    }
  }
  function dismiss() {
    if (!list) return;
    list.open = false;
    list.querySelector('summary')?.focus();
  }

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

<svelte:window onkeydowncapture={closeNotes} />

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
  <div class="settings" data-area="settings" role="group" aria-label={t('area.settings')}>
    {#each $tab.settings as field (field.id)}<Field {field} />{/each}
    <div class={['state', { strong: $tab.status !== 'ready' }]} role="status">
      <span aria-hidden="true">{SIGNS[$tab.status]}</span>
      {$tab.statusText}
      {#if $tab.waiting}
        {$tab.waiting.text}
        {#if $tab.waiting.stop}<button onclick={$tab.waiting.stop}>{t('cmd.stop')}</button>{/if}
      {:else if $tab.progress}
        <progress max={$tab.progress.total} value={$tab.progress.done}></progress>
        {$tab.progress.text}
        <button onclick={() => view.run('calc.stop')}>{t('cmd.stop')}</button>
      {/if}
      {#if $tab.status === 'partial' && $tab.resumable}
        <button onclick={() => view.run('calc.continue')}>{t('cmd.continue')}</button>
      {:else if $tab.status === 'stale' || ($tab.status === 'empty' && !$tab.problem) || $tab.status === 'partial'}
        <button onclick={() => view.recalc()}>{t('cmd.recalc')}</button>
      {/if}
    </div>
    {#if $tab.notes.length || missed.length}
      <details bind:this={list}>
        <summary title={t('plot.notes')}>{t('plot.notes')} · {$tab.notes.length || missed.length}</summary>
        <div class="missed">
          <button class="plain" aria-label={t('cmd.close')} onclick={dismiss}>×</button>
          {#each $tab.notes as note, i (i)}<p>{note}</p>{/each}
          {#if missed.length}
            <strong>{t('plot.missed')}</strong>
            {#each missed as m, i (i)}
              {const owner = $derived($tab.series.find((item) => item.id === m.series))}
              <p>
                {#if m.required}<strong title={t('plot.required')}>!</strong>{/if}
                {#if owner}<RichText value={owner.title} /> · {/if}
                <RichText value={m.text} /> {m.count ?? ''} — {t(`plot.${m.reason}`)}
              </p>
            {/each}
          {/if}
        </div>
      </details>
    {/if}
  </div>
  {#if $tab.problem}<ProblemBox problem={$tab.problem} />{/if}
  <div class={['body', { faded: focused?.stale }]}>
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
    <div class="readout">
      <div class="cursor" data-part="cursor" aria-label={t('area.cursor')} role="status">
        {#each $tab.plot.cursors as cursor, i (i)}<span>{cursor.text}</span>{/each}
      </div>
      {#if !$tab.plot.cursors.length && focused}
        <div class="numbers" data-part="series-values">
          <strong><RichText value={$tab.whose} /></strong>
          {#if reference && focused.current}<span><RichText value={reference.caption} /></span>{/if}
          {#each summary as {column, cell} (column.id)}
            <span title={cell.reason ?? column.info}><RichText value={column.label} /> <b>{cell.text ?? '—'}</b></span>
          {/each}
          {#if focused.stability}<span class="muted">{focused.stability.text}</span>{/if}
        </div>
      {/if}
    </div>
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
  .numbers {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-4);
    margin: 0;
    padding: var(--space-1) var(--space-4);
  }
  .settings {
    position: relative;
    column-gap: var(--space-2);
    padding-inline: var(--space-3);
    font: var(--typo-label);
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
    margin-inline-start: auto;
    gap: var(--space-2);
    padding: 0 var(--space-2);
  }
  .state.strong {
    background: var(--color-warning-subtle);
    font-weight: var(--font-weight-semibold);
  }
  .state.strong button { border-color: var(--color-text-muted); }
  .body {
    flex: 1;
    min-height: var(--layout-view-min-h);
    overflow: auto;
  }
  @media (width < 60em), (height < 30.9375em) {
    .body { min-height: var(--size-target-min); }
    .tab > :global([role='alert']) { min-height: 0; overflow-y: auto; }
    .views, .settings { padding-block: 0; row-gap: var(--space-1); }
    .views { flex-wrap: nowrap; overflow-x: auto; flex: none; scrollbar-width: thin; }
    .settings { max-height: 36vh; }
    .settings:has(> :nth-child(6)):not(:has(details[open])) { overflow-y: auto; }
    .state { flex-wrap: wrap; }
    .tab .readout { min-height: var(--layout-cursorbar); }
    .tab .cursor, .tab .numbers { font: var(--typo-label); gap: var(--space-4); scrollbar-width: thin; }
  }
  .faded dl { color: var(--color-text-muted); }
  .faded :global(table) {
    opacity: 0.6;
  }
  .readout {
    min-height: var(--layout-setbar);
    border-top: var(--border-hairline) solid var(--color-border);
    display: flex;
    align-items: center;
    font-variant-numeric: tabular-nums;
  }
  .cursor, .numbers {
    flex-wrap: nowrap;
    overflow: auto;
    white-space: nowrap;
    gap: var(--space-7);
  }
  .cursor { color: var(--plot-cursor); }
  .cursor:empty { display: none; }
  .numbers b { margin-inline-start: var(--space-2); }
  details { flex: none; }
  summary {
    cursor: pointer;
    min-height: var(--size-target-min);
    color: var(--color-accent-text);
    padding: var(--space-2);
  }
  .missed {
    position: absolute;
    inset-inline-end: var(--space-2);
    top: 100%;
    z-index: var(--layer-field-error);
    max-height: 40vh;
    max-width: 90%;
    overflow: auto;
    background: var(--color-surface);
    border: var(--border-hairline) solid var(--color-border-control);
    box-shadow: var(--shadow-popover);
    padding: var(--space-4);
  }
  .missed button { float: right; }
  .missed p { margin-block: var(--space-2); }
  /* У степеней в формулах KaTeX кегль равен 70 % кегля строки. */
  dd :global(.formula .katex-display > .katex) { font-size: var(--font-size-xl); }
  dl {
    margin: 0;
    padding: var(--space-6);
  }
  dd {
    margin: var(--space-3) 0 var(--space-7);
  }
</style>
