<script lang="ts">
  import { t, useView } from '../view';
  import Field from './Field.svelte';
  import Formula from './Formula.svelte';
  import ProblemBox from './ProblemBox.svelte';
  import Slider from './Slider.svelte';

  const view = useView();
  const { properties } = view;
  const choose = (index: number) => {
    const next = $properties?.types[index];
    if (next) $properties?.chooseType(next.type);
  };
  const groups = { num: 'prop.numerator', den: 'prop.denominator' } as const;
</script>

{#each $properties ? [$properties] : [] as p (p.position)}
  <section class="area" data-area="properties" aria-label={t('area.properties')}>
    <h2>{t('area.properties')}: {p.role}</h2>
    <label class="type">
      {t('prop.type')}
      <select value={p.type} disabled={p.locked} onchange={(e) => choose(e.currentTarget.selectedIndex)}>
        {#each p.types as type (type.type)}
          <option value={type.type}>{type.type} · {type.name}</option>
        {/each}
      </select>
    </label>
    <div class="formula"><Formula latex={p.latex} block /></div>
    {#if p.params.length === 0}<p class="muted">{t('prop.noParams')}</p>{/if}
    <div class="params">
      {#each p.params as param, i (param.id)}
        {#if param.group && param.group !== p.params[i - 1]?.group}
          <h3>{t(groups[param.group])}</h3>
        {/if}
        <div class="param">
          <Field field={param} />
          <span class="muted hint">{param.hint}</span>
          {#if param.slider}
            <button
              class="plain"
              aria-expanded={param.slider.open}
              title={t('slider.open')}
              onclick={param.slider.toggle}>⇔</button
            >
          {/if}
        </div>
        {#if param.slider?.open}<Slider slider={param.slider} />{/if}
      {/each}
    </div>
    {#if p.reduced}
      <h3>{t('prop.reduced')}</h3>
      {#if 'problem' in p.reduced}
        <p class="muted">{view.message(p.reduced.problem).text || view.message(p.reduced.problem).title}</p>
      {:else}
        <Formula latex={p.reduced.latex} block />
        <p>{t('prop.degrees', { num: p.reduced.num, den: p.reduced.den })}</p>
      {/if}
    {/if}
    {#each view.tab.model.value.problem ? [view.tab.model.value.problem] : [] as problem (problem)}
      {#if problem.problem.at?.position === p.position}<ProblemBox {problem} />{/if}
    {/each}
  </section>
{/each}

<style>
  .type {
    align-items: center;
    display: flex;
    gap: var(--space-3);
  }
  select {
    flex: 1;
    min-width: 0;
  }
  .formula {
    padding: var(--space-2) 0;
  }
  .param {
    align-items: center;
    display: flex;
    gap: var(--space-3);
    margin-bottom: var(--space-2);
  }
  .param:last-child {
    margin-bottom: 0;
  }
  .param :global(label) {
    min-width: var(--size-type-icon-w);
  }
  .hint {
    flex: 1;
    font: var(--typo-label);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  h3 {
    font: var(--typo-heading);
    margin: var(--space-4) 0 var(--space-2);
  }
</style>
