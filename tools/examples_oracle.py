"""Числа примеров моделей (app/examples) без ядра: оракул mpmath и свой точный счёт процесса → fixtures/examples.json.

  python tools/examples_oracle.py            сверить fixtures/examples.json, около 20 с
  python tools/examples_oracle.py --write    записать заново

Корни, запасы, показатели линейной системы, интегралы и гармоническая линеаризация — `oracle/`. Процесс с запаздыванием,
насыщением, реле и нагрузкой оракул не считает: здесь — ряды Тейлора на отрезках между событиями (`Process`). Их
проверяют на системах, которые оракул считает: tools/tests/test_examples.py.

Допуск — tolerances.md, таблица 5.1, пара А:
- алгебра и частоты (EXACT): T порядка 10⁻¹⁴; взято 10⁻¹² — запас на обусловленность, на вывод не влияет;
- процесс: E_тр = 100·(rtol·Y + atol), и из него переносом σ, tр, I₁, I₂. Прибавки сетки нет: вершины и переходы
  программа уточняет.
"""
import argparse
import json
import sys
from fractions import Fraction
from itertools import zip_longest
from pathlib import Path

import numpy as np
from mpmath import mp, mpf

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from oracle import cli, integral, poly  # noqa: E402

FILES, OUT = ROOT / "app/examples", ROOT / "fixtures/examples.json"
DPS = 20
EXACT = 1e-12
RTOL, ATOL = 1e-9, 1e-12
TINY = mpf(10) ** -14                # моменты ближе этого — один и тот же
RELAY_BAND = Fraction(1, 10000)     # полоса реле δ, М-F-008
FORMULAS = {"1/(p*(0.8*p+1))": ([1], ["0.8", 1, 0])}


# ------------------------------------------------------------------------------------------------ модель из файла

def example(name: str, pin: int = 0, **letters) -> dict:
    """Звенья примера числами: {позиция: (тип, параметры)}; `pin` — снимок по счёту, `letters` — вместо букв файла."""
    doc = json.loads((FILES / f"{name}.json").read_text(encoding="utf-8"))
    if pin:
        doc = doc["snapshots"][pin - 1]
    values = {**doc["letters"], **letters}
    return {e["position"]: (e["type"], [e["formula"]] if "formula" in e else [Fraction(values.get(p, p)) for p in e["params"]])
            for e in doc["elements"]}


def link(kind: int, p: list) -> dict:
    """Дробь звена, учебные формулы."""
    if kind == 1:
        num, den = [p[0] if p else 0], [1]
    elif kind == 2:                                                         # K1 + K2/p + K3·p/(Tp + 1)
        k1, k2, k3, t = (p + [0, 0, 0, 0])[:4]
        num, den = ([k1 * t + k3, k1 + k2 * t, k2], [t, 1, 0]) if k3 else ([k1, k2], [1, 0])
    elif kind == 3:
        num, den = [p[0]], [p[1], 1]
    elif kind == 5:
        num, den = [p[0]], [p[2] * p[3], p[2] + p[3], 1]
    elif kind == 15:
        num, den = [p[0]], [p[1] ** 2, 2 * p[2] * p[1], 1]
    elif kind == 19:                                                        # Kp(1 + 1/(Ti·p) + Td·p/(1 + Td·p/N))
        k, ti, td, n = p
        num, den = [k * ti * td * (1 + 1 / n), k * (ti + td / n), k], [ti * td / n, ti, 0]
    elif kind == 21:
        num, den = FORMULAS[p[0]]
    else:
        raise ValueError(f"тип {kind} здесь не описан")
    return {"num": [str(c) for c in num], "den": [str(c) for c in den], "tau": str(p[1]) if kind == 5 else "0"}


def scheme(model: dict) -> dict:
    return {x: link(*model[x]) for x in "WRH"}


def ask(command: str, model: dict, **more) -> dict:
    return cli.run(command, {"dps": DPS, "scheme": scheme(model), **more})


# -------------------------------------------------------------------------------------------------------- процесс

class Process:
    """Процесс схемы из нулевого состояния до `end`, G = 0.

    Между событиями система линейна, и её решение — степенной ряд: шаг STEP, ORDER членов, 20 знаков. Событие —
    переключение N, скачок нагрузки, приход скачка u через запаздывание.
    """
    STEP, ORDER = mpf(1) / 20, 24

    @mp.workdps(DPS)
    def __init__(self, model: dict, end, order: str = "R"):
        self.end, self.order = mpf(end), order
        self.f = self.num(model["f"][1][0])
        kind, p = model["v"]
        # Воздействие v: постоянное или скачок в заданный момент
        self.load, self.load_at = map(self.num, p if kind == 6 else [*p, 0, 0][:2])
        self.law, self.n = model["N"][0], [self.num(x) for x in model["N"][1]]
        self.parts = {x: self.states(link(*model[x])) for x in "RWH"}
        self.tau = self.num(Fraction(link(*model["W"])["tau"]))
        self.pieces: list[tuple] = []                                        # начало, длина, ряды y, u, ξ
        self.switches: list = []
        self.run()

    @staticmethod
    def num(x) -> mpf:
        x = Fraction(x)
        return mpf(x.numerator) / x.denominator

    def states(self, part: dict) -> tuple:
        """Дробь в форме управляемости: знаменатель, выход от состояния, прямой член."""
        den = [self.num(c) for c in part["den"]]
        num = [self.num(c) for c in part["num"]]
        num = [mpf(0)] * (len(den) - len(num)) + num
        through = num[0] / den[0]
        rest = [(b - through * a) / den[0] for a, b in zip(den[1:], num[1:])]
        return [a / den[0] for a in den[1:]], rest, through

    def branch(self, level) -> tuple:
        """Нынешняя ветвь N: u = k·ξ + b."""
        if self.law == 1:
            return mpf(1), mpf(0)
        if self.law == 3:
            return mpf(0), level * self.n[0]
        return (mpf(self.n[0]), mpf(0)) if level == 0 else (mpf(0), level * self.n[1])

    def left(self, level, x):
        """Насколько ξ ушёл с ветви: больше нуля — пора переключать."""
        if self.law == 3:
            return -level * x - self.n[1] - self.num(RELAY_BAND)
        if self.law == 8:
            return abs(self.n[0] * x) - self.n[1] if level == 0 else self.n[1] - level * self.n[0] * x
        return mpf(-1)

    def series(self, start, state: dict, level) -> dict:
        """Ряды всех сигналов от `start`."""
        on = self.load if start >= self.load_at - TINY else mpf(0)
        k, b = self.branch(level)
        late = self.delayed(start - self.tau) if self.tau else None
        x = {name: [list(values)] for name, values in state.items()}
        y, u, xi = [], [], []

        def out(name, i, signal):
            _, rest, through = self.parts[name]
            # Состояния — от старшей производной к самой координате
            return sum((c * s for c, s in zip(rest, x[name][i])), mpf(0)) + through * signal

        for i in range(self.ORDER):
            one = mpf(1) if i == 0 else mpf(0)
            y.append(out("W", i, mpf(0)))
            e = self.f * one - out("H", i, y[i])
            if self.order == "R":
                xi.append(out("R", i, e) + on * one)
                u.append(k * xi[i] + b * one)
            else:                                                            # N, затем v; R = 1
                xi.append(e)
                u.append(k * e + (b + on) * one)
            entry = {"R": e, "H": y[i], "W": (late[i] if self.tau else u[i])}
            for name, (den, _, _) in self.parts.items():
                if not den:
                    x[name].append([])
                    continue
                now = x[name][i]
                top = entry[name] - sum((a * s for a, s in zip(den, now)), mpf(0))
                x[name].append([v / (i + 1) for v in [top, *now[:-1]]])
        return {"x": x, "y": y, "u": u, "xi": xi}

    def delayed(self, at) -> list:
        """Ряд u около `at`; до нуля u = 0."""
        for start, length, _, u, _ in reversed(self.pieces):
            if start <= at + TINY:
                shift = at - start
                if shift == 0:
                    return u
                return [sum((mp.binomial(j, i) * u[j] * shift ** (j - i) for j in range(i, self.ORDER)), mpf(0))
                        for i in range(self.ORDER)]
        return [mpf(0)] * self.ORDER

    def run(self) -> None:
        state = {name: [mpf(0)] * len(den) for name, (den, _, _) in self.parts.items()}
        level = 1 if self.law == 3 else 0
        now, knots = mpf(0), {mpf(0) + self.tau, self.load_at}
        while now < self.end:
            grid = (mp.floor(now / self.STEP + TINY) + 1) * self.STEP
            stop = min([grid, self.end, *(k for k in knots if k > now + TINY)])
            rows = self.series(now, state, level)
            gone = lambda s: self.left(level, mp.polyval(rows["xi"][::-1], s))  # noqa: E731
            length = stop - now
            probes = [length * i / 8 for i in range(1, 9)]
            hit = next((i for i, s in enumerate(probes) if gone(s) > 0), None)
            if hit is not None:
                a, b = probes[hit] - length / 8, probes[hit]
                for _ in range(70):
                    middle = (a + b) / 2
                    a, b = (a, middle) if gone(middle) > 0 else (middle, b)
                length = b
            self.pieces.append((now, length, rows["y"], rows["u"], rows["xi"]))
            state = {name: [mp.polyval([r[i] for r in reversed(values)], length) for i in range(len(state[name]))]
                     for name, values in rows["x"].items()}
            now += length
            if hit is not None:
                xi = mp.polyval(rows["xi"][::-1], length)
                level = -level if self.law == 3 else (int(mp.sign(xi)) if level == 0 else 0)
                self.switches.append(now)
                if self.tau:
                    knots.add(now + self.tau)

    # -------------------------------------------------------------------------------------------- показатели

    @staticmethod
    def slope(row: list) -> list:
        return [i * c for i, c in enumerate(row)][1:]

    def zeros(self, row: list, length) -> list:
        """Нули ряда на отрезке: смены знака на 8 частях."""
        value = lambda s: mp.polyval(row[::-1], s)  # noqa: E731
        found, knots = [], [length * i / 8 for i in range(9)]
        for a, b in zip(knots, knots[1:]):
            if value(a) * value(b) < 0:
                found.append(mp.findroot(value, (a, b), solver="anderson", tol=mpf(10) ** -34, verify=False))
        return found

    def tops(self) -> list:
        """Экстремумы y: (t, y)."""
        return [(t0 + s, mp.polyval(y[::-1], s)) for t0, length, y, *_ in self.pieces for s in self.zeros(self.slope(y), length)]

    def crossings(self, level) -> list:
        """Моменты y = level и наклон."""
        found = []
        for t0, length, y, *_ in self.pieces:
            for s in self.zeros([y[0] - level, *y[1:]], length):
                found.append((t0 + s, mp.polyval(self.slope(y)[::-1], s)))
        return found

    def integrals(self) -> tuple:
        """∫|f − y| и ∫(f − y)²."""
        first = second = mpf(0)
        for _, length, y, *_ in self.pieces:
            e = [self.f - y[0], *(-c for c in y[1:])]
            whole = [mpf(0), *(c / (i + 1) for i, c in enumerate(e))]
            knots = [mpf(0), *self.zeros(e, length), length]
            first += sum(abs(mp.polyval(whole[::-1], b) - mp.polyval(whole[::-1], a)) for a, b in zip(knots, knots[1:]))
            square = [sum((e[j] * e[i - j] for j in range(i + 1)), mpf(0)) for i in range(self.ORDER)]
            second += mp.polyval([mpf(0), *(c / (i + 1) for i, c in enumerate(square))][::-1], length)
        return first, second


# --------------------------------------------------------------------------------------------------------- числа

def row(view: str, name: str, value, tol, **letters) -> dict:
    return {**letters, "view": view, "id": name, "value": mp.nstr(mpf(value), 17), "tol": float(mp.nstr(mpf(tol), 3))}


def exact(view: str, name: str, value, **letters) -> dict:
    return row(view, name, value, EXACT * max(1, abs(mpf(value))), **letters)


def frequency(model: dict, **letters) -> list:
    got = ask("margins", model)
    cut, turn = got["crossover"][0], got["phase_crossover"][0]
    return [exact("freq.nyquist", "gainCrossover", cut["omega"], **letters),
            exact("freq.nyquist", "phaseMargin", cut["phase_margin_deg"], **letters),
            exact("freq.nyquist", "phaseCrossover", turn["omega"], **letters),
            exact("freq.nyquist", "gainMargin", turn["gain_margin_db"], **letters)]


def quality(process: Process, settled: bool = True, **letters) -> list:
    """σ, tр, I₁, I₂ при y∞ = f; `settled` — к концу окна процесс установился, и tр программа называет."""
    top = max(y for _, y in process.tops())
    error = 100 * (RTOL * max(top, process.f) + ATOL)
    last, slope = max(c for side in (mpf("0.95"), mpf("1.05")) for c in process.crossings(side * process.f))
    first, second = process.integrals()
    return [row("process", "overshoot", 100 * max(top - process.f, 0) / process.f, 100 * error / process.f, **letters),
            *([row("process", "settlingTime", last, error / abs(slope), **letters)] if settled else []),
            row("process", "integral1", first, process.end * error, **letters),
            row("process", "integral2", second, 2 * process.end * process.f * error, **letters)]


def search(name: str, pairs: list, end: float) -> list:
    """I₁ на [0; end] у каждой устойчивой пары A, B, по возрастанию: f64, шаг 5 мс, трапеции. Нужен только порядок."""
    found, h = [], 0.005
    for a, b in pairs:
        num, den = ({x: np.array([float(Fraction(c)) for c in part[key]]) for x, part in scheme(example(name, A=a, B=b)).items()}
                    for key in ("num", "den"))
        # Φ = RW·d_H/D: e = 1 − y по самому выходу, а не по датчику
        top = np.polymul(np.polymul(num["R"], num["W"]), den["H"])
        whole = np.polyadd(np.polymul(np.polymul(den["R"], den["W"]), den["H"]), np.polymul(np.polymul(num["R"], num["W"]), num["H"]))
        if max(np.roots(whole).real) > -0.03:
            continue
        n = len(whole) - 1
        m = np.zeros((n + 1, n + 1))                                         # состояния и единичная ступень
        m[0, :n], m[0, n] = -whole[1:] / whole[0], 1 / whole[0]
        m[1:n, :n - 1] = np.eye(n - 1)
        step = term = np.eye(n + 1)
        for i in range(1, 25):
            term = term @ m * h / i
            step = step + term
        x, out, e = np.append(np.zeros(n), 1.0), np.append(np.zeros(n - len(top)), top), np.empty(round(end / h) + 1)
        for i in range(len(e)):
            e[i] = 1 - out @ x[:n]
            x = step @ x
        found.append((float(np.trapezoid(np.abs(e), dx=h)), a, b))
    return sorted(found)


def best(name: str, pairs: list, end: str, **sweep) -> list:
    """Лучший по I₁: пара — перебором, числа — оракулом на том же отрезке, что у программы: 3/|Re p| самого медленного, до 50 с."""
    first, second = search(name, pairs, float(end))[:2]
    # Ошибка — f − y, как в программе; у команды `integral` оракула она f − Hy
    num, den, _ = cli._rat(cli._scheme({"scheme": scheme(example(name, A=first[1], B=first[2]))}).phi())
    got = integral.integrals(poly.sub(den, num), den, False, Fraction(end), DPS)
    # Второй по качеству хуже заметно: выбор от погрешности не зависит
    assert second[0] - first[0] > 1e-3, (first, second)
    error = mpf(end) * 100 * (RTOL * 2 + ATOL)
    return [row("minimum", "integral1", got["I1"], error, best={"A": first[1], **({"B": first[2]} if sweep else {})}, **sweep)]


def stable(name: str, column: list, b: str) -> dict:
    """Какие A столбца устойчивы при этом B: Раус в точных дробях."""
    good = [a for a in column if ask("roots", example(name, A=a, B=b))["stable"]]
    return {"view": "routh.routhGrid", "id": "stable", "B": b, "values": good}


def cycle(process: Process, **letters) -> list:
    """Последний период: полуразмах и частота."""
    tops = [y for _, y in process.tops()][-2:]
    size, middle = abs(tops[1] - tops[0]) / 2, (tops[0] + tops[1]) / 2
    rises = [t for t, slope in process.crossings(middle) if slope > 0][-2:]
    speed = min(abs(s) for _, s in process.crossings(middle)[-3:])
    error = 100 * (RTOL * (middle + size) + ATOL)
    omega = 2 * mp.pi / (rises[1] - rises[0])
    return [row("process", "cycleAmplitude", size, error, **letters),
            row("process", "cycleMean", middle, error, **letters),
            row("process", "cycleFrequency", omega, omega ** 2 / mp.pi * error / speed, **letters)]


@mp.workdps(DPS)                    # точность mpmath общая на процесс: её мог сменить кто угодно
def numbers() -> dict:
    whole = [str(i) for i in range(11)]
    out = {}

    name = "pi-oscillatory"
    plant = link(*example(name)["W"])
    limit = cli.run("critical_gain", {"dps": DPS, "scheme": {"W": plant, "R": {"num": ["1/2", "A"], "den": [1, 0]}}})
    out[name] = [exact("roots.rootLocus", "criticalA", limit["k_cr_mp"]),
                 exact("roots.rootLocus", "criticalFrequency", limit["omega_cr"][0])]
    # Вариант (A = 2) и оба снимка (A = 1 и A = 3): у A = 1 фаза до −180° не доходит
    for pin, end in ((0, "7.6"), (1, "8.6"), (2, "10")):
        model, held = example(name, pin), {"pin": pin} if pin else {}
        out[name] += [*(frequency(model, **held) if pin != 1 else []),
                      exact("freq.magnitude", "resonancePeak", ask("peak", model)["M"], **held),
                      *quality(Process(model, end), **held)]
    out[name] += best(name, [(a, "0") for a in whole], "21.6")

    name = "pid-delay"
    out[name] = [*frequency(example(name)), *quality(Process(example(name), 10))]

    name = "pid-two-parameters"
    # Процесс при B = 0 затухает медленно: за 10 с не устанавливается
    out[name] = [*frequency(example(name)), *quality(Process(example(name), 10), settled=False),
                 *(stable(name, whole, str(b)) for b in range(6)),
                 *best(name, [(a, "0") for a in whole], "20.5", minimumB=["0", "0", "1"]),
                 *best(name, [(a, str(b)) for a in whole for b in range(6)], "50", minimumB=["0", "5", "1"])]

    name = "pi-saturation"
    limited = Process(example(name), 10)
    top = max(y for _, y in limited.tops())
    error = 100 * (RTOL * top + ATOL)
    out[name] = [row("process", "maximum", top, error),
                 row("process", "integral1", limited.integrals()[0], limited.end * error)]
    out[name] += quality(Process(example(name, 1), 10), pin=1)

    name = "relay-delay"
    model = example(name)
    size, threshold = model["N"][1]
    relay = {"type": "general", "b": str(size), "c_on": str(threshold + RELAY_BAND), "c_off": str(-threshold - RELAY_BAND)}
    [found] = ask("harmonic", model, relay=relay)["solutions"]
    out[name] = [exact("analysis.harmonic", "cycleInput", found["a"]), exact("analysis.harmonic", "cycleFrequency", found["omega"]),
                 *cycle(Process(model, 10, "N"))]

    name = "servo-load"
    drive = link(*example(name)["W"])
    # K1 = 2, K3 = 1, T = 0,1: числитель R — [K1·T + K3, K1 + A·T, A]
    limit = cli.run("critical_gain", {"dps": DPS, "scheme": {"W": drive, "R": {"num": ["1.2", "2+A/10", "A"], "den": ["0.1", 1, 0]}}})
    out[name] = [exact("roots.rootLocus", "criticalA", limit["k_cr_mp"]),
                 *quality(Process(example(name), "9.9")),
                 # Без интегральной части нагрузка v оставляет ошибку −v/K1
                 exact("process", "steadyState", 1 + Process.num(example(name)["v"][1][0]) / 2, A="0")]
    return out


def dumps(data: dict) -> str:
    """По числу на строку: дифф читаем."""
    parts = [f' {json.dumps(name)}: [\n' + ",\n".join(f"  {json.dumps(r, ensure_ascii=False)}" for r in rows) + "\n ]"
             for name, rows in data.items()]
    return "{\n" + ",\n".join(parts) + "\n}\n"


def differences(ready: dict, wanted: dict) -> list:
    """Чем файл отличается от нового счёта: 10⁻¹² — это округление записи и f64 перебора."""
    def keys(r):
        return {k: v for k, v in r.items() if k not in ("value", "tol")}

    return [f"{name}: {new}" for name in {*ready, *wanted}
            for old, new in zip_longest(ready.get(name, []), wanted.get(name, []))
            if old is None or new is None or keys(old) != keys(new)
            or "value" in new and (abs(mpf(old["value"]) - mpf(new["value"])) > 1e-12 * abs(mpf(new["value"]))
                                   or abs(old["tol"] / new["tol"] - 1) > 0.02)]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--write", action="store_true")
    write = ap.parse_args().write
    sys.stdout.reconfigure(encoding="utf-8")
    fresh = numbers()
    if write:
        OUT.write_text(dumps(fresh), encoding="utf-8", newline="\n")
    wrong = differences(json.loads(OUT.read_text(encoding="utf-8")), fresh)
    print(*(wrong or [f"чисел {sum(map(len, fresh.values()))}: сошлись"]), sep="\n")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
