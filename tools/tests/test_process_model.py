"""Тесты модели процесса РК4 1.1 tools/process_model.py (условие У-6).

  python -m pytest tools/tests/test_process_model.py -q

Контрольные числа — из docs/math/f_process.md (М-F-003, 006…009, 011, 012, 018) и h_graph.md (М-H-001), аналитика —
из формул в тестах, побитная сверка — с fixtures (golden.txt и выгрузка Delphi).
"""
import json
import sys
from fractions import Fraction as F
from pathlib import Path

import pytest

mp = pytest.importorskip('mpmath')
ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / 'tools')]
import fixtures_check as fc                                                                 # noqa: E402
import process_model as pm                                                                  # noqa: E402

EXT = pm.Arith(ext=True)
MPA = pm.Arith()
VARIANTS = {v['id']: v for v in pm.load_variants()}


def variant(order='R', letters=None, **el):
    return {'elements': {k: {'type': t, 'params': list(p)} for k, (t, p) in el.items()}, 'order': order,
            'letters': letters or {}}


def go(v, h, n, stages='delphi', ar=MPA, **kw):
    h = F(h) if stages == 'spec' else ar.num(F(h))
    return pm.run(pm.System(v, ar, stages=stages), h, n, **kw)


def near(a, b, tol):
    if isinstance(b, F):
        b = MPA.num(b)
    assert abs(mp.mpf(a) - mp.mpf(b)) <= tol, (mp.nstr(a, 20), mp.nstr(b, 20))


# --- арифметика, оси, генератор

def test_ext_arithmetic_rounds_every_operation():
    with EXT.ctx():
        x = EXT.num('0.1')
        assert fc.to_hex80(pm.to_fraction(x)) == '3FFBCCCCCCCCCCCCCCCD'
        assert (mp.mpf(1) + mp.mpf(2) ** -64) == 1                    # половина — к чётному
        assert pm.to_double(x) == mp.mpf(0.1)


def test_nice_axis_control_numbers():
    core = json.loads((ROOT / 'fixtures/core/niceaxis.json').read_text(encoding='utf-8'))
    assert core['count'] == 18
    for mn, mx, want in ((0, 7, (0, 1.4)), (0, 10, (0, 2)), (0, 50, (0, 10)), (-3, 2, (-3, 1)), (-2, 4, (-2.68, 1.34)),
                         (0, 0.04, (0, 0.01)), (1, 1.04, (1, 0.01)), (-4.37, -0.2, (-4.4, 0.84))):
        _, _, org, step = pm.nice_axis(mp.mpf(mn), mp.mpf(mx))
        near(org, want[0], 1e-14)
        near(step, want[1], 1e-14)


def test_random_control_numbers():
    r = pm.DelphiRandom(0)
    assert [r(100), r(100)] == [0, 3]                                 # М-F-007
    v = variant(W=(3, '11'), H=(1, '0'), f=(5, '12'))
    for st in ('delphi', 'spec'):
        f = go(v, '0.005', 60, st).col('f')
        assert f[0] == 2 and f[5] == 2                                # ступень 2 длится 0,03 с
        near(f[7], '-1.44', 1e-30)                                    # ОМ-F-2: −1,44 на [0,03; 0,23)
        near(f[45], '-1.44', 1e-30)
        assert f[47] > 0


def test_random_zero_seed_repeats():
    v = variant(W=(3, '11'), H=(1, '0'), f=(5, '12'), v=(5, ('0.4', '1')))
    a, b, c = go(v, '0.01', 80, seed=7), go(v, '0.01', 80, seed=7), go(v, '0.01', 80, seed=8)
    assert a.col('u') == b.col('u') and a.col('u') != c.col('u')


# --- нелинейности: контрольные последовательности М-F-008, 009

@pytest.mark.parametrize('typ, params, xs, want', [
    (3, ('-2', '1'), (0, '1.5', 0), (-2, 2, 2)),
    (5, ('2', '1', '2'), (0, '1.5', 3, '1.5', 0), (0, 0, 2, 2, 0)),
    (6, ('2', '1', '2'), (0, '1.5', 3, '1.5', 0), (0, 2, 2, 0, 0)),
    (4, ('1', '1'), ('1.1', '0.8', '0.8', '-1.2', '0.5'), (1, -1, -1, -1, 1)),
    (7, ('1', '2'), (-2,), (6,)),
    (8, ('2', '1'), ('0.3', 5, -5), ('0.6', 1, -1)),
    (9, ('2', '1'), ('0.5', 3, -3), (0, 4, -4)),
    (10, ('2',), (-1, '0.9', 3), (-2, 0, 4)),
    (11, ('-2', '1', '0'), (0, 3, 2, 0), (0, -4, -4, -2)),
    (12, ('-2', '-1', '-0.5', '-0.5', '0', '0', '0.5', '0.5', '2', '1'), (-3, '-0.25', '1.25', 3), (-1, '-0.25', '0.75', 1)),
    (2, ('2', '1', '3', '45'), ('0.5', 2, 4), (0, 1, 3)),
    (2, ('2.1', '1.8', '1.8', '0'), ('1.8',), ('2.1',)),              # вход в полосу от старта: |c|·sign ξ
    (2, ('-2.1', '1.8', '1.8', '0'), ('1.8',), ('2.1',)),
])
def test_nonlinearity_sequences(typ, params, xs, want):
    s = pm.System(variant(W=(3, '11'), N=(typ, params)), MPA)
    with MPA.ctx():
        nl = pm.Nonlin(s, pm.Decisions())
        nl.pout = s.nlpar if s.nlpar is not None else mp.mpf(0)
        if typ in (5, 6):
            nl.pout = mp.mpf(0)                                       # контрольная последовательность — от внутренней области
        for x, w in zip(xs, want):
            x = MPA.num(str(x))
            y = nl(x)
            near(y, str(w), 1e-30)
            nl.pin, nl.pout = x, y


def test_bad_builds():
    for v, text in ((variant(W=(1, '1')), 'W'), (variant(W=(3, '11'), R=(20, ('1', '0.3'))), 'R'),
                    (variant(W=(3, '11'), G=(1, ('-1',))), 'сочетание'), (variant(W=(3, '11'), N=(5, '121')), 'N'),
                    (variant(W=(3, '11'), G=(1, '1'), N=(3, '11')), 'сочетание')):
        with pytest.raises(pm.ModelError, match=text):
            pm.System(v, MPA)


# --- воздействия

def test_impulse_area_and_sides():
    """Тип 9 (3; 0,02; 0,31): высота 150, в 0,33 с ровно 0 (М-F-006)."""
    v = variant(W=(3, '11'), H=(1, '0'), f=(9, ('3', '0.02', '0.31')))
    f = go(v, '0.01', 40, 'spec').col('f')
    near(f[31], 150, 1e-30)
    assert f[30] == 0 and f[33] == 0
    exact = 150 * (mp.exp(-mp.mpf('0.67')) - mp.exp(-mp.mpf('0.69')))
    near(go(v, '0.005', 200, 'spec').sig[-1][0], exact, 1e-11)        # фронты в узлах: полный порядок РК4
    assert abs(go(v, '0.005', 200).sig[-1][0] - exact) > 1e-3         # 1.1: стадия k4 видит следующий участок


@pytest.mark.parametrize('typ, params', [(8, ('1', '0.4')), (10, ('1', '0.05', '7')), (6, ('2', '0.13')), (7, ('2', '0.13'))])
def test_inputs_agree_between_modes_inside_intervals(typ, params):
    v = variant(W=(3, '11'), H=(1, '0'), f=(typ, params))
    a, b = go(v, '0.01', 100).col('f'), go(v, '0.01', 100, 'spec').col('f')
    assert all(abs(x - y) < 1e-30 for x, y in zip(a, b))


# --- процесс

def test_linear_matches_canonical_form():
    """Линейная система по звеньям против канонической формы fixtures_check.rk4_model (другая реализация)."""
    v = variant(W=(5, ('1.3', '0', '0.7', '0.2')), R=(18, ('0.6', '0.4', '0.9')), H=(3, ('0.8', '0.3')), G=(3, ('0.5', '0.1')))
    m = fc.build_model(dict(v, pade=4, openpt=1), pade=False)
    ys = fc.rk4_model(fc.trim(m['P1658']), fc.trim(m['P1584']), F(1, 100), 300, dps=40, deriv=True)
    c = go(v, '0.01', 300, weight=True, unit=True)
    for k in (1, 50, 300):
        near(c.sig[k][0], ys[k][0], 1e-35)
        near(c.w[k], ys[k][1], 1e-35)


def test_history_stages_control_number():
    """М-F-012: U(t) = t, h = 1, n = 3, d = 1: 2; 2,5; 2,5; 3 и старые 1,5; 1,5; 2; 1,5."""
    p = object.__new__(pm.Process)
    p.k = 3
    p.spec = True
    assert [p._hist([(mp.mpf(j), mp.mpf(j)) for j in range(4)], 1, st) for st in (1, 2, 3, 4)] == [2, 2.5, 2.5, 3]
    p.spec = False
    assert [p._hist([mp.mpf(j) for j in range(4)], 1, st) for st in (1, 2, 3, 4)] == [1.5, 1.5, 2, 1.5]


def test_golden_section_2_errors():
    """М-F-012: ошибки при t = 1,25 с — −1,745·10⁻⁸ и −2,233·10⁻³; старый y из golden.txt."""
    v, exact = VARIANTS['CORE02'], mp.mpf('0.151326580122')
    new, old = go(v, '0.005', 250, 'spec').sig[-1][0], go(v, '0.005', 250).sig[-1][0]
    near(new - exact, '-1.745e-8', 1e-11)
    near(old - exact, '-2.233e-3', 1e-6)
    near(new, '0.151326562670', 1e-12)


def test_delayed_feedback_against_series():
    """R = 1, W = 1/(0,5p + 1), H = 0,7·e^(−0,3p): y = Σ(−K)^k·P(k + 1, (t − kτ)/T). Порядок 2 по h."""
    exact = sum(mp.mpf('-0.7') ** k * mp.gammainc(k + 1, 0, (2 - k * mp.mpf('0.3')) / mp.mpf('0.5'), regularized=True)
                for k in range(7))
    v = variant(W=(3, ('1', '0.5')), H=(20, ('0.7', '0.3')))
    e1, e2 = (abs(go(v, h, n, 'spec').sig[-1][0] - exact) for h, n in (('0.02', 100), ('0.01', 200)))
    assert e1 < 2e-6 and 3.9 < e1 / e2 < 4.1
    # 1.1: прямой канал H читает текущий y — запаздывания нет вовсе (§6, A3)
    no_delay = variant(W=(3, ('1', '0.5')), H=(1, ('0.7',)))
    near(go(v, '0.02', 100).sig[-1][0], go(no_delay, '0.02', 100).sig[-1][0], 1e-30)


def test_delayed_direct_path_of_g_jumps_at_nodes():
    """R = 1, G = 0,7·e^(−0,3p), H = 0: u — ступени в kτ; односторонняя история даёт полный порядок РК4."""
    exact = sum(mp.mpf('-0.7') ** k * (1 - mp.exp(-(2 - k * mp.mpf('0.3')))) for k in range(7))
    v = variant(W=(3, '11'), H=(1, '0'), G=(20, ('0.7', '0.3')))
    near(go(v, '0.01', 200, 'spec').sig[-1][0], exact, 2e-11)


def test_initial_value_is_missing_in_old_buffer():
    """1.1 не заносит в буфер u(0): W = e^(−p)/p, h = 0,5, ступенька доходит на 4/3 шага позже (точно y(2) = 1)."""
    v = variant(W=(4, ('1', '0', '0', '0', '1')), H=(1, '0'))
    near(go(v, '0.5', 4).sig[-1][0], mp.mpf(1) / 3, 1e-30)
    near(go(v, '0.5', 4, 'spec').sig[-1][0], 1, 1e-30)


def test_relay_memory_at_start():
    """М-F-003: spec фиксирует память в t = 0, 1.1 — только после первого шага."""
    v = variant(W=(6, '10'), H=(1, '0'), N=(3, ('-1', '1')), f=(4, ('0.001', '5')))
    assert [s[4] for s in go(v, '0.005', 3).sig] == [1, -1, -1, -1]
    assert [s[4] for s in go(v, '0.005', 3, 'spec').sig] == [1, 1, 1, 1]


def test_spec_rejects_long_delay():
    v = variant(W=(5, ('1', '5.12', '1', '0')))
    with pytest.raises(pm.ModelError, match='1022'):
        go(v, '0.005', 1, 'spec')
    go(v, '0.005', 1)


# --- режим spec: замечания RV-5.6m-1

@pytest.mark.parametrize('h, n', [('0.05', 20), ('0.0125', 80)])
def test_history_of_sloped_relay_law(h, n):
    """R-5.6m-1: N типа 2 с наклоном 45°, W = e^(−0,1p)/p, f = 1 + t: y(1) = 1,5·0,9 + 0,9²/2 точно."""
    v = variant(W=(4, ('1', '0', '0', '0', '0.1')), H=(1, '0'), N=(2, ('1', '0.5', '0.5', '45')), f=(1, '11'))
    near(go(v, h, n, 'spec').sig[-1][0], '1.755', 1e-30)


def test_delay_in_steps_uses_exact_fractions():
    """R-5.6m-2: d = RoundEven(τ/h), половины — точно; f64 и 200 бит здесь ошибаются."""
    for k in range(440):
        tau = F(2 * k + 1, 2) * F('0.005')
        v = variant(W=(5, ('1', str(float(tau)), '1', '0')))
        assert F(str(float(tau))) == tau
        assert pm.System(v, MPA, stages='spec').delays(F('0.005'))['W'] == (k if k % 2 == 0 else k + 1)


def test_direct_loop_with_delay_in_g():
    """R-5.6m-3, М-B-034: N и |KR·KG| > η при τG > 0 считаются. R = 1, G = 0,5·e^(−0,1p), N 8 (1; 0,5), f = 0,4, H = 0:
    u = N(f − 0,5·u(t − 0,1)) — ступени 0,4; 0,2; 0,3; 0,25."""
    v = variant(W=(3, '11'), H=(1, '0'), G=(20, ('0.5', '0.1')), N=(8, ('1', '0.5')), f=(1, ('0.4',)))
    u = go(v, '0.01', 40, 'spec').col('u')
    for k, w in ((0, '0.4'), (9, '0.4'), (10, '0.2'), (20, '0.3'), (30, '0.25')):
        near(u[k], w, 1e-30)
    with pytest.raises(pm.ModelError, match='сочетание'):
        pm.System(v, MPA)
    for h in ('0.25', '0.2'):                                         # d = 0 при τG ≤ h/2, ровно половина — тоже: MSG-072
        with pytest.raises(pm.ModelError, match='не больше половины шага'):
            go(v, h, 1, 'spec')
    assert go(v, '0.19', 1, 'spec').p.d['G'] == 1
    with pytest.raises(pm.ModelError, match='сочетание'):             # |1 + K| < η — отказ при любом τG
        pm.System(variant(W=(3, '11'), G=(20, ('-1', '0.1'))), MPA, stages='spec')


@pytest.mark.parametrize('b, relay', [('1.8000000001', True), ('1.8000000002', False), ('1.7999999999', True)])
def test_relay_memory_of_type_2_at_the_edge(b, relay):
    """R-5.6m-4: тип 2 при b ≤ a + η — реле с начальной памятью c; вход 1,8 даёт 2,1 (М-F-008)."""
    v = variant(W=(3, '11'), H=(1, '0'), N=(2, ('2.1', '1.8', b, '0')), f=(1, ('1.8',)))
    s = pm.System(v, MPA, stages='spec')
    assert s.relay is relay
    if relay:
        near(go(v, '0.01', 1, 'spec').sig[0][4], '2.1', 1e-30)


@pytest.mark.parametrize('h, n', [('0.05', 30), ('0.0125', 120)])
def test_memory_before_a_front_in_a_node(h, n):
    """R-5.6m-5: люфт (1; 0,2; 0), ξ = t, в t = 1 скачок −0,1, W = 1/p. До скачка u = t − 0,2, после — удержание 0,8
    до t = 1,1. Без части слева терялся бы путь последнего шага."""
    v = variant(W=(6, '10'), H=(1, '0'), N=(11, ('1', '0.2', '0')), f=(1, '01'), v=(6, ('-0.1', '1')))
    c = go(v, h, n, 'spec')
    near(c.sig[int(1 / F(h))][4], '0.8', 1e-30)
    near(c.sig[-1][0], F(8, 10) * F(8, 10) / 2 + F(1, 10) * F(8, 10) + (F(12, 10) ** 2 - F(8, 10) ** 2) / 2, 1e-30)


@pytest.mark.parametrize('typ, params, area', [
    (4, ('0.105', '3'), '0.315'), (6, ('3', '0.105'), '0.285'), (8, ('3', '0.07'), '0.03'), (9, ('3', '0.05', '0.105'), '3'),
    (10, ('3', '0.035', '7'), None), (4, ('0.1', '3'), '0.3'), (6, ('3', '0.1'), '0.3')])
def test_front_in_node_or_middle_of_step(typ, params, area):
    """R-5.6m-7: y′ = f, фронт в узле или ровно в середине шага h = 0,01 — площадь точна для всех типов."""
    v = variant(W=(6, '10'), H=(1, '0'), f=(typ, params))
    if area is None:
        bits = [1 if pm.prbs_bit(7, n) else -1 for n in range(6)]
        area = 3 * (F('0.035') * sum(bits[:5]) + F('0.025') * bits[5])
    near(go(v, '0.01', 20, 'spec').sig[-1][0], F(area), 1e-30)


def test_random_front_has_two_sides():
    """Тип 5: срок ступени 0,03 с в узле и в середине шага — площадь точна (М-F-007, 011)."""
    v = variant(W=(6, '10'), H=(1, '0'), f=(5, '12'))
    want = 2 * F('0.03') - F('1.44') * F('0.09')
    near(go(v, '0.01', 12, 'spec').sig[-1][0], want, 1e-30)
    near(go(v, '0.02', 6, 'spec').sig[-1][0], want, 1e-30)


def test_quantizer_history_is_the_law_on_both_sides():
    """R-5.6m-6: у квантователя левое и правое значения узла — его закон; удержания прошлого выхода нет."""
    v = variant(W=(5, ('1', '0.1', '1', '0')), H=(1, '0'), N=(10, ('0.5',)), f=(1, '01'))
    p = go(v, '0.02', 40, 'spec').p
    assert all(a == b for a, b in p.U[1:]) and p.U[13] == (0.5, 0.5) and p.U[12][1] == 0


def test_right_part_of_a_node_uses_memory_of_the_left_part():
    """R-5.6m-16: тип 4 (1; 1), ξ = t, в t = 1,2 скачок −0,7, h = 0,2: J левой части 1,2 > a, поэтому u меняет знак."""
    v = variant(W=(6, '10'), H=(1, '0'), N=(4, '11'), f=(1, '01'), v=(6, ('-0.7', '1.2')))
    assert [s[4] for s in go(v, '0.2', 6, 'spec').sig][-2:] == [1, -1]


def test_front_may_come_through_history_only():
    """R-5.6m-15: H = e^(−0,1p), g — ступенька в 0,1. В узле 0,2 воздействия непрерывны, а реле меняется по истории."""
    v = variant(W=(3, ('0', '1')), H=(20, ('1', '0.1')), N=(3, ('1', '0.2')), f=(1, ('0.5',)), g=(6, ('1', '0.1')))
    p = go(v, '0.05', 4, 'spec').p
    assert [float(x) for x in p.U[4]] == [1, -1]


# --- S_в

def test_input_rounding_against_closed_form():
    """W = 1/p, H = 0, f = 3 (постоянная): y_k = Σ h·f_j, поэтому S_в(y_k) = 3·t_k; у добавки g отклик в узле 1."""
    v = variant(W=(6, '10'), H=(1, '0'), f=(1, '3'), g=(1, '2'))
    for typ in (None, (8, ('1', '100'))):                             # с N — свой прогон на шаг, ответ тот же
        w = json.loads(json.dumps(v))
        if typ:
            w['elements']['N'] = {'type': typ[0], 'params': list(typ[1])}
        s = pm.input_rounding(w, F(1, 10), 10, [0, 5, 10])
        for k in (0, 5, 10):
            near(s['y'][k], mp.mpf(3) * k / 10 + 2, 1e-12)
            near(s['u'][k], 3, 1e-12)


# --- побитная сверка и ветвь программы

@pytest.mark.parametrize('vid, steps', [('CORE02', 2000), ('CORE03', 1000), ('CORE08', 1000)])
def test_golden_bit_by_bit(vid, steps):
    """golden.txt, РК4 CoreTests: счёт ext совпадает с Extended во всех битах."""
    core = json.loads((ROOT / f'fixtures/core/{vid.lower()}.json').read_text(encoding='utf-8'))
    V = fc.vals(core)
    c = go(VARIANTS[vid], '0.005', steps, ar=EXT)
    got = {q: {a: x for a, x in V[('cls_core', q)].items() if int(a) <= steps} for q in ('y', 'u')}
    assert got['y'] == {a: pm.to_fraction(c.sig[int(a)][0]) for a in got['y']}
    assert got['u'] == {a: pm.to_fraction(c.sig[int(a)][4]) for a in got['u']}


@pytest.mark.parametrize('vid', ['R134', 'R286'])
def test_dump_bit_by_bit(vid):
    _, out = pm.bits_of(vid)
    assert all(s[0] == s[1] for s in out.values()), out


def test_near_equal_branch_is_taken_from_the_program():
    """R139: f типа 4 с t₁ = 5 кончается в узле 1000; h Delphi чуть меньше 0,005, поэтому в точном счёте узел ещё на
    импульсе, а накопленное t программы — уже нет."""
    fx = json.loads((ROOT / 'fixtures/delphi/R139.json').read_text(encoding='utf-8'))
    V = fc.vals(fx)
    h = pm.from_fraction_exact(V[('cls', 'Hs')]['-'])
    c, ce = pm.run_as_program(VARIANTS['R139'], h, 1100)
    assert ce is not None and {(k, w) for k, w, *_ in c.dec.diff} <= {(k, 'f4') for k in (1000, 1001)} and c.dec.diff
    assert all(abs(g) <= T for _, _, g, T in c.dec.near)
    own = pm.run(pm.System(VARIANTS['R139'], MPA), h, 1100)
    y = V[('cls', 'y')]['1100']
    assert abs(pm.to_fraction(c.sig[1100][0]) - y) < F(1, 10 ** 15) < abs(pm.to_fraction(own.sig[1100][0]) - y)


# --- S_p

def test_sensitivity_first_order_link():
    """y = K(1 − e^(−t/T)) у РК4 с малым шагом: S_p = |y| + |K·(t/T)·e^(−t/T)| (K, T не точны в f64) и вклад h."""
    v = variant(W=(3, ('1.3', '0.7')), H=(1, '0'))
    s = pm.sensitivity(v, F(1, 100), 100, [100], stages='spec')
    x = mp.exp(-1 / mp.mpf('0.7'))
    part = mp.mpf('1.3') / mp.mpf('0.7') * x
    assert s['inputs'] == ['W1', 'W2', 'h'] and not s['branch']
    near(s['y'][100], mp.mpf('1.3') * (1 - x) + 2 * part, 1e-7)
    near(s['by_input']['h']['y'], part, 1e-7)


def test_sensitivity_matches_central_difference_with_relay_and_delay():
    v = variant(order='N', W=(5, ('1.1', '0.13', '0.9', '0.3')), N=(3, ('1.3', '0.2')), f=(1, ('0.7',)))
    h, d = F(1, 100), F(1, 10 ** 12)
    s = pm.sensitivity(v, h, 150, [150], with_h=False)

    def y(k, i, m):
        w = json.loads(json.dumps(v))
        p = w['elements'][k]['params']
        p[i] = str(mp.nstr(mp.mpf(p[i]) * (1 + m * mp.mpf(1) / 10 ** 12), 40))
        return go(w, h, 150).sig[-1][0]
    with mp.workdps(50):
        ref = sum(abs(y(k, i, 1) - y(k, i, -1)) / 2 * 10 ** 12 for k, i in (('W', 0), ('W', 1), ('W', 2), ('W', 3), ('N', 0), ('N', 1), ('f', 0)))
    assert d and set(s['inputs']) == {'W1', 'W2', 'W3', 'W4', 'N1', 'N2', 'f1'}
    near(s['y'][150], ref, 1e-9)


# --- показатели и интегралы

def test_step_quality_second_order():
    """Звено ζ = 0,3, ω = 1 на точной кривой: σ = 37,2326 %, t_м = π/√(1 − ζ²) (М-K-091, 092)."""
    z, w = mp.mpf('0.3'), mp.sqrt(1 - mp.mpf('0.09'))
    t = [mp.mpf(k) / 50 for k in range(1, 2501)]
    y = [1 - mp.exp(-z * x) * (mp.cos(w * x) + z / w * mp.sin(w * x)) for x in t]
    q = pm.step_quality(t, y, MPA)
    near(q['sigma'], '37.2326', 5e-3)
    near(q['tpeak'], mp.pi / w, 1e-4)
    assert (q['valid'], q['settled'], q['hasrise'], q['notes']) == (1, 1, 1, [])


def test_rectangles_control_number():
    """М-F-017: e = e^(−t), T = 3, 2000 правых прямоугольников."""
    c = go(variant(W=(3, '11'), H=(1, '0')), '0.0015', 2000)
    i1, i2 = pm.integrals(c, mp.mpf('0.0015'), MPA)
    near(i1, '0.9495004500983', 1e-12)
    near(i2, '0.4980128570462', 1e-12)


def test_weight_info_control_number():
    """М-F-018: W = 2/(p + 1), T = 2, 2000 интервалов: площадь 0,665014663976, максимум 2 в нуле."""
    v = variant(W=(3, '21'), H=(1, '1'))
    q = pm.weight_info(go(v, '0.001', 2000, unit=True, weight=True), MPA)
    near(q['hend'], '0.665014165216', 1e-12)
    near(q['area'], '0.665014663976', 1e-12)
    assert q['wmax'] == 2 and q['twmax'] == 0


# --- проверка в fixtures_check не пустая

def test_checker_fails_with_other_stages(monkeypatch):
    """Стадии по М-F-012 вместо стадий Delphi: сверка обязана дать «сверх допуска» у процесса с запаздыванием."""
    path = str(ROOT / 'fixtures/delphi/R091.json')
    fx = json.loads(Path(path).read_text(encoding='utf-8'))
    v, V = dict(fx['input'], id='R091'), fc.vals(fx)

    def over():
        rep = fc.Rep('R091')
        fc.check_process(rep, V, v, 0, fx['messages'])
        return {(r['window'], r['quantity']) for r in rep.rows if not r['ok']}, len(rep.rows)
    bad, n = over()
    assert not bad and n > 150
    system = pm.System
    monkeypatch.setattr(pm, 'System', lambda v, ar, letters=None, vary=None, stages='delphi': system(v, ar, letters, vary, 'spec'))
    bad, _ = over()
    assert {('cls', 'y'), ('cls', 'u'), ('weight', 'h'), ('weight', 'w'), ('stepq', 'trise')} <= bad
