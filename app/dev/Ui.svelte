<script lang="ts">
  import type { Lang, WasmCore } from '../contract';
  import type { TabId, Theme } from '../view';
  import { TAB_IDS } from '../view';
  import Stand from './Stand.svelte';
  import { NORMAL } from './fake-core';
  import { SCENARIOS } from './samples';
  import type { Stand as StandType } from './stand';

  let { core }: { core: WasmCore } = $props();
  const query = new URLSearchParams(location.search);
  const pick = <T extends string>(name: string, allowed: readonly T[], other: T): T =>
    allowed.find((v) => v === query.get(name)) ?? other;

  const ids = SCENARIOS.map((s) => s.id);
  let scenario = $state(pick('scenario', ids, 'uc-05'));
  const tab: TabId = pick('tab', TAB_IDS, 'freq');
  const lang: Lang = pick('lang', ['ru', 'en'], 'ru');
  const theme: Theme = pick('theme', ['light', 'dark', 'hc', 'system'], 'light');
  const spec = { id: 'ui', group: '', title: '', options: { scenario: pick('scenario', ids, 'uc-05'), tab } };

  let mode = $state('normal');
  const stand = () => (window as unknown as { stand: StandType }).stand;
  const MODES = {
    normal: ['обычный', NORMAL],
    slow: ['долгий, кусками', { ...NORMAL, delay: 200, parts: 20 }],
    deaf: ['не отвечает', { ...NORMAL, deaf: true }],
  } as const;
</script>

<div class="page">
  <!-- Подписи стенда не переводятся: в программу он не входит -->
  <nav>
    <label>
      Сценарий
      <select bind:value={scenario} onchange={() => stand().open(scenario)}>
        {#each SCENARIOS as item (item.id)}<option value={item.id}>{item.id}: {item.title}</option>{/each}
      </select>
    </label>
    <label>
      Счёт
      <select
        bind:value={mode}
        onchange={() => (stand().engine.behaviour = MODES[mode as keyof typeof MODES][1])}
      >
        {#each Object.entries(MODES) as [id, [name]] (id)}<option value={id}>{name}</option>{/each}
      </select>
    </label>
    <button onclick={() => stand().crash()}>Уронить ядро</button>
    <a href="states.html">Витрина состояний</a>
  </nav>
  <Stand {core} {spec} {lang} {theme} />
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  nav {
    align-items: center;
    display: flex;
    gap: var(--space-6);
    padding: var(--space-1) var(--space-4);
  }
</style>
