"""Примеры файлов v3 в schemas/examples: UC-01…UC-09, вариант по умолчанию по одному на каждый тип звена и вариант со снимками.

  python tools/tests/gen_variant_examples.py          записать файлы заново

Тест test_examples_are_up_to_date сверяет файлы с этим описанием. Числа UC — docs/requirements/use-cases.md.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools'))
import variant_v3 as v3                                                                     # noqa: E402

OUT = ROOT / 'schemas/examples'
FIRST_ORDER = (3, '2', '1.5')                                       # W строго правильное: 2/(1.5p + 1)


def variant(title, order='R', letters=None, seed=None, extra=(), **chosen):
    """chosen — позиция=(тип, параметры…); у типа 21 вместо параметров формула. extra — невыбранные записи."""
    doc = v3.default_variant()
    doc.update({'title': title, 'order': order, 'letters': letters or {}})
    if seed is not None:
        doc['randomSeed'] = seed

    def fill(e, spec):
        e['type'], params = spec[0], list(spec[1:])
        if e['type'] == v3.FORMULA_TYPE:
            e['formula'], params = params[0], []
        e['params'] = params

    for e in doc['elements']:
        if e['position'] in chosen:
            fill(e, chosen[e['position']])
    for c, *spec in extra:
        e = {'position': c, 'selected': False}
        fill(e, spec)
        doc['elements'].append(e)
    return doc


def zeros(**known):
    """Параметры типа 12 по именам: K, b0…b8, a0…a9."""
    names = ['K'] + [f'b{i}' for i in range(9)] + [f'a{i}' for i in range(10)]
    return [known.get(n, '') for n in names]


def examples():
    schema_a = {'R': (10, '1.17'), 'W': (5, 'A', '0', '0.73', '0.37')}
    relay = {'N': (2, '2.1', '1.8', '1.8', '0'), 'R': (3, '1', 'A'), 'W': (5, '15', '0', '2.2', '1.5'),
             'f': (4, '10', '9')}
    out = {
        'default': v3.default_variant(),
        'uc-01': variant('UC-01. Частотные характеристики звена второго порядка',
                         W=(12, *zeros(K='2', b8='1', a7='2.9', a8='0.85', a9='1')), R=(1, '1')),
        'uc-02': variant('UC-02. Колебательное звено: семейства по ξ', letters={'A': '0.2'},
                         W=(9, '4.2', '0', '0', '0', '0', '1.2', 'A'), R=(1, '1'), H=(1, '0')),
        'uc-03a': variant('UC-03. Критический коэффициент: статическая система', letters={'A': '1'}, **schema_a),
        'uc-03b': variant('UC-03. Критический коэффициент: астатическая система', letters={'A': '1'},
                          R=(1, '1'), W=(4, 'A', '0', '0.73', '0.37', '0')),
        'uc-04': variant('UC-04. Запаздывание: запасы устойчивости', letters={'A': '0.1755'},
                         R=(3, '4.07396', '1.17'), W=(5, '1', 'A', '0.73', '0.37')),
        'uc-05': variant('UC-05. Показатели качества статической САР', letters={'A': '2.037'}, **schema_a),
        'uc-06': variant('UC-06. Астатическая САР при том же M', letters={'A': '0.92058'},
                         R=(6, '1', '0'), W=schema_a['W'], extra=[('R', 10, '1.17')]),
        'uc-07': variant('UC-07. Реле: автоколебания в процессе', order='N', letters={'A': '2.15'}, **relay),
        'uc-08': variant('UC-08. Гармоническая линеаризация', order='N', **{**relay, 'R': (3, '1', '2.15')}),
        'uc-09': variant('UC-09. Непрерывный аналог дискретного ПИ-регулятора',
                         W=(12, *zeros(K='1', b8='1', a6='0.316404', a7='1.6485', a8='2.42', a9='1')),
                         R=(2, '0.762', '0.56485', '0', '0'),
                         extra=[('W', 21, '1/((0.33p+1)(0.68p+1)(1.41p+1))')]),
    }
    links = {                                                       # тип: (позиция, параметры…)
        1: ('R', '1.5'), 2: ('R', '1.2', '0.4', '0.3', '0.05'), 3: ('W', '2', '1.5'),
        4: ('W', '0.5', '0.3', '1.1', '0.7', '0.2'), 5: ('W', '1.5', '0.2', '1.1', '0.7'), 6: ('R', '0.5', '0.8'),
        7: ('R', '0.4', '0.1', '1.1', '0.7'), 8: ('W', '0.3', '1', '0.7', '0.4', '0.15'),
        9: ('W', '1.5', '0.1', '0.4', '0.2', '1', '0.8', '0.5'), 10: ('R', '0.6'), 11: ('G', '0.6'),
        12: ('W', *zeros(K='1.5', b7='0.4', b8='1', a6='0.2', a7='1.3', a8='2.1', a9='1')), 13: ('W', '0.25'),
        14: ('G', '0.5', '0.2'), 15: ('W', '1.2', '0.9', '0.35'), 16: ('W', '0.5', '0.9'), 17: ('R', '0.4', '0.3'),
        18: ('R', '1.4', '0.8', '0.2'), 19: ('R', '1.1', '2.5', '0.4', '10'), 20: ('H', '1', '0.25'),
        21: ('W', '2*(p+1)/(p^2+3*p+2)*exp(-0.5*p)'),
    }
    for t, (c, *params) in links.items():
        out[f'link-{t:02d}'] = variant(f'Звено типа {t} в позиции {c}',
                                       **{'W': FIRST_ORDER, 'R': (1, '1.1'), c: (t, *params)})
    nonlinear = {
        1: (), 2: ('1.5', '0.2', '0.8', '10'), 3: ('1', '0.1'), 4: ('1', '0.2'), 5: ('1', '0.1', '0.3'),
        6: ('1', '0.1', '0.3'), 7: ('1', '0.2', '-0.1', '0.05', '-0.01'), 8: ('1.2', '0.8'), 9: ('1.2', '0.1'),
        10: ('0.05',), 11: ('1', '0.1', '-0.05'), 12: ('-2', '-1.5', '-1', '-1', '1', '1', '2', '1.5'),
    }
    for t, params in nonlinear.items():
        out[f'nonlinear-{t:02d}'] = variant(f'Нелинейность типа {t}', W=(5, '3', '0', '1.1', '0.7'), R=(1, '1.1'),
                                            N=(t, *params))
    signals = {
        1: ('f', '0.5', '0.1', '-0.01', '2'), 2: ('f', '1', '0.8'),
        3: ('f', '1', '0.5', '0', '0.3', '2', '1.57', '0.1', '5', '-0.5'), 4: ('g', '2', '0.5'),
        5: ('z', '0.5', '0.2'), 6: ('g', '0.5', '3'), 7: ('f', '0.2', '1'), 8: ('v', 'C', '4'),
        9: ('g', '1', '0.02', '2'), 10: ('z', '0.1', '0.05', '17'),
    }
    for t, (c, *params) in signals.items():
        out[f'signal-{t:02d}'] = variant(f'Воздействие типа {t} на входе {c}', letters={'C': '0.3'} if t == 8 else None,
                                         seed=20261 if t == 5 else None, W=(5, '3', '0', '1.1', '0.7'), R=(1, '1.1'),
                                         **{c: (t, *params)})
    out['snapshots'] = {**variant('Снимки: ручной и семейство по A', letters={'A': '3'}, **schema_a),
                        'snapshots': snapshots(schema_a)}
    return {name: v3.dumps_v3(doc) for name, doc in out.items()}


def snapshots(chosen):
    """Снимки раздела 3.1: закреплённый вручную после «Продолжить» и две кривые семейства A = 1, 2, 3."""
    def own(slot, a, pade=4, mode='main', **more):
        doc = variant('', letters={'A': a}, **chosen)
        system = {k: doc[k] for k in ('order', 'letters', 'elements')}
        params = {'mode': mode, 'pade': pade, 'step': '0.01', 'openNyquist': 'h', 'openBode': 'x', 'openSystem': 'h',
                  'timeTo': '', 'locusA': {'from': '0', 'to': '10', 'step': '1'}}
        return {'slot': slot, **system, 'params': params, **more}

    family = {'from': '1', 'to': '3', 'step': '1', 'last': '3'}
    return [own(1, '2.037', 2, 'compat11', resume={'from': '0', 'to': '10', 'shifts': 1, 'nodes': 1001}),
            own(1, '1', family=family), own(2, '2', family=family)]


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    wanted = examples()
    for old in OUT.glob('*.json'):
        if old.stem not in wanted:
            old.unlink()
    for name, data in wanted.items():
        (OUT / f'{name}.json').write_bytes(data)
    print('записано примеров:', len(wanted))


if __name__ == '__main__':
    sys.stdout.reconfigure(encoding='utf-8')
    main()
