<script lang="ts">
  import type { Lang, WasmCore } from '../contract';
  import type { Theme } from '../view';
  import Stand from './Stand.svelte';
  import { STATES } from './states';

  let { core }: { core: WasmCore } = $props();
  const query = new URLSearchParams(location.search);
  // Снимки и тесты открывают состояние адресом: ?id=freq-stale&lang=en&theme=hc&bare
  const bare = query.has('bare');
  let id = $state(query.get('id') ?? 'freq-ready');
  let lang = $state((query.get('lang') ?? 'ru') as Lang);
  let theme = $state((query.get('theme') ?? 'light') as Theme);
  const spec = $derived(STATES.find((s) => s.id === id) ?? STATES[0]);
  const groups = [...new Set(STATES.map((s) => s.group))];

  /** Сменить состояние без перезагрузки: так аудит успевает пройти всю витрину. */
  Object.assign(window, {
    showState(next: string, words: Lang) {
      id = next;
      lang = words;
    },
  });

  $effect(() => {
    const latency = query.get('latency');
    if (!bare) history.replaceState(null, '', `?${new URLSearchParams({ id, lang, theme, ...(latency && { latency }) })}`);
  });
</script>

<div class="page">
  {#if !bare}
    <nav>
      <p><a href="ui.html">Страница программы</a></p>
      <p>
        <select bind:value={lang} aria-label="Язык">
          <option value="ru">RU</option>
          <option value="en">EN</option>
        </select>
        <select bind:value={theme} aria-label="Тема">
          <option value="light">светлая</option>
          <option value="dark">тёмная</option>
          <option value="hc">контраст</option>
        </select>
      </p>
      {#each groups as group (group)}
        <details open={group === spec?.group}>
          <summary>{group}</summary>
          {#each STATES.filter((s) => s.group === group) as state (state.id)}
            <button class="plain" aria-current={state.id === id} onclick={() => (id = state.id)}>
              {state.title}
            </button>
          {/each}
        </details>
      {/each}
    </nav>
  {/if}
  {#if spec}
    {#key `${id} ${lang} ${theme}`}<Stand {core} {spec} {lang} {theme} />{/key}
  {:else}
    <p>Нет состояния «{id}»</p>
  {/if}
</div>

<style>
  .page {
    display: flex;
    height: 100%;
  }
  nav {
    border-inline-end: var(--border-hairline) solid var(--color-border);
    overflow: auto;
    padding: var(--space-4);
    width: var(--layout-task);
  }
  button {
    display: block;
    text-align: left;
    width: 100%;
  }
  button[aria-current='true'] {
    background: var(--color-accent-subtle);
  }
</style>
