"""Сами сверки ядра с эталоном: случаи, где ошибалась сверка, а не ядро.

  python -m pytest tools/tests/test_oracle_checks.py -q

Разбор — docs/reports/night-2026-12-30.md. Ядро здесь не запускается.
"""
import sys
from fractions import Fraction as F
from pathlib import Path

import pytest

mp = pytest.importorskip('mpmath')
ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / 'crates/control/scripts'), str(ROOT / 'crates/core/scripts')]
import files_check as files                                                                 # noqa: E402
import response_check as response                                                           # noqa: E402
import scheme_check as scheme                                                               # noqa: E402


def test_majorant_survives_cancellation_in_pade():
    """0,24836·τ⁴ = 20·τ³·0,0086926: мажоранта — сумма модулей слагаемых, а не модуль суммы."""
    v = scheme.FOUND[0]
    decimal, rounded = scheme.fc.build_model(v), scheme.fc.build_model(scheme.on_f64(v))
    h = decimal['links']['H']
    k = len(decimal['padded']['H'][0]) - 6                                                  # коэффициент при p⁵
    assert decimal['padded']['H'][0][k] == 0 and 0 < abs(rounded['padded']['H'][0][k]) < 1e-16
    n, d = scheme.link_majorant(h, v['pade'])
    assert n[k] == 2 * F('0.24836') * F('0.7') ** 4
    # где сокращения нет, мажоранта — модуль коэффициента
    assert d == [abs(x) for x in decimal['padded']['H'][1]]
    assert len(n) == len(d) == len(decimal['padded']['H'][0])
    # допуск P13DC[7] — доля слагаемых порядка 0,1, а не самого коэффициента 5·10⁻¹⁷
    m = scheme.poly_tolerance(rounded, v['openpt'], v['pade'])['P13DC']
    assert abs(rounded['P13DC'][7]) < 1e-15 * m[7]


def test_vrt_place_is_counted_in_bytes():
    """Байты метки UTF-8 посреди `.vrt` — три знака cp1251, как их видят программа и Delphi."""
    data = b'\r\xef\xbb\xbf\n'
    got = {'code': 'record_short', 'place': [2, 4, '']}
    assert files.place_error('x', data, got) is None
    assert files.place_error('x.vrt', data + b'\x98', got) is None                          # и когда это не UTF-8
    for name in ('x', 'x.vrt'):
        assert files.place_error(name, data, {**got, 'place': [2, 5, '']}) == 'места нет в файле'
        assert files.place_error(name, data, {**got, 'place': [4, 1, '']}) == 'места нет в файле'


def test_json_place_is_counted_in_characters():
    data = '{"я": яя}'.encode()
    got = {'code': 'not_json', 'place': [1, 10, '']}
    assert files.place_error('x.json', data, got) is None
    assert files.place_error('x.vrt', data, got) is None                                    # первый знак — «{»
    assert files.place_error('x.json', data, {**got, 'place': [1, 11, '']}) == 'места нет в файле'


def test_reference_by_roots_measures_its_own_error():
    """У сближенных полюсов 80 знаков теряют больше десяти: эталон обязан это заметить."""
    for num, den in response.FOUND:
        with mp.workdps(80):
            near, dc, terms = response.by_definition(num, den)
            assert near > response.NEAR and response.own_error(num, den, dc, terms) > response.OWN
            near, dc, terms = response.reference(num, den)
        with mp.workdps(160):
            assert response.own_error(num, den, dc, terms) <= response.OWN
