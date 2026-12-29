<script lang="ts">
  import katex from 'katex';
  import 'katex/dist/katex.min.css';

  let { latex, block = false }: { latex: string; block?: boolean } = $props();

  // render собирает узлы сам, без innerHTML; команды со ссылками запрещены
  const draw = (node: HTMLElement) => {
    katex.render(latex, node, {
      displayMode: block,
      throwOnError: false,
      trust: false,
      strict: 'ignore',
      maxSize: 20,
      maxExpand: 100,
    });
  };
</script>

<span class="formula" {@attach draw}></span>

<style>
  .formula {
    display: inline-block;
    max-width: 100%;
    overflow-x: auto;
    overflow-y: hidden;
  }
  .formula :global(.katex-display) {
    margin: 0;
  }
  .formula :global(.katex-display > .katex) {
    font-size: var(--font-size-lg);
  }
</style>
