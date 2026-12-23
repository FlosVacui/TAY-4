<script lang="ts">
  import { t, useView } from '../view';

  const { notices } = useView();
  const SIGNS = { info: 'i', ok: '✓', warn: '!', error: '✕' };
</script>

<div class="notices" data-part="notices" role="log" aria-live="polite" aria-label={t('area.notices')}>
  {#each $notices as notice (notice.id)}
    <div class={['notice', notice.kind]}>
      <span aria-hidden="true">{SIGNS[notice.kind]}</span>
      <div>
        <strong>{notice.text.title}</strong>
        <p>{notice.text.text} {notice.text.todo}</p>
      </div>
      <button class="plain" aria-label={t('cmd.close')} onclick={notice.close}>✕</button>
    </div>
  {/each}
</div>

<style>
  .notices {
    bottom: var(--space-8);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    position: fixed;
    right: var(--space-7);
    z-index: 20;
  }
  .notice {
    background: var(--color-surface);
    border: var(--border-hairline) solid var(--color-border-control);
    border-inline-start: var(--border-status) solid var(--color-accent);
    box-shadow: var(--shadow-toast);
    display: flex;
    gap: var(--space-4);
    max-width: var(--size-toast-max);
    min-width: var(--size-toast-min);
    padding: var(--space-4);
  }
  .warn {
    border-inline-start-color: var(--color-warning);
  }
  .error {
    border-inline-start-color: var(--color-negative);
  }
  .ok {
    border-inline-start-color: var(--color-positive);
  }
  div {
    flex: 1;
  }
  p {
    margin: 0;
  }
</style>
