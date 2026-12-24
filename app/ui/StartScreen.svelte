<script lang="ts">
  import type { StartModel } from '../view';
  import { t, useView } from '../view';

  let { start }: { start: StartModel } = $props();
  const view = useView();
</script>

<section class="start" data-area="other" aria-label={t('start.title')}>
  <h2>{t('start.title')}</h2>
  <p>
    <button class="main" onclick={() => view.closeStart()}>{t('start.new')}</button>
    <button onclick={() => view.run('file.open')}>{t('start.open')}</button>
  </p>
  {#if start.drafts.length > 0}
    <h3>{t('start.drafts')}</h3>
    {#each start.drafts as draft (draft.id)}
      <p>
        {draft.name ?? t('status.unnamed')}, {draft.time}
        <button onclick={() => start.open({ draft: draft.id })}>{t('start.openDraft')}</button>
        <button onclick={() => start.removeDraft(draft.id)}>{t('start.removeDraft')}</button>
      </p>
    {/each}
  {/if}
  <h3>{t('start.recent')}</h3>
  {#each start.recent as file (file.id)}
    <p><button class="plain" title={file.path} onclick={() => start.open({ recent: file.id })}>{file.name}</button></p>
  {:else}
    <p class="muted">{t('start.noRecent')}</p>
  {/each}
  <h3>{t('start.examples')}</h3>
  {#each start.examples as example (example.id)}
    <p>
      <button class="plain" onclick={() => start.open({ example: example.id })}>{example.title}</button>
      <span class="muted">{example.note}</span>
    </p>
  {/each}
</section>

<style>
  .start {
    flex: 1;
    overflow: auto;
    padding: var(--space-8);
  }
  h3 {
    font: var(--typo-heading);
    margin: var(--space-7) 0 var(--space-3);
  }
  p {
    margin: 0 0 var(--space-2);
  }
</style>
