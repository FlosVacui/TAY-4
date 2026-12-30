// Примеры моделей (FR-HLP-006): список и файлы, все исследования на настоящем ядре, числа —
// против `fixtures/examples.json`. Их даёт tools/examples_oracle.py, ядра он не видит.
import { readFileSync, readdirSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import type { IndicatorGroup } from '../../contract';
import { Dictionary } from '../../i18n';
import type { Content, ExampleId, Pin } from '../../session';
import { EXAMPLE_IDS, contentOf } from '../../session';
import { EXAMPLE_FILES } from '../../shell/examples';
import type { TabId } from '../../view';
import { TABS } from '../../view/studies';
import { core, open } from './real';

interface Reference {
  /** Буквы вместо букв файла. */
  A?: string;
  /** Первый снимок файла вместо варианта. */
  pin?: boolean;
  view: string;
  id: string;
  value: string;
  tol: number;
  /** Поиск минимума: диапазон B и какая пара лучшая по I₁. */
  minimumB?: [string, string, string];
  best?: Record<string, string>;
}
const NUMBERS = JSON.parse(readFileSync(new URL('../../../fixtures/examples.json', import.meta.url), 'utf8')) as Record<ExampleId, Reference[]>;

function contents(id: ExampleId): Content {
  const answer = core.ask({ kind: 'parseVariant', name: `${id}.json` }, [], [new TextEncoder().encode(EXAMPLE_FILES[id])]);
  if (!answer.ok || answer.reply.kind !== 'parseVariant') throw new Error(`пример ${id} не прочитан`);
  expect(answer.reply.warnings).toEqual([]);
  return contentOf(answer.reply.variant);
}

/** Окно с примером и снимками, как после открытия. */
function windowOf(id: ExampleId) {
  const content = contents(id);
  const p = open(content.variant, 'system');
  p.session.load({ ...content, file: { name: null } });
  const show = async (tab: TabId, view: string) => {
    p.view.selectTab(tab);
    p.view.selectView(tab, view);
    p.model(tab).input.resize(640, 480);
    await p.live(300);
    if (p.model(tab).onDemand) p.view.recalc();
    await p.live(300);
    return p.model(tab);
  };
  return { ...p, content, show };
}

/** Где пример смотреть нельзя и почему: запаздывание, N, одна буква вместо двух, нет t_рег. */
const REFUSED: Record<ExampleId, Record<string, string>> = {
  'pi-oscillatory': { dPartition2: 'MSG-036' },
  'pid-delay': { dPartition2: 'MSG-036', stepByRoots: 'stepDelay', stepFormula: 'stepDelay' },
  'pid-two-parameters': {},
  'pi-saturation': {
    dPartition2: 'MSG-036', stepByRoots: 'stepNonlinear', stepFormula: 'stepNonlinear', minimum: 'settlingRequired', minimumTable: 'settlingRequired',
  },
  'relay-delay': {
    dPartition1: 'MSG-036', dPartition2: 'MSG-036', stepByRoots: 'stepNonlinear', stepFormula: 'stepNonlinear', minimum: 'settlingRequired',
    minimumTable: 'settlingRequired',
  },
  'servo-load': { dPartition2: 'MSG-036' },
};
const LINEAR = { describingFunction: 'harmonicNotIncluded', harmonic: 'harmonicNotIncluded', cycleRegion: 'harmonicNotIncluded' };

it('список, файлы и словари — об одном и том же', () => {
  const names = readdirSync(new URL('../../examples/', import.meta.url)).map((name) => name.replace(/\.json$/, ''));
  expect(names.sort()).toEqual([...EXAMPLE_IDS].sort());
  expect(Object.keys(NUMBERS).sort()).toEqual([...EXAMPLE_IDS].sort());
  const { t } = new Dictionary('ru');
  for (const id of EXAMPLE_IDS) expect(contents(id).variant.title).toBe(t(`example.${id}`));
  // Снимки видны сразу — у двух примеров
  expect(EXAMPLE_IDS.filter((id) => contents(id).pins.length > 0)).toEqual(['pi-oscillatory', 'pi-saturation']);
});

describe.each(EXAMPLE_IDS)('%s', (id) => {
  it('считается во всех исследованиях, где применим; снимки — тоже', async () => {
    const p = windowOf(id);
    const nonlinear = p.content.variant.elements.some((e) => e.position === 'N' && e.type !== 1);
    const refused: Record<string, string> = {};
    for (const { id: tab, views } of TABS) {
      for (const { id: view } of views) {
        const model = await p.show(tab, view);
        const reason = model.problem?.problem;
        if (reason) refused[view] = reason.reason ?? reason.msg ?? '';
        else expect([view, model.status]).toEqual([view, 'ready']);
        // Снимки линейны: гармонической линеаризации у них нет, как и у линейного примера
        if (!Object.hasOwn(LINEAR, view)) expect([view, model.series.filter((s) => s.problem).map((s) => s.id)]).toEqual([view, refused[view] ? ['current'] : []]);
      }
    }
    expect(refused).toEqual({ ...(nonlinear ? {} : LINEAR), ...REFUSED[id] });
  });

  it('числа сошлись с независимым счётом', async () => {
    const wrong: string[] = [];
    for (const { A, pin, view, id: name, value, tol, minimumB, best } of NUMBERS[id]) {
      const p = windowOf(id);
      if (A !== undefined) p.session.run({ t: 'letters.set', letter: 'A', text: A });
      if (pin) {
        const [held] = p.content.pins as [Pin];
        p.session.load({ variant: held.variant, file: { name: null } });
        p.session.run({ t: 'params.set', patch: held.params });
      }
      if (minimumB) p.session.run({ t: 'params.set', patch: { minimumB: { from: minimumB[0], to: minimumB[1], step: minimumB[2] } } });
      const [tab, study = tab] = view.split('.') as [TabId, string?];
      await p.show(tab, study);
      const meta = p.view.tab.runner.answer?.data.meta as { indicators?: IndicatorGroup[] } | undefined;
      const got = meta?.indicators?.[0]?.items.find((item) => item.id === name)?.value?.n ?? NaN;
      const off = Math.abs(got - Number(value));
      if (!(off <= tol)) wrong.push(`${view}, ${name}${A ? `, A = ${A}` : ''}: ${got}, а надо ${value} ± ${tol}`);
      if (best) expect(Object.fromEntries((p.view.tab.best ?? []).map((b) => [b.letter, b.text]))).toEqual(best);
    }
    expect(wrong).toEqual([]);
  });
});
