<script lang="ts">
  import type { SchemeModel } from '../view';
  import { t, useView } from '../view';
  import Formula from './Formula.svelte';

  const view = useView();
  const { scheme } = view;

  type Block = SchemeModel['blocks'][number];
  const KEYS: Record<string, Block['position']> = {
    KeyW: 'W',
    KeyR: 'R',
    KeyH: 'H',
    KeyG: 'G',
    KeyN: 'N',
    KeyF: 'f',
    KeyV: 'v',
    KeyZ: 'z',
    KeyQ: 'g',
  };
  const rows = $derived.by(() => {
    const at = (list: string[]) => list.flatMap((p) => $scheme.blocks.find((b) => b.position === p) ?? []);
    const chain = $scheme.order === 'R' ? ['f', 'R', 'N', 'W'] : ['f', 'N', 'R', 'W'];
    return [at(chain), at(['G', 'H']), at(['g', 'v', 'z'])];
  });

  function keydown(event: KeyboardEvent) {
    const position = KEYS[event.code];
    if (!position || event.ctrlKey || event.metaKey || event.altKey) return;
    $scheme.select(position);
    event.preventDefault();
    event.stopPropagation();
  }
  const notes = (block: Block) =>
    [
      block.role,
      block.delay ? t('scheme.delay') : '',
      block.problem ? `${t('scheme.error')}: ${block.problem.text.title}` : '',
    ]
      .filter(Boolean)
      .join('\n');
</script>

<!-- Простой вид: блоки рядами. Линии связей и сумматоры рисует Astra 6.3 -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="area" data-area="scheme" aria-label={$scheme.label} onkeydown={keydown}>
  <h2>{t('area.scheme')}</h2>
  {#each rows as row, i (i)}
    <div class="row">
      {#each row as block (block.position)}
        <button
          class={['block', { wrong: block.problem }]}
          aria-pressed={$scheme.selected === block.position}
          title={notes(block)}
          onclick={() => $scheme.select(block.position)}
        >
          <b>{block.position}</b>
          <Formula latex={block.latex} />
          <small>{block.letters.join(' ')}{block.delay ? ' τ' : ''}{block.problem ? ' !' : ''}</small>
        </button>
      {/each}
    </div>
  {/each}
  {#if $scheme.flags.NL}<p title={t('scheme.nl')}>NL</p>{/if}
  {#if $scheme.flags.NG}<p title={t('scheme.ng')}>NG</p>{/if}
</section>

<style>
  .row {
    display: flex;
    gap: var(--space-3);
    margin-bottom: var(--space-2);
  }
  .block {
    align-items: center;
    display: flex;
    flex: 1;
    flex-direction: column;
    font-size: var(--font-size-sm);
    min-height: calc(2 * var(--space-8));
    min-width: 0;
    overflow: hidden;
    padding: var(--space-1) var(--space-2);
  }
  .block[aria-pressed='true'] {
    background: var(--color-accent-subtle);
    border-color: var(--color-accent);
    border-width: var(--border-selected);
  }
  .wrong {
    border-color: var(--color-negative);
    border-style: dashed;
  }
  /* Не резервируем пустую строку под метку у каждого блока. */
  small:empty {
    display: none;
  }
  small {
    color: var(--color-text-muted);
    min-height: 1em;
  }
  p {
    display: inline-block;
    margin: 0 var(--space-4) 0 0;
  }
</style>
