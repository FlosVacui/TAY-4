<script lang="ts">
  import type { DialogModel } from '../view';
  import { t } from '../view';
  import Field from './Field.svelte';
  import ProblemBox from './ProblemBox.svelte';
  import RichText from './RichText.svelte';

  /** `inline` — витрина показывает диалог на месте, а не поверх окна. */
  let { dialog, inline = false }: { dialog: DialogModel; inline?: boolean } = $props();

  const title = $derived.by(() => {
    if (dialog.kind === 'message') return dialog.text.title;
    if (dialog.kind === 'form') return dialog.title;
    return t(`dlg.${dialog.kind}`);
  });
  const close = () => ('cancel' in dialog ? dialog.cancel() : dialog.close());

  const show = (node: HTMLDialogElement) => {
    if (inline) node.show();
    else node.showModal();
  };
  function submit(event: SubmitEvent) {
    event.preventDefault();
    if ('ok' in dialog) dialog.ok();
  }
</script>

<dialog
  class={{ inline }}
  data-area="dialog"
  data-kind={dialog.kind}
  aria-label={title}
  {@attach show}
  oncancel={(e) => {
    e.preventDefault();
    close();
  }}
>
  <form onsubmit={submit}>
    <h2>{title}</h2>
    {#if dialog.kind === 'message'}
      {#if dialog.text.text}<p>{dialog.text.text}</p>{/if}
      {#if dialog.text.todo}<p class="muted">{dialog.text.todo}</p>{/if}
    {:else if dialog.kind === 'about'}
      <p>{t('app.name')}. {t('dlg.version', { version: dialog.version })}</p>
      <p>{t('dlg.aboutText')}</p>
    {:else if dialog.kind === 'keys'}
      <table>
        <tbody>
          {#each dialog.list as row, i (i)}
            <tr><td><kbd>{row.key}</kbd></td><td><RichText value={row.label} /></td></tr>
          {/each}
        </tbody>
      </table>
    {:else}
      {#if dialog.kind === 'page'}
        <div class="sheet">{#if dialog.preview}<img src={dialog.preview} alt="" />{/if}</div>
      {/if}
      {#each dialog.fields as field (field.id)}<Field {field} />{/each}
      {#if dialog.problem}<ProblemBox problem={dialog.problem} />{/if}
    {/if}
    <menu>
      {#if dialog.kind === 'message'}
        {#each dialog.buttons as button, i (i)}
          <button class={{ main: button.main }} type="button" onclick={button.run}>{button.label}</button>
        {/each}
      {:else if 'ok' in dialog}
        <button class="main">{t('dlg.ok')}</button>
        <button type="button" onclick={close}>{t('dlg.cancel')}</button>
      {:else}
        <button type="button" onclick={close}>{t('cmd.close')}</button>
      {/if}
    </menu>
  </form>
</dialog>

<style>
  dialog {
    background: var(--color-surface);
    border: var(--border-hairline) solid var(--color-border-control);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-popover);
    color: inherit;
    max-height: 90vh;
    max-width: var(--size-palette);
    min-width: var(--size-toast-min);
    overflow: auto;
    padding: var(--space-7);
  }
  dialog::backdrop {
    background: var(--color-scrim);
  }
  .inline {
    margin: 0;
    position: static;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }
  p {
    margin: 0;
  }
  menu {
    display: flex;
    gap: var(--space-4);
    justify-content: flex-end;
    margin: var(--space-4) 0 0;
    padding: 0;
  }
  .sheet {
    background: var(--print-paper);
    border: var(--border-hairline) solid var(--color-border);
    height: var(--layout-view-min-h);
  }
  .sheet img {
    height: 100%;
    width: 100%;
  }
  td {
    padding: var(--space-1) var(--space-6) var(--space-1) 0;
  }
</style>
