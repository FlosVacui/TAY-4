<script lang="ts">
  import { tick } from 'svelte';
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
  let submitted = $state(false);
  const wrong = $derived(result && !result.ok && (submitted || result.problem.reason !== 'incomplete')
    ? result : null);

  function change(event: Event & { currentTarget: HTMLInputElement | HTMLTextAreaElement }) {
    submitted = false;
    draft = event.currentTarget.value;
  }

  function commit() {
    if (draft === null) return;
    submitted = true;
    if (field.check(draft).ok) {
      field.commit(draft);
      draft = null;
    }
  }

  async function keydown(event: KeyboardEvent) {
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
        return;
      }
      // Принятая запись может отличаться от черновика. Замена value сбрасывает выделение.
      await tick();
      if (document.activeElement !== input) return;
      if (stay) input.select();
      else next(input);
    }
  }

  function next(from: HTMLElement) {
    const group = from.closest('[data-area]');
    if (!group) return;
    const all = [...group.querySelectorAll<HTMLElement>('input:enabled, select:enabled, textarea:enabled')];
    const target = all[all.indexOf(from) + 1];
    target?.focus();
    if (target instanceof HTMLTextAreaElement || (target instanceof HTMLInputElement && target.type === 'text')) {
      target.select();
    }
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
      oninput={change}
      onblur={commit}
      onkeydown={keydown}
    ></textarea>
  {:else}
    <input
      id={uid}
      type="text"
      inputmode="decimal"
      title={[field.hint, text].filter(Boolean).join(' — ')}
      autocomplete="off"
      spellcheck="false"
      maxlength="16"
      value={text}
      disabled={field.disabled}
      data-draft={draft !== null}
      aria-invalid={wrong !== null}
      aria-describedby={wrong ? `${uid}-error` : undefined}
      oninput={change}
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
  :global([data-area='properties']) input[type='text'] {
    padding: 0 var(--space-2);
    width: var(--size-field-param);
  }
  :global([data-area='settings']) input[type='text'] {
    padding: 0 var(--space-1);
    width: var(--size-field-num);
  }
  :global([data-area='settings']) .field {
    position: relative;
  }
  :global([data-area='settings']) .error {
    background: var(--color-negative-subtle);
    border: var(--border-hairline) solid var(--color-negative);
    border-radius: var(--radius-sm);
    box-shadow: var(--shadow-toast);
    inset-block-start: calc(100% + var(--space-1));
    inset-inline-start: 0;
    max-width: var(--size-field-error);
    padding: var(--space-2) var(--space-3);
    position: absolute;
    width: max-content;
    z-index: var(--layer-field-error);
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
