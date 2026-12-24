<script lang="ts">
  import { t, useView } from '../view';

  const { status } = useView();
</script>

<footer data-area="other" data-part="status" aria-label={t('area.status')}>
  <span title={$status.file.path}>
    {$status.file.name}{#if $status.file.dirty}<span class="muted"> · {t('status.unsaved')}</span>{/if}
    {#if $status.file.problem}<span class="negative">{$status.file.problem}</span>{/if}
  </span>
  {#if $status.stability}
    <span class={$status.stability.stale ? 'muted' : $status.stability.state}>{$status.stability.text}</span>
  {/if}
  <span>{$status.openAt}</span>
  <span>{$status.mode}</span>
  <span class={{ negative: $status.problem }} title={$status.problem?.text.title}>{$status.calc}</span>
</footer>

<style>
  footer {
    align-items: center;
    background: var(--color-surface);
    border-top: var(--border-hairline) solid var(--color-border);
    display: flex;
    gap: var(--space-8);
    height: var(--layout-status);
    overflow: hidden;
    padding: 0 var(--space-4);
    white-space: nowrap;
  }
  .stable {
    color: var(--color-positive);
  }
  .unstable {
    color: var(--color-negative);
  }
</style>
