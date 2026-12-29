<script lang="ts">
  import { richText, t, useView } from '../view';
  import RichText from './RichText.svelte';

  const { menu } = useView();
</script>

<div class="toolbar" role="toolbar" aria-label={t('area.toolbar')}>
  {#each $menu.toolbar as group, g (g)}
    <div class="group">
      {#each group as command (command.id)}
        <button
          class={{ main: command.id === 'calc.recalc', plain: command.id !== 'calc.recalc' }}
          disabled={!command.enabled}
          aria-pressed={command.checked}
          title={[richText(command.label), command.key, command.reason].filter(Boolean).join(' · ')}
          onclick={command.run}
        >
          <RichText value={command.label.slice(0, 1)} />
          {#if command.id === 'calc.recalc' && command.key}<kbd>{command.key}</kbd>{/if}
        </button>
      {/each}
    </div>
  {/each}
</div>

<style>
  .toolbar {
    align-items: center;
    background: var(--color-surface-2);
    border-block: var(--border-hairline) solid var(--color-border);
    display: flex;
    gap: var(--space-6);
    height: var(--layout-toolbar);
    overflow-x: auto;
    scrollbar-width: thin;
    flex: none;
    padding: 0 var(--space-4);
  }
  .group {
    display: flex;
    gap: var(--space-2);
  }
  .group + .group {
    border-inline-start: var(--border-hairline) solid var(--color-border);
    padding-inline-start: var(--space-4);
  }
  button {
    min-height: var(--size-button);
    white-space: nowrap;
  }
  kbd {
    border: var(--border-hairline) solid currentColor;
    border-radius: var(--radius-sm);
    font: var(--typo-label);
    margin-inline-start: var(--space-2);
    padding: 0 var(--space-2);
  }
</style>
