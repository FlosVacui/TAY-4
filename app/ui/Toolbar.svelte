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
          disabled={!command.enabled}
          title={[richText(command.label), command.key].filter(Boolean).join(' — ')}
          onclick={command.run}><RichText value={command.label.slice(0, 1)} /></button
        >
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
    overflow: hidden;
    padding: 0 var(--space-4);
  }
  .group {
    display: flex;
    gap: var(--space-2);
  }
  button {
    white-space: nowrap;
  }
</style>
