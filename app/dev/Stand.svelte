<script lang="ts">
  import type { WasmCore } from '../contract';
  import type { Lang } from '../contract';
  import App from '../ui/App.svelte';
  import type { Theme } from '../view';
  import { provideView } from '../view';
  import { browserClock } from './browser';
  import type { SampleSource } from './samples';
  import { createStand, latencyOf } from './stand';
  import type { StateSpec } from './states';

  let { core, spec, lang, theme }: { core: WasmCore; spec: StateSpec; lang: Lang; theme: Theme } = $props();

  /** Откуда последний ответ: на стенде нет расчёта, и это видно. */
  let source = $state<SampleSource | null>(null);
  let ready = $state(false);

  // Компонент живёт под {#key}: параметры за его жизнь не меняются
  // svelte-ignore state_referenced_locally
  const stand = createStand(core, browserClock, {
    ...spec.options,
    settings: { lang, theme, ...spec.options.settings },
  });
  stand.engine.onAnswer = (study, answer) => {
    if (study.kind !== 'summary') source = answer?.source ?? null;
  };
  provideView(stand.view);
  Object.assign(window, { stand });

  const pause = (ms: number) => new Promise<void>((done) => window.setTimeout(done, ms));
  $effect(() => {
    void Promise.resolve(spec.prepare?.(stand, pause))
      .then(() => {
        // Состояние собирается без задержки: дальше окно работает, как в программе
        stand.latency = latencyOf(new URLSearchParams(location.search));
        return pause(50);
      })
      .then(() => (ready = true));
    return () => stand.dispose();
  });
</script>

<div class="stand" data-ready={ready} data-state={spec.id}>
  <p class="source">
    Стенд, расчёта нет. Ответ: {source ? `${source.kind} — ${source.from}` : 'образца нет'}
  </p>
  <div class="app"><App /></div>
</div>

<style>
  .stand {
    display: flex;
    flex: 1;
    flex-direction: column;
    height: 100%;
    min-width: 0;
  }
  .app {
    flex: 1;
    min-height: 0;
  }
  .source {
    background: var(--color-warning-subtle);
    font: var(--typo-label);
    margin: 0;
    overflow: hidden;
    padding: 0 var(--space-4);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
