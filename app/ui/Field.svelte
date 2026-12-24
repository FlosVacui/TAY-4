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
    if (event.key === 'Escape' && !event.shiftKey && draft !== null) {
      // Первый Esc возвращает значение, счёт не прерывает (3.2, раздел 6)
      draft = null;
      event.stopPropagation();
      event.preventDefault();
    } else if (event.key === 'Enter' && !(field.kind === 'formula' && event.shiftKey)) {
      event.preventDefault();
      commit();
      if (wrong) {
        if (wrong.char !== undefined) input.setSelectionRange(wrong.char - 1, wrong.char);
      } else if (!stay) next(input);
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
      role="switch"
      aria-checked={field.text === 'on'}
      checked={field.text === 'on'}
      disabled={field.disabled}
      onchange={(e) => field.commit(e.currentTarget.checked ? 'on' : '')}
    />
  {:else if field.kind === 'formula'}
    <textarea
      id={uid}
      aria-invalid={wrong !== null}
      aria-describedby={wrong ? `${uid}-error` : undefined}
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
    <span class="error negative" id="{uid}-error" role="alert">
      <b aria-hidden="true">!</b> {view.message(wrong.problem).title}
    </span>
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
    padding: 0 var(--space-3);
    width: var(--size-field-value);
  }
  :global([data-area='settings']) input[type='text'],
  :global([data-area='properties']) input[type='text'] {
    padding: 0 var(--space-2);
    width: var(--size-field-num);
  }
  :is(input, textarea)[aria-invalid='true'] {
    background: var(--color-negative-subtle);
    border: var(--border-selected) solid var(--color-negative);
  }
  input[role='switch'] {
    appearance: none;
    background: transparent;
    border: 0;
    border-radius: var(--radius-round);
    cursor: pointer;
    display: grid;
    grid-template-areas: 'track';
    height: var(--size-control);
    margin: 0;
    padding-inline: var(--space-2);
    place-items: center;
    width: calc(var(--size-switch-w) + var(--space-4));
  }
  input[role='switch']::before,
  input[role='switch']::after {
    border-radius: var(--radius-round);
    content: '';
    grid-area: track;
    forced-color-adjust: none;
  }
  input[role='switch']::before {
    background: var(--color-border-control);
    height: var(--size-switch-h);
    width: var(--size-switch-w);
  }
  input[role='switch']::after {
    background: var(--color-surface);
    height: var(--size-switch-knob);
    justify-self: start;
    margin-inline: var(--space-1);
    width: var(--size-switch-knob);
  }
  input[role='switch']:enabled:hover {
    background: var(--color-accent-subtle);
  }
  input[role='switch']:checked::before {
    background: var(--color-accent);
  }
  input[role='switch']:checked::after {
    background: var(--color-on-accent);
    justify-self: end;
  }
  input[role='switch']:disabled {
    cursor: not-allowed;
  }
  input[role='switch']:disabled::before {
    background: var(--color-border-subtle);
  }
  .wide {
    align-items: stretch;
    flex-direction: column;
    min-width: 0;
  }
  textarea {
    font-family: var(--font-family-mono);
    resize: vertical;
  }
  .error {
    flex-basis: 100%;
    font: var(--typo-label);
    overflow-wrap: anywhere;
  }
</style>
