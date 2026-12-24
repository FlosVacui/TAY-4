<script lang="ts">
  import type { CommandModel } from '../view';
  import { t, useView } from '../view';
  import RichText from './RichText.svelte';

  const { menu } = useView();
  let open = $state(-1);

  function run(command: CommandModel) {
    open = -1;
    command.run();
  }
  function keydown(event: KeyboardEvent) {
    if (open < 0) return;
    const count = $menu.sections.length;
    if (event.key === 'Escape') open = -1;
    else if (event.key === 'ArrowRight') open = (open + 1) % count;
    else if (event.key === 'ArrowLeft') open = (open + count - 1) % count;
    else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      const items = [...document.querySelectorAll<HTMLElement>('.menu [role^="menuitem"]:not(:disabled)')];
      const at = items.indexOf(document.activeElement as HTMLElement);
      items[(at + (event.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length]?.focus();
    } else return;
    event.preventDefault();
    event.stopPropagation();
  }
  function leave(event: FocusEvent) {
    const next = event.relatedTarget as Node | null;
    if (!(event.currentTarget as HTMLElement).contains(next)) open = -1;
  }
</script>

<div
  class="bar"
  data-area="menu"
  role="menubar"
  tabindex="-1"
  aria-label={t('area.menu')}
  onkeydown={keydown}
  onfocusout={leave}
>
  {#each $menu.sections as section, i (i)}
    <div class="item">
      <button
        class="plain"
        role="menuitem"
        aria-haspopup="menu"
        aria-expanded={open === i}
        onclick={() => (open = open === i ? -1 : i)}
        onpointerenter={() => open >= 0 && (open = i)}>{section.title}</button
      >
      {#if open === i}
        <div class="menu" role="menu">
          {#each section.groups as group, g (g)}
            {#if g > 0}<hr />{/if}
            {#each group as command (command.id)}
              <button
                class="plain"
                role={command.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
                aria-checked={command.checked}
                disabled={!command.enabled}
                onclick={() => run(command)}
              >
                <span class="check" aria-hidden="true">{command.checked ? '✓' : ''}</span>
                <span class="label"><RichText value={command.label} /></span>
                <kbd>{command.key}</kbd>
              </button>
            {/each}
          {/each}
        </div>
      {/if}
    </div>
  {/each}
</div>

<style>
  .bar {
    background: var(--color-surface);
    display: flex;
    height: var(--layout-menu);
  }
  .bar button {
    border-radius: 0;
    min-height: var(--layout-menu);
  }
  .item {
    position: relative;
  }
  .menu {
    background: var(--color-surface);
    border: var(--border-hairline) solid var(--color-border-control);
    box-shadow: var(--shadow-popover);
    left: 0;
    min-width: var(--size-palette-field);
    position: absolute;
    top: 100%;
    z-index: 10;
  }
  .menu button {
    display: flex;
    gap: var(--space-4);
    text-align: left;
    width: 100%;
  }
  .label {
    flex: 1;
    white-space: nowrap;
  }
  .check {
    width: 1em;
  }
  kbd {
    color: var(--color-text-muted);
    font: var(--typo-label);
  }
  hr {
    border: 0;
    border-top: var(--border-hairline) solid var(--color-border);
    margin: var(--space-1) 0;
  }
</style>
