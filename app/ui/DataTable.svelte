<script lang="ts">
  import type { TableModel } from '../view';
  import { t } from '../view';
  import RichText from './RichText.svelte';

  let { table }: { table: TableModel } = $props();
  let chosen = $state(-1);

  function keydown(event: KeyboardEvent) {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (step) {
      chosen = Math.max(0, Math.min(table.rows.length - 1, chosen + step));
      event.preventDefault();
    } else if (event.key === 'Enter') table.rows[chosen]?.accept?.();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div class="scroll" data-area="table" tabindex="0" role="region" aria-label={t('area.plot')} onkeydown={keydown}>
  <table>
    <thead>
      <tr>
        {#each table.columns as column, i (i)}
          <th class={column.align}><RichText value={column.label} /></th>
        {/each}
        <th></th>
      </tr>
    </thead>
    <tbody>
      {#each table.rows as row, r (r)}
        <tr class={{ current: row.current, chosen: r === chosen }} onclick={() => (chosen = r)}>
          {#each row.cells as cell, i (i)}
            <td class="{table.columns[i]?.align} {cell.code ?? ''}" title={cell.hint}>
              {cell.text}
              {#if cell.code === 'best'}<small>{t('table.best')}</small>{/if}
            </td>
          {/each}
          <td>
            {#if row.accept}<button onclick={row.accept}>{t('cmd.acceptLetters')}</button>{/if}
          </td>
        </tr>
      {:else}
        <tr><td colspan={table.columns.length + 1} class="muted">{t('table.empty')}</td></tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .scroll {
    height: 100%;
    overflow: auto;
    scroll-padding-block-start: var(--size-control);
  }
  table {
    border-collapse: collapse;
  }
  th,
  td {
    border-bottom: var(--border-hairline) solid var(--color-border-subtle);
    padding: var(--space-2) var(--space-6);
  }
  th {
    background: var(--color-surface-2);
    position: sticky;
    top: 0;
  }
  .right {
    text-align: right;
  }
  .left {
    text-align: left;
  }
  .stable {
    color: var(--color-positive);
  }
  .unstable {
    color: var(--color-negative);
  }
  .best {
    font-weight: var(--font-weight-semibold);
  }
  .current {
    background: var(--color-row-current);
  }
  .chosen {
    outline: var(--border-selected) solid var(--color-accent);
    outline-offset: calc(-1 * var(--border-focus));
  }
</style>
