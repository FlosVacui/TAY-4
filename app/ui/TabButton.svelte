<script lang="ts">
  import type { TabId } from '../view';
  import { t } from '../view';

  let { tab, label, active, select, status = 'none', entry, onfocus, onblur }: {
    tab?: TabId;
    entry?: boolean;
    onfocus?: () => void;
    onblur?: () => void;
    label: string;
    active: boolean;
    select(): void;
    status?: 'busy' | 'stale' | 'error' | 'none';
  } = $props();

  const marks = {
    busy: ['…', 'state.computing'],
    stale: ['↻', 'state.stale'],
    error: ['!', 'state.error'],
  } as const;
  const mark = $derived(status === 'none' ? null : marks[status]);

  // Один вход по Tab. Глобальные сочетания остаются у реестра команд.
  function navigate(event: KeyboardEvent) {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const current = event.currentTarget as HTMLButtonElement;
    const list = current.closest('[role="tablist"]');
    if (!list) return;
    const tabs = [...list.querySelectorAll<HTMLButtonElement>('button[role="tab"]')];
    const index = tabs.indexOf(current);
    let next;
    switch (event.key) {
      case 'ArrowLeft': next = tabs.at(index - 1); break;
      case 'ArrowRight': next = tabs[index + 1] ?? tabs[0]; break;
      case 'Home': next = tabs[0]; break;
      case 'End': next = tabs.at(-1); break;
      default: return;
    }
    event.preventDefault();
    event.stopPropagation();
    next?.focus();
    // В исследовании запуск счёта требует подтверждения. Виды меняются сразу.
    if (!tab) next?.click();
  }
</script>

<button
  role="tab"
  class={{ segment: !tab }}
  aria-selected={active}
  aria-label={mark ? [label, t(mark[1])].join(' — ') : label}
  title={mark ? t(mark[1]) : undefined}
  tabindex={(entry ?? active) ? 0 : -1}
  data-tab={tab}
  {onfocus}
  {onblur}
  onclick={select}
  onkeydown={navigate}
>
  {label}{#if mark}<span aria-hidden="true">{mark[0]}</span>{/if}
</button>

<style>
  button {
    background: transparent;
    border-color: transparent;
    border-radius: 0;
    color: var(--color-text-muted);
    white-space: nowrap;
  }
  button:enabled:hover {
    color: var(--color-text);
    border-color: transparent;
  }
  button:not(.segment)[aria-selected='true']:enabled {
    background: var(--color-surface);
    border-bottom: var(--border-selected) solid var(--color-tab-indicator);
    color: var(--color-text);
    font-weight: var(--font-weight-semibold);
  }
  span {
    font-weight: var(--font-weight-bold);
    margin-inline-start: var(--space-2);
  }
  button.segment:enabled:hover {
    background: var(--color-surface-hover);
    border-color: var(--color-text-muted);
  }
  button.segment:enabled:active {
    background: var(--color-surface-pressed);
  }
  button.segment {
    background: var(--color-surface);
    border: var(--border-hairline) solid var(--color-border-control);
    color: var(--color-text);
  }
  .segment:not(:first-child) {
    border-inline-start: 0;
  }
  .segment:first-child {
    border-start-start-radius: var(--radius-md);
    border-end-start-radius: var(--radius-md);
  }
  .segment:last-child {
    border-start-end-radius: var(--radius-md);
    border-end-end-radius: var(--radius-md);
  }
  :global(.wrapped) button.segment {
    border-inline-start-width: var(--border-hairline);
    border-inline-start-style: solid;
    border-radius: var(--radius-md);
  }
  button.segment[aria-selected='true'] {
    background: var(--color-accent);
    border-color: var(--color-accent);
    color: var(--color-on-accent);
  }
  button.segment[aria-selected='true']:hover {
    background: var(--color-accent-hover);
  }
  button.segment[aria-selected='true']:active {
    background: var(--color-accent-pressed);
  }
</style>
