<script lang="ts">
  import type { FieldModel } from '../view';
  import { useView } from '../view';
  import RichText from './RichText.svelte';

  /** `stay` — после Enter фокус остаётся в поле («Значения»). */
  let { field, stay = false }: { field: FieldModel; stay?: boolean } = $props();
  const view = useView();
  const uid = $props.id();

  /** Черновик: `null` — показано принятое значение. */
  let draft = $state<string | null>(null);
  const text = $derived(draft ?? field.text);
  const result = $derived(draft === null ? null : field.check(draft));
  const wrong = $derived(result && !result.ok ? result : null);

  function commit() {
    if (draft === null) return;
    if (field.check(draft).ok) {
      field.commit(draft);
      draft = null;
    }
  }

  function keydown(event: KeyboardEvent) {
    const input = event.currentTarget as HTMLInputElement | HTMLTextAreaElement;
    if (event.key === 'Escape' && draft !== null) {
      // Первый Esc возвращает значение, счёт не прерывает (3.2, раздел 6)
      draft = null;
      event.stopPropagation();
      event.preventDefault();
    } else if (event.key === 'Enter' && !(field.kind === 'formula' && event.shiftKey)) {
      event.preventDefault();
      commit();
      if (wrong?.char !== undefined) input.setSelectionRange(wrong.char - 1, wrong.char);
      else if (!stay) next(input);
      else input.select();
    }
  }

  function next(from: HTMLElement) {
    const all = [...(from.closest('[data-area]')?.querySelectorAll<HTMLElement>('input, select, textarea') ?? [])];
    all[all.indexOf(from) + 1]?.focus();
  }
</script>

<div class={['field', { wide: field.kind === 'formula' }]} data-field={field.id} title={field.hint}>
  <label for={uid}><RichText value={field.label} /></label>
  {#if field.kind === 'choice'}
    <select
      id={uid}
      value={field.text}
      disabled={field.disabled}
      onchange={(e) => field.commit(e.currentTarget.value)}
    >
      {#each field.choices ?? [] as choice (choice.value)}
        <option value={choice.value}>{choice.label}</option>
      {/each}
    </select>
  {:else if field.kind === 'switch'}
    <input
      id={uid}
      type="checkbox"
      checked={field.text === 'on'}
      disabled={field.disabled}
      onchange={(e) => field.commit(e.currentTarget.checked ? 'on' : '')}
    />
  {:else if field.kind === 'formula'}
    <textarea
      id={uid}
      rows="2"
      maxlength="400"
      value={text}
      disabled={field.disabled}
      data-draft={draft !== null}
      oninput={(e) => (draft = e.currentTarget.value)}
      onblur={commit}
      onkeydown={keydown}
    ></textarea>
  {:else}
    <input
      id={uid}
      type="text"
      inputmode="decimal"
      autocomplete="off"
      spellcheck="false"
      maxlength="16"
      value={text}
      disabled={field.disabled}
      data-draft={draft !== null}
      aria-invalid={wrong !== null}
      aria-describedby={wrong ? `${uid}-error` : undefined}
      oninput={(e) => (draft = e.currentTarget.value)}
      onblur={commit}
      onkeydown={keydown}
    />
  {/if}
  {#if field.unit}<span class="muted">{field.unit}</span>{/if}
  {#if wrong}
    <span class="error negative" id="{uid}-error" role="alert">{view.message(wrong.problem).title}</span>
  {/if}
</div>

<style>
  .field {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
  label {
    white-space: nowrap;
  }
  input[type='text'] {
    padding: 0 var(--space-2);
    width: var(--size-field-num);
  }
  input[aria-invalid='true'] {
    border-color: var(--color-negative);
    border-width: var(--border-selected);
  }
  input[type='checkbox'] {
    height: var(--size-target-min);
    min-height: 0;
    width: var(--size-target-min);
  }
  .wide {
    align-items: stretch;
    flex-direction: column;
  }
  .error {
    flex-basis: 100%;
    font: var(--typo-label);
  }
</style>
