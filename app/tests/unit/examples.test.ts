// Примеры моделей (FR-HLP-006): список и файлы, все исследования на настоящем ядре, числа —
// против `fixtures/examples.json`. Их даёт tools/examples_oracle.py, ядра он не видит.
import { readFileSync, readdirSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import type { IndicatorGroup } from '../../contract';
import { Dictionary } from '../../i18n';
import type { Content, ExampleId } from '../../session';
import { EXAMPLE_IDS, contentOf } from '../../session';
import { EXAMPLE_FILES } from '../../shell/examples';
import type { TabId, TabModel } from '../../view';
import { TABS } from '../../view/studies';
import { cells, core, open } from './real';

interface Reference {
  /** Буквы вместо букв файла. */
  A?: string;
  B?: string;
  /** Снимок файла по счёту вместо варианта. */
  pin?: number;
  view: string;
  id: string;
  value: string;
  tol: number;
  /** Раус: какие A от 0 до 10 устойчивы при этом B. */
  values?: string[];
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

it('числа в пояснениях — из файла и эталона, на обоих языках', () => {
  const letters = (id: ExampleId) => [contents(id).variant, ...contents(id).pins.map((pin) => pin.variant)].map((v) => v.letters.A);
  const param = (id: ExampleId, position: string, at: number) => contents(id).variant.elements.find((e) => e.position === position)?.params[at];
  const row = (id: ExampleId, test: (r: Reference) => unknown) => NUMBERS[id].find(test);
  const two = 'pid-two-parameters';
  const range = NUMBERS[two].findLast((r) => r.minimumB)?.minimumB;
  const stable = row(two, (r) => r.values && r.B === '0');
  const wanted: Record<ExampleId, (string | undefined)[]> = {
    'pi-oscillatory': [...letters('pi-oscillatory'), row('pi-oscillatory', (r) => r.id === 'criticalA')?.value],
    'pid-delay': [],
    'pid-two-parameters': [range?.[0], range?.[1], stable?.B, stable?.values?.[0], stable?.values?.at(-1)],
    'pi-saturation': [],
    'relay-delay': [param('relay-delay', 'f', 0)],
    // При A = 0 эталон держит ошибку: y∞ = 0,75
    'servo-load': [param('servo-load', 'v', 1), row('servo-load', (r) => r.A !== undefined && Number(r.value) < 1)?.A],
  };
  for (const lang of ['ru', 'en'] as const) {
    const { t } = new Dictionary(lang);
    for (const id of EXAMPLE_IDS) {
      const found = t(`exampleNote.${id}`).replace('F9', '').match(/\d+(?:[.,]\d+)?/g) ?? [];
      expect([lang, id, found.map((n) => Number(n.replace(',', '.')))]).toEqual([lang, id, wanted[id].map(Number)]);
    }
  }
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
    for (const { A, B, pin, view, id: name, value, tol, values, minimumB, best } of NUMBERS[id]) {
      const p = windowOf(id);
      if (values && B !== undefined) {
        p.session.run({ t: 'params.set', patch: { routhB: { from: B, to: B, step: '1' } } });
        const { table } = await p.show('routh', 'routhGrid');
        const count = (at: number) => cells({ table } as TabModel).flat().slice(1)[at];
        const got = Array.from({ length: 11 }, (_, at) => String(at)).filter((_, at) => count(at)?.startsWith('0') && !count(at)?.includes('*'));
        expect([B, got]).toEqual([B, values]);
        continue;
      }
      if (A !== undefined) p.session.run({ t: 'letters.set', letter: 'A', text: A });
      if (pin) {
        const held = p.content.pins[pin - 1];
        if (!held) throw new Error(`снимка ${pin} нет`);
        p.session.load({ variant: held.variant, file: { name: null } });
        p.session.run({ t: 'params.set', patch: held.params });
      }
      if (minimumB) p.session.run({ t: 'params.set', patch: { minimumB: { from: minimumB[0], to: minimumB[1], step: minimumB[2] } } });
      const [tab, study = tab] = view.split('.') as [TabId, string?];
      await p.show(tab, study);
      const meta = p.view.tab.runner.answer?.data.meta as { indicators?: IndicatorGroup[] } | undefined;
      const got = meta?.indicators?.[0]?.items.find((item) => item.id === name)?.value?.n ?? NaN;
      const off = Math.abs(got - Number(value));
      if (!(off <= tol)) wrong.push(`${view}, ${name}${A ? `, A = ${A}` : ''}${pin ? `, снимок ${pin}` : ''}: ${got}, а надо ${value} ± ${tol}`);
      if (best) expect(Object.fromEntries((p.view.tab.best ?? []).map((b) => [b.letter, b.text]))).toEqual(best);
    }
    expect(wrong).toEqual([]);
  });
});
