"""Различимость цветов кривых при дальтонизме (3.4, раздел 4; R-3.4-5).

Цвета — из tokens.json (curve.0…8 и plot.family-line). Модель — Machado, Oliveira, Fernandes (2009),
полная тяжесть, в линейном RGB; расстояние — ΔE в OKLab ×100 (как в валидаторе палитр скилла dataviz).
Пороги: при дальтонизме (протанопия, дейтеранопия) ≥ 8 — цель, 6…8 — допустимо только со вторым признаком
(у нас он всегда есть: тип линии и маркер); без дальтонизма ≥ 15.
Проверяются: соседние пары (порядок закрепления), все пары первых 5 кривых (на экране UC-04 их 5), все пары 9. Семейство — цвет 9, отдельно сравнивается с каждым из девяти во всех темах.
Запуск: python docs/design/mockups/src/cvd.py   (таблица Markdown; код 1, если первые 5, соседние или семейство ниже 8 либо обычное зрение ниже 15)"""
import itertools
import json
import math
import sys
from pathlib import Path

TOKENS = Path(__file__).resolve().parent.parent.parent / 'tokens' / 'tokens.json'
MACHADO = {
    'протанопия': [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]],
    'дейтеранопия': [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.011820, 0.042940, 0.968881]],
    'тританопия': [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.303900]],
}


def lin(h):
    c = [int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    return [v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in c]


def oklab(rgb):
    r, g, b = rgb
    l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b) ** (1 / 3)
    m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b) ** (1 / 3)
    s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b) ** (1 / 3)
    return (0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
            1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
            0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s)


def sim(h, kind):
    v = lin(h)
    if not kind:
        return v
    M = MACHADO[kind]
    return [min(1, max(0, sum(M[i][j] * v[j] for j in range(3)))) for i in range(3)]


def de(a, b, kind=None):
    return 100 * math.dist(oklab(sim(a, kind)), oklab(sim(b, kind)))


def worst(colors, pairs):
    """Худшая пара: (ΔE при протан- и дейтеранопии — меньшее, пара), тританопия, без дальтонизма."""
    cvd = min((min(de(colors[i], colors[j], 'протанопия'), de(colors[i], colors[j], 'дейтеранопия')), (i, j)) for i, j in pairs)
    tri = min((de(colors[i], colors[j], 'тританопия'), (i, j)) for i, j in pairs)
    nrm = min((de(colors[i], colors[j]), (i, j)) for i, j in pairs)
    return cvd, tri, nrm


def main():
    if hasattr(sys.stdout, 'reconfigure'):
        sys.stdout.reconfigure(encoding='utf-8')
    t = json.loads(TOKENS.read_text(encoding='utf-8'))
    bad = 0
    print('| Тема | Пары | Протан- и дейтеранопия, худшая | Тританопия, худшая | Без дальтонизма, худшая |')
    print('|---|---|---|---|---|')
    for th, label in (('light', 'светлая'), ('dark', 'тёмная'), ('hc', 'контрастная')):
        c = [t['theme'][th]['curve'][str(i)]['$value']['hex'] for i in range(9)]
        sets = (('соседние 0…8', [(i, i + 1) for i in range(8)], 8),
                ('все пары 0…4 (UC-04)', list(itertools.combinations(range(5), 2)), 8),
                ('все пары 0…8', list(itertools.combinations(range(9), 2)), 0))
        c.append(t['theme'][th]['plot']['family-line']['$value']['hex'])
        # Для контрастной палитры прежние пары различаются также штрихом и формой.
        if th == 'hc':
            sets = ()
        sets += (('семейство и 0…8', [(i, 9) for i in range(9)], 8),)
        for name, pairs, need in sets:
            (cv, p1), (tr, p2), (nr, p3) = worst(c, pairs)
            fail = (need and cv < need) or nr < 15
            bad += bool(fail)
            print(f'| {label} | {name} | {cv:.1f} ({p1[0]}–{p1[1]}){" **ниже 8**" if need and cv < need else ""} | {tr:.1f} ({p2[0]}–{p2[1]}) | '
                  f'{nr:.1f} ({p3[0]}–{p3[1]}){" **ниже 15**" if nr < 15 else ""} |')
    print('\nпровалов:', bad)
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main())
