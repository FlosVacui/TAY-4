<script lang="ts">
  import { tick } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import TabButton from './TabButton.svelte';
  import type { Area, TabId } from '../view';
  import { t, useView } from '../view';
  import './base.css';
  import Dialog from './Dialog.svelte';
  import Comparison from './plot/Comparison.svelte';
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

  // Компактное окно (3.4). Список и схема открываются по очереди над полем.
  const compact = new MediaQuery('(width < 60em), (height < 30.9375em)');
  let panel = $state<'edit' | 'compare'>();
  let origin: HTMLButtonElement | undefined;
  let editor = $state<HTMLDivElement>();
  let comparison = $state<HTMLElement>();
  function closePanel() {
    panel = undefined;
    origin?.focus();
  }
  async function toggle(name: 'edit' | 'compare', button: HTMLButtonElement) {
    if (panel === name) return closePanel();
    origin = button;
    panel = name;
    await tick();
    const target = name === 'edit' ? editor : comparison;
    const first = target?.querySelector<HTMLElement>('[data-series][aria-pressed=true]') ??
      target?.querySelector<HTMLElement>('button:not(:disabled)');
    first?.focus();
  }
  $effect(() => {
    if (!compact.current || $start) panel = undefined;
  });

  async function keydown(event: KeyboardEvent) {
    if (event.key === 'Escape' && panel && !$dialog && !event.defaultPrevented &&
        (event.target as HTMLElement).dataset.draft !== 'true') {
      event.preventDefault();
      closePanel();
      return;
    }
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
    {#if compact.current && menu && !$start}
      <button class="tools" popovertarget="tools">{t('area.toolbar')} ▾</button>
      <div id="tools" popover="auto"><Toolbar /></div>
    {:else}
      <Toolbar />
    {/if}
    <main class={{compact: compact.current && !$start}}>
      <div class="left">
        <div class={['editor', {opened: panel === 'edit'}]} bind:this={editor}>
          <Scheme />
          <Properties />
        </div>
        {#if compact.current && !$start}
          <button aria-expanded={panel === 'edit'} onclick={(e) => toggle('edit', e.currentTarget)}>{t('area.scheme')}</button>
        {/if}
        <Values />
        {#if compact.current && !$start}
          <button aria-expanded={panel === 'compare'} onclick={(e) => toggle('compare', e.currentTarget)}>{t('compare.title')}</button>
        {/if}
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
      <aside class={{opened: panel === 'compare'}} bind:this={comparison}>
        {#if !$start}
          {#key $tabs.active}<Comparison id={$tabs.active} />{/key}
        {/if}
        <div class="details">{#key $tabs.active}<Indicators />{/key}</div>
      </aside>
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
    background: var(--color-surface);
    display: flex;
    flex-direction: column;
    min-height: 0;
    width: clamp(var(--layout-indicators), calc(100% - var(--layout-left) - var(--layout-tabs-min)), var(--layout-compare));
  }
  .details {
    min-height: 0;
    overflow: auto;
  }
  @media (min-width: 100em) {
    aside {
      width: var(--layout-compare-wide);
    }
  }
  .tools {
    position: absolute;
    top: 0;
    right: var(--space-2);
    font: var(--typo-label);
    min-height: var(--size-target-min);
  }
  #tools {
    margin: 0;
    inset: var(--layout-menu) 0 auto;
    border: 0;
    padding: 0;
    width: 100%;
    box-shadow: var(--shadow-popover);
  }
  #tools :global(.toolbar) { height: auto; flex-wrap: wrap; }
  .editor { display: contents; }
  .compact {
    flex-direction: column;
    position: relative;
  }
  .compact .left {
    order: 1;
    flex: none;
    width: 100%;
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: 0 var(--space-3);
    background: var(--color-surface-2);
    border-top: var(--border-hairline) solid var(--color-border);
  }
  .compact .left :global([data-area='values']) {
    flex: 1;
    max-height: var(--layout-setbar);
    display: flex;
    gap: var(--space-4);
    margin: 0;
    padding-block: var(--space-1);
    white-space: nowrap;
    align-items: center;
    border: 0;
    background: transparent;
  }
  .compact .left :global([data-area='values'] .slider) {
    align-self: flex-start;
  }
  .compact .left :global([data-area='values']:focus-within) {
    max-height: var(--layout-values-max-h);
    flex-wrap: wrap;
  }
  .compact .left :global([data-area='values'] h2) { display: none; }
  .compact .center { min-height: 0; }
  /* Оставляем видимым элемент, к которому перешли с клавиатуры. */
  .window:has(aside:focus-within) + :global([data-part='notices']) {
    inset-inline: 0 auto;
  }
  .window:has(:global([data-area='settings']:focus-within)) + :global([data-part='notices']) {
    max-height: 50%;
  }
  .window:has(.compact .left:focus-within) + :global([data-part='notices']) {
    bottom: calc(var(--layout-status) + var(--layout-setbar));
  }
  .window:has(.compact :global([data-area='plot']:focus-visible)) + :global([data-part='notices']) {
    top: 0;
    bottom: auto;
    max-height: calc(var(--layout-toolbar) + var(--layout-menu) + var(--layout-tabbar));
  }
  .window:has(.compact) :global([data-part='status']) {
    gap: var(--space-4);
    overflow-x: auto;
    scrollbar-width: thin;
  }
  .window:has(.compact) :global([data-area='menu'] button[role='menuitem']) {
    padding-inline: var(--space-3);
  }
  .compact .tabs { min-height: var(--size-control); scrollbar-width: thin; }
  .compact .editor, .compact aside {
    display: none;
    position: absolute;
    top: 0;
    bottom: var(--layout-setbar);
    z-index: var(--layer-column);
    overflow: auto;
    max-width: 100%;
    background: var(--color-surface);
    box-shadow: var(--shadow-popover);
  }
  .compact .opened { display: flex; flex-direction: column; }
  .compact .editor { left: 0; width: var(--layout-left); }
  .compact .editor :global([data-area='properties']) { flex: none; }
  .compact aside { right: 0; width: var(--layout-compare); }
  .compact .details { min-height: var(--layout-setbar); }
  .tabs {
    background: var(--color-surface-2);
    border-bottom: var(--border-hairline) solid var(--color-border);
    display: flex;
    flex: none;
    min-height: var(--layout-tabbar);
    overflow-x: auto;
  }
</style>
