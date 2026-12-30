<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { richText, t, useTab, useView, type SeriesModel, type TabId } from '../../view';
  import RichText from '../RichText.svelte';
  import Sample from './Sample.svelte';
  import { sampleKind } from './draw';

  let { id }: { id: TabId } = $props();
  const view = useView();
  const { commands, indicators } = view;
  // App создаёт экземпляр для одного исследования через {#key}.
  // При быстрой смене вкладки старый экземпляр не должен читать новую модель.
  const tab = useTab(untrack(() => id));
  const section = $derived($indicators.sections.find((s) => s.tab === id));
  // У старых ответов годографа две строки. В сводке явно называем первую точку.
  const reference = $derived($tab.activeView === 'rootLocus' && section &&
    section.rows.filter((r) => r.current).length > 1 ? section.rows.find((r) => r.current) : undefined);
  const columns = $derived($tab.summary.flatMap((name) => {
    const index = section?.columns.findIndex((column) => column.id === name) ?? -1;
    const column = section?.columns[index];
    return column ? [{ index, column }] : [];
  }));
  const hold = $derived($commands['curves.hold']);
  const chosen = $derived($tab.selected);
  let root: HTMLElement;
  let open = $state<string>();
  let folded = $state<string[]>([]);

  function differences(series: SeriesModel) {
    return series.differences.map((p) => [p.position, p.name, richText(p.symbol), p.value, p.unit].filter(Boolean).join(' '));
  }
  function selectedButton() {
    return root.querySelector<HTMLButtonElement>('[data-series][aria-pressed="true"]');
  }
  // Раскрываем группу при выборе с диаграммы. Сворачивание вручную не меняет выбор.
  $effect(() => {
    const id = chosen;
    const frame = requestAnimationFrame(() => {
      if (!root.isConnected || chosen !== id) return;
      const group = $tab.series.find((s) => s.id === id)?.group;
      if (group && folded.includes(group)) {
        folded = folded.filter((g) => g !== group);
        void tick().then(() => selectedButton()?.scrollIntoView({ block: 'nearest' }));
      } else selectedButton()?.scrollIntoView({ block: 'nearest' });
    });
    return () => cancelAnimationFrame(frame);
  });
  function move(event: KeyboardEvent) {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    if (event.key === 'Escape' && open) {
      event.preventDefault();
      event.stopPropagation();
      root.querySelector<HTMLButtonElement>('[data-more][aria-expanded="true"]')?.focus();
      open = undefined;
      return;
    }
    const rows = [...root.querySelectorAll<HTMLButtonElement>('[data-series]')];
    const index = rows.findIndex((node) => event.target === node);
    if (index < 0) return;
    const target = ({ ArrowUp: index - 1, ArrowDown: index + 1, Home: 0, End: rows.length - 1 } as const)[event.key];
    if (target === undefined) return;
    event.preventDefault();
    const button = rows[target];
    if (button) {
      button.focus();
      button.click();
    }
  }
  async function act(run: () => void, target: 'selection' | 'value' | 'near' = 'selection') {
    const buttons = [...root.querySelectorAll<HTMLButtonElement>('[data-series]')];
    const index = buttons.findIndex((b) => b.dataset.series === open);
    const near = buttons[index + 1] ?? buttons[index - 1];
    open = undefined;
    run();
    await tick();
    if (document.activeElement !== document.body) return;
    const value = target === 'value' && document.querySelector<HTMLInputElement>('[data-field="letter.A"] input:enabled');
    if (value) value.focus();
    else if (target === 'near' && near?.isConnected) near.focus();
    else selectedButton()?.focus();
  }
</script>

{#snippet row(item: SeriesModel)}
  {const selected = $derived(chosen === item.id)}
  {const rows = $derived(section?.rows.filter((r) => r.series === item.id) ?? [])}
  {const info = $derived(differences(item))}
  {const title = $derived(richText(item.title))}
  {const short = $derived(item.differences.length === 1 ? item.differences[0] : undefined)}
  {const same = $derived(item.same && !item.current)}
  {const reason = $derived(item.problem?.text)}
  {const missing = $derived(!reason && !item.pending && (rows.length === 1 || reference)
    ? [...new Set(columns.flatMap(({ index }) => {
        const cell = rows[0]?.cells[index];
        return cell?.text === null && cell.reason ? [cell.reason] : [];
      }))] : [])}
  <div data-series-row={item.id} class={['row', { selected, current: item.current, child: item.group }]}>
    <button
      class="plain choose" onkeydown={move}
      data-series={item.id}
      aria-pressed={selected}
      title={[selected && t('compare.chosen'), title, ...info, item.stability?.text].filter(Boolean).join('\n')}
      onclick={() => { open = undefined; view.selectSeries(id, item.id); }}
    >
      <span class="name">
        <Sample style={item.style} {selected} kind={sampleKind($tab.plot, item.id)} />
        <span class="label">
          {#if item.current}
            <strong>{t('series.current')}</strong>
          {:else if short?.symbol.length}
            {short.position ?? ''} <RichText value={short.symbol} /> = {short.value} {short.unit}
          {:else}
            <span><RichText value={item.title} /></span>
          {/if}
        </span>
      </span>
      {#each columns as { column, index } (column.id)}
        {const cell = $derived(rows.length === 1 || reference ? rows[0]?.cells[index] : undefined)}
        <span
          class={['value', { old: item.stale && item.current }]}
          title={cell?.reason ?? cell?.text ?? column.info}
        >
          <span class="sr">{richText(column.label)} </span>
          {#if item.pending && !item.current}
            …
          {:else if item.problem && !item.current}
            —
          {:else if cell}
            {cell.text ?? '—'}
          {/if}
        </span>
      {/each}
      {#if same}<span class="note">{t('compare.same')}</span>{/if}
      {#if item.pending || item.stale}
        <span class="note">↻ {item.pending ? t('state.computing') : t('state.stale')}</span>
      {/if}
      {#if reason && !item.current}
        <span class="note problem" title={[reason.text, reason.todo].filter(Boolean).join('\n')}>! {reason.title}</span>
      {:else if item.stability && item.stability.state !== 'stable'}
        <span class="note stability">{item.stability.text}</span>
      {/if}
      {#each missing as explanation (explanation)}<span class="note">{explanation}</span>{/each}
    </button>
    {#if item.remove || item.restore || item.hold || info.length}
      <button class="plain more" onkeydown={move} data-more aria-expanded={open === item.id}
        aria-label={t('compare.more') + ' · ' + title} title={t('compare.more')}
        onclick={() => open = open === item.id ? undefined : item.id}>⋯</button>
    {/if}
  </div>
  {#if open === item.id}
    <div class="actions">
      {#each info as difference, i (i)}<div>{difference}</div>{/each}
      {#if reason}<div>{reason.text} {reason.todo}</div>{/if}
      {#if item.restore}<button onkeydown={move} onclick={() => item.restore && act(item.restore, 'value')}>{t('compare.restore')}</button>{/if}
      {#if item.hold}<button onkeydown={move} onclick={() => item.hold && act(item.hold)}>{t('compare.hold')}</button>{/if}
      {#if item.remove && !item.group}<button onkeydown={move} onclick={() => item.remove && act(item.remove, 'near')}>{t('compare.remove')}</button>{/if}
    </div>
  {/if}
{/snippet}

<section bind:this={root} class="comparison" data-part="comparison" data-area="other"
  aria-label={t('compare.title')} role="group">
  <header>
    <h2>{t('compare.title')}</h2>
    <span title={t('compare.count')}>{$tab.held} / {$tab.limit}</span>
    <button class="pin plain" disabled={!hold.enabled} aria-disabled={!hold.enabled}
      title={[richText(hold.label), hold.key, hold.reason].filter(Boolean).join(' · ')}
      onclick={() => { if (hold.enabled) hold.run(); }}>{t('compare.hold')}</button>
  </header>
  {#if $tab.noCompare && $tab.series.length > 1}<p class="reason">{$tab.noCompare}</p>{/if}
  <div role="group" aria-label={t('area.legend')} class={['list', { one: columns.length === 1, none: !columns.length }]}>
    {#if columns.length}
      <div class="heads">
        <span>{t('compare.variant')}{#if reference}<span> · <RichText value={reference.caption} /></span>{/if}</span>
        {#each columns as { column } (column.id)}
          <span title={column.info}><RichText value={column.label} /></span>
        {/each}
      </div>
    {/if}
    {#if $tab.series[0]}{@render row($tab.series[0])}{/if}
    <div class="scroll">
      {#each $tab.series.filter((s) => !s.current && !s.group) as item (item.id)}
        {@render row(item)}
      {/each}
      {#each $tab.families as family (family.id)}
        {const expanded = $derived(!folded.includes(family.id))}
        <div class="group">
          <button class="plain" aria-expanded={expanded} title={t('compare.range', family.range)}
            onclick={() => folded = expanded ? [...folded, family.id] : folded.filter((g) => g !== family.id)}>
            {expanded ? '▾' : '▸'} <RichText value={family.title} /> · {family.ready}/{family.total}
          </button>
          <button class="plain" aria-label={t('compare.removeFamily')} title={t('compare.removeFamily')}
            onclick={() => act(family.remove)}>×</button>
        </div>
        {#if expanded}
          {#each $tab.series.filter((s) => s.group === family.id) as item (item.id)}
            {@render row(item)}
          {/each}
        {/if}
      {/each}
    </div>
  </div>
</section>
<style>
  .comparison, .list {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .comparison {
    max-height: 71%;
    flex-shrink: 0;
    background: var(--color-surface);
    border-bottom: var(--border-hairline) solid var(--color-border-control);
  }
  header, .group, .row, .name {
    align-items: center;
    display: flex;
    gap: var(--space-2);
  }
  header, .group {
    background: var(--color-surface-2);
    padding: var(--space-2) var(--space-4);
  }
  header { gap: var(--space-4); }
  header span, .note, .heads, .actions, .reason { font: var(--typo-label); color: var(--color-text-muted); }
  .pin { margin-inline-start: auto; }
  .pin:enabled { color: var(--color-accent-text); border-color: var(--color-border-control); }
  .list {
    --columns: minmax(0, 1fr) repeat(2, minmax(0, 25%));
    font-variant-numeric: tabular-nums;
  }
  .one { --columns: minmax(0, 1fr) minmax(0, 34%); }
  .none { --columns: minmax(0, 1fr); }
  .scroll { min-height: 0; overflow-y: auto; overscroll-behavior: contain; }
  .heads, .choose {
    display: grid;
    grid-template-columns: var(--columns);
    column-gap: var(--space-2);
    padding: var(--space-2);
    text-align: right;
    align-items: center;
  }
  .heads {
    padding-inline: var(--space-4) var(--size-button);
    border-block: var(--border-hairline) solid var(--color-border);
  }
  .heads { overflow-wrap: anywhere; }
  .heads span:first-child, .name, .note, .group button { text-align: left; }
  .row { font-size: var(--font-size-sm); gap: 0; border-bottom: var(--border-hairline) solid var(--color-border-subtle); }
  .sr { position: absolute; inset-inline-start: 0; clip-path: inset(50%); white-space: nowrap; }
  .row:hover:not(.selected) { background: var(--color-surface-hover); }
  .selected { background: var(--color-row-current); }
  .child.selected .label { text-decoration: underline; }
  .choose {
    position: relative;
    flex: 1;
    border: 0;
    border-inline-start: var(--border-status) solid transparent;
    border-radius: 0;
    padding-block: 0;
    min-height: var(--size-control);
    overflow-wrap: anywhere;
  }
  .choose:focus-visible, .more:focus-visible, .group button:focus-visible { outline-offset: calc(-1 * var(--border-focus)); }
  .selected button.choose[aria-pressed='true']:enabled { background: transparent; border-inline-start-color: var(--color-accent-text); font-weight: var(--font-weight-semibold); }
  .more {
    margin-inline-end: var(--space-1);
    align-self: flex-start;
    line-height: 1;
    width: var(--size-target-min);
    padding: 0;
  }
  .heads > span:first-child > span { margin-inline-start: var(--space-1); }
  .choose:only-child { margin-inline-end: var(--size-control); }
  .name { min-width: 0; }
  .label { min-width: 0; }
  .label > span { display: block; }
  .child .name { padding-inline-start: var(--space-1); }
  .note { grid-column: 1 / -1; padding-inline-start: calc(var(--layout-swatch) + var(--space-2)); }
  .problem { color: var(--color-negative); }
  .old { color: var(--color-text-muted); }
  .group { padding: var(--space-1); }
  .group button:first-child { flex: 1; }
  .actions, .reason {
    background: var(--color-surface-2);
    margin: 0;
    padding: var(--space-3) var(--space-4);
    overflow-wrap: anywhere;
  }
  .actions button { margin: var(--space-1); }
  @media (forced-colors: active) {
    .selected, .selected button.choose[aria-pressed='true']:enabled, .selected button.more:enabled, .selected .note {
      forced-color-adjust: none;
      color: var(--color-on-accent);
      background: var(--color-accent);
    }
    .selected button.choose[aria-pressed='true']:enabled { border-inline-start-color: var(--color-on-accent); }
    .selected :global(canvas) { background: var(--plot-bg); }
    .selected .value { color: inherit; }
    .selected button:focus-visible {
      box-shadow: none;
      outline-color: var(--color-on-accent);
      outline-offset: calc(-1 * var(--border-focus-ring));
    }
  }
</style>
