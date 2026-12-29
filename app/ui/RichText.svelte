<script lang="ts">
  import type { Rich } from '../view';

  let { value }: { value: Rich } = $props();
</script>

{#each value as part, i (i)}{#if part.style === 'sub'}<sub>{part.text}</sub
    >{:else if part.style === 'sup'}<sup>{part.text}</sup>{:else if part.style === 'italic'}<i
      >{part.text}</i
    >{:else}{part.text}{/if}{/each}

<style>
  sub,
  sup {
    font-size: var(--font-size-sm);
    line-height: 0;
  }
</style>
