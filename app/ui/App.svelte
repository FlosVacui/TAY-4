<script lang="ts">
  import { tick } from 'svelte';
  import TabButton from './TabButton.svelte';
  import type { Area, TabId } from '../view';
  import { t, useView } from '../view';
  import './base.css';
  import Dialog from './Dialog.svelte';
  import Indicators from './Indicators.svelte';
  import MenuBar from './MenuBar.svelte';
  import Notices from './Notices.svelte';
  import Properties from './Properties.svelte';
  import Scheme from './Scheme.svelte';
  import StartScreen from './StartScreen.svelte';
  import StatusBar from './StatusBar.svelte';
  import TabArea from './TabArea.svelte';
  import Toolbar from './Toolbar.svelte';
  import Values from './Values.svelte';

  /** `menu: false` — меню рисует система: macOS. */
  let { menu = true }: { menu?: boolean } = $props();
  const view = useView();
  const { tabs, options, dialog, start } = view;
  let focusedTab = $state<TabId>();

  $effect(() => {
    document.documentElement.dataset.theme = $options.theme;
    document.documentElement.lang = $options.lang;
  });

  async function keydown(event: KeyboardEvent) {
    const target = event.target as HTMLElement;
    // Отмена правки текста — дело поля (ADR-0005, раздел 2, п. 6)
    if (target.dataset.draft === 'true' && event.code === 'KeyZ') return;
    const area = (target.closest<HTMLElement>('[data-area]')?.dataset.area ?? 'other') as Area;
    const { code, shiftKey: shift, altKey: alt, repeat } = event;
    if (view.press({ code, mod: event.ctrlKey || event.metaKey, shift, alt, repeat }, area)) {
      event.preventDefault();
      // После команды реестра синхронизируем только ряд, в котором уже работали.
      const row = target.closest('[role="tablist"]');
      if (!row || !(event.ctrlKey || event.metaKey)) return;
      await tick();
      if (row.contains(document.activeElement)) {
        row.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
      } else if (!row.isConnected && document.activeElement === document.body) {
        document.querySelector<HTMLElement>('[data-area="tabs"] [aria-selected="true"]')?.focus();
      }
    }
  }
</script>

<svelte:window onkeydown={keydown} />

<!-- Подписи компонентов читают словарь: при смене языка окно строится заново -->
{#key $options.lang}
  <div class="window" data-part="window">
    {#if menu}<MenuBar />{/if}
    <Toolbar />
    <main>
      <div class="left">
        <Scheme />
        <Properties />
        <Values />
      </div>
      {#if $start}
        <StartScreen start={$start} />
      {:else}
        <div class="center" data-part="center">
          <div class="tabs" data-area="tabs" role="tablist" aria-label={t('area.tabs')}>
            {#each $tabs.items as item (item.id)}
              <TabButton
                tab={item.id}
                label={item.label}
                active={item.id === $tabs.active}
                entry={item.id === (focusedTab ?? $tabs.active)}
                onfocus={() => (focusedTab = item.id)}
                onblur={() => (focusedTab = undefined)}
                select={item.select}
                status={item.status}
              />
            {/each}
          </div>
          {#key $tabs.active}<TabArea id={$tabs.active} />{/key}
        </div>
      {/if}
      <aside><Indicators /></aside>
    </main>
    <StatusBar />
  </div>
  <Notices />
  {#if $dialog}{#key $dialog.kind}<Dialog dialog={$dialog} />{/key}{/if}
{/key}

<style>
  .window {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  main {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .left {
    border-inline-end: var(--border-hairline) solid var(--color-border);
    background: var(--color-surface);
    display: flex;
    flex-direction: column;
    min-height: 0;
    width: var(--layout-left);
  }
  .left :global([data-area='scheme']) {
    flex: none;
  }
  .left :global([data-area='properties']) {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  .left :global([data-area='values']) {
    flex: none;
    margin-top: auto;
    max-height: var(--layout-values-max-h);
    overflow: auto;
  }
  .center {
    background: var(--color-surface);
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  aside {
    border-inline-start: var(--border-hairline) solid var(--color-border);
    overflow: auto;
    width: var(--layout-indicators);
  }
  .tabs {
    background: var(--color-surface-2);
    border-bottom: var(--border-hairline) solid var(--color-border);
    display: flex;
    flex: none;
    min-height: var(--layout-tabbar);
    overflow-x: auto;
  }
</style>
