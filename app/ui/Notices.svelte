<script lang="ts">
  import { untrack } from 'svelte';
  import { t, useView } from '../view';
  import { notice as timing } from '../../docs/design/tokens/tokens.json';
  import RichText from './RichText.svelte';

  const { notices, menu, dialog } = useView();
  let region: HTMLElement;
  let origin: HTMLElement | null = null;
  const signs = { info: 'i', ok: '✓', warn: '!', error: '×' };
  const commands = $derived([
    ...$menu.sections.flatMap((s) => s.groups.flat()),
    ...$menu.toolbar.flat(),
  ]);

  // Таймер принадлежит сообщению. Изменения соседних строк не сбрасывают остаток.
  function autoClose(node: HTMLElement, close: () => void) {
    let remaining = timing.timeout.$value.value;
    let started = 0;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let reading = false;
    let hovering = false;
    let modal = false;

    function pause() {
      if (timer === undefined) return;
      clearTimeout(timer);
      timer = undefined;
      remaining -= performance.now() - started;
    }

    function sync() {
      if (modal || hovering || reading) return pause();
      if (timer !== undefined) return;
      started = performance.now();
      timer = setTimeout(close, remaining);
    }

    const pointer = (event: Event) => {
      hovering = event.type === 'pointerenter';
      sync();
    };
    const focus = (event: FocusEvent) => {
      reading = event.type === 'focusin' || (event.relatedTarget instanceof Node && node.contains(event.relatedTarget));
      sync();
    };
    const unsubscribe = dialog.subscribe((current) => {
      modal = current !== null;
      sync();
    });
    node.addEventListener('pointerenter', pointer);
    node.addEventListener('pointerleave', pointer);
    node.addEventListener('focusin', focus);
    node.addEventListener('focusout', focus);
    return () => {
      unsubscribe();
      pause();
      node.removeEventListener('pointerenter', pointer);
      node.removeEventListener('pointerleave', pointer);
      node.removeEventListener('focusin', focus);
      node.removeEventListener('focusout', focus);
    };
  }

  function remember(event: FocusEvent) {
    const from = event.relatedTarget;
    if (from instanceof HTMLElement && !region.contains(from) && !from.closest('dialog')) origin = from;
  }

  function remove(button: HTMLElement, close: () => void) {
    const row = button.closest('.notice');
    if (row?.contains(document.activeElement)) {
      const sibling = row.nextElementSibling ?? row.previousElementSibling;
      const next = sibling?.querySelector<HTMLElement>('button:enabled');
      if (next) next.focus();
      else if (origin?.isConnected) origin.focus();
      else document.querySelector<HTMLElement>('[data-area="tabs"] [aria-selected="true"]')?.focus();
    }
    close();
  }

  function dismiss(event: KeyboardEvent, close: () => void) {
    if (event.key !== 'Escape' || event.shiftKey || event.altKey || event.ctrlKey || event.metaKey) return;
    event.preventDefault();
    event.stopPropagation();
    remove(event.currentTarget as HTMLElement, close);
  }
</script>

<div
  bind:this={region}
  class="notices"
  data-part="notices"
  role="log"
  aria-live="polite"
  aria-relevant="additions text"
  aria-label={t('area.notices')}
  onfocusin={remember}
>
  {#each $notices as notice (notice.id)}
    <div
      class={['notice', notice.kind]}
      role={notice.kind === 'error' ? 'alert' : 'status'}
      {@attach (node) => untrack(() => {
        if (notice.actions.length || notice.kind === 'warn' || notice.kind === 'error') return;
        return autoClose(node, notice.close);
      })}
    >
      <span class="sign" aria-hidden="true">{signs[notice.kind]}</span>
      <div class="message">
        <strong>{notice.text.title}</strong>
        {#if notice.text.text}<p>{notice.text.text}</p>{/if}
        {#if notice.text.todo}<p>{notice.text.todo}</p>{/if}
        {#if notice.actions.length}
          <div class="actions">
            {#each notice.actions.map((id) => commands.find((c) => c.id === id)) as command, i (notice.actions[i])}
              {#if command}
                <button
                  disabled={!command.enabled}
                  title={command.key}
                  onkeydown={(e) => dismiss(e, notice.close)}
                  onclick={command.run}><RichText value={command.label} /></button
                >
              {:else}
                <button disabled>{t('notice.unavailable')}</button>
              {/if}
            {/each}
          </div>
        {/if}
      </div>
      <button
        class="plain"
        aria-label={t('cmd.close')}
        onkeydown={(e) => dismiss(e, notice.close)}
        onclick={(event) => remove(event.currentTarget, notice.close)}>×</button
      >
    </div>
  {/each}
</div>

<style>
  .notices {
    bottom: var(--layout-status);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    inset-inline-end: 0;
    max-height: calc(100% - var(--layout-status) - var(--layout-toolbar) - var(--layout-menu) - var(--space-8));
    max-width: min(calc(var(--size-toast-max) + var(--space-8)), 100%);
    overflow: auto;
    padding: var(--space-6);
    pointer-events: none;
    position: fixed;
    z-index: var(--layer-notices);
  }
  .notice {
    --tone: var(--color-accent-text);
    align-items: start;
    background: var(--color-surface);
    border: var(--border-hairline) solid var(--color-border-control);
    border-inline-start: var(--border-status) solid var(--tone);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-toast);
    display: flex;
    gap: var(--space-4);
    min-width: var(--size-toast-min);
    padding: var(--space-5);
    pointer-events: auto;
  }
  .ok {
    --tone: var(--color-positive);
  }
  .warn {
    --tone: var(--color-warning);
    background: var(--color-warning-subtle);
  }
  .error {
    --tone: var(--color-negative);
    background: var(--color-negative-subtle);
  }
  .message {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .sign {
    background: var(--tone);
    border-radius: var(--radius-round);
    color: var(--color-surface);
    display: grid;
    font-weight: var(--font-weight-bold);
    height: var(--size-toast-icon);
    place-items: center;
    width: var(--size-toast-icon);
  }
  @media (forced-colors: active) {
    .sign {
      forced-color-adjust: none;
      background: var(--color-text);
      color: var(--color-surface);
    }
  }
  p {
    margin: var(--space-1) 0 0;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    margin-top: var(--space-4);
  }
  .plain {
    font-size: var(--font-size-xl);
    padding: 0;
    width: var(--size-control);
  }
</style>
