<script lang="ts">
  import type { ProblemModel } from '../view';
  import { useView } from '../view';
  import RichText from './RichText.svelte';

  let { problem }: { problem: ProblemModel } = $props();
  const view = useView();
  const menu = view.menu;
  const commands = $derived(
    $menu.sections.flatMap((s) => s.groups.flat()).filter((c) => problem.actions.includes(c.id)),
  );
</script>

<div class={['problem', { info: problem.problem.severity === 'info' }]} role="alert">
  <strong>{problem.text.title}</strong>
  {#if problem.text.text}<p>{problem.text.text}</p>{/if}
  {#if problem.text.todo}<p class="muted">{problem.text.todo}</p>{/if}
  {#if problem.goTo || problem.actions.length > 0}
    <p>
      {#if problem.goTo}
        <button onclick={problem.goTo}>{problem.problem.at?.position}</button>
      {/if}
      {#each commands as command (command.id)}
        <button onclick={command.run}><RichText value={command.label} /></button>
      {/each}
    </p>
  {/if}
</div>

<style>
  .problem {
    background: var(--color-negative-subtle);
    border-inline-start: var(--border-status) solid var(--color-negative);
    padding: var(--space-4) var(--space-6);
  }
  .problem.info {
    background: var(--color-surface-2);
    border-color: var(--color-border-control);
  }
  p {
    margin: var(--space-2) 0 0;
  }
</style>
