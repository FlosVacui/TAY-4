"""Сквозная сверка `control-cli` и модуля Python `tay4` на 354 вариантах `fixtures` и всех примерах.

1. **CLI против Python — до бита.** Каждое число CSV читается обратно и сравнивается с рядом модуля. Заодно
   проверяется запись: кратчайшие цифры — те же, что у `repr` Python (М-I-015).
2. **CSV против Delphi** (`fixtures/delphi`): ЛАЧХ, ЛФЧХ (по модулю 360°), АФХ, АЧХ, корни. Это проверка проводки —
   тот ли канал, та ли точка, тот ли столбец: порог 1e-10 относительно ловит и подмену запаздывания дробью Паде.
   Точность по допускам
   `tolerances.md` проверяют scheme_check, freq_check, roots_check. Значения с пометкой причуды пропускаются.
3. **`Control.tab` против Delphi.** Клетки таблиц корней и частот строятся здесь заново точной десятичной арифметикой
   из чисел Delphi и сверяются строками. Клетка годится и тогда, когда число Delphi лежит у самой половины (ПД-32).
4. **Числа Python**: `step(0.1)`, `step("0.1")` и `-tmax 0.1` — одни и те же биты; буквы — так же.
5. **Поиск минимума**: `/min` против `System.minimum` до бита, одни байты при 1, 3 и 16 потоках, прерывание.
6. **Прерывание** и повторный запуск: код возврата, журнал, те же байты.

    python crates/cli/scripts/cli_check.py ПРОГРАММА [--module ПАПКА] [--every N] [--jobs N]

Эталона самих файлов `Control.tab` пока нет: его выгрузит ветка `oracle` (fixtures/README.md, R-1.8-5).
"""
import argparse
import json
import math
import os
import re
import signal
import subprocess
import sys
import tempfile
import time
import warnings
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from decimal import ROUND_HALF_UP, Decimal, localcontext
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

import variant_v3 as v3  # noqa: E402

DATE = "2026-12-24 01:02:03"
# сетки выгрузки Delphi: lg ω от, до, точек — fixtures/README.md
GRIDS = {"bode": ("0.01", "100", 21), "nyquist": ("0.0001", "10000", 21), "ach": ("0.01", "10000", 21)}
COARSE = 1e-10


def documents():
    """(имя, вариант v3, ключи, запись fixtures или None)."""
    for path in sorted((ROOT / "schemas/examples").glob("*.json")):
        yield path.stem, path.read_bytes(), {"openpt": "h", "pade": 4}, None
    for item in json.loads((ROOT / "fixtures/variants.json").read_text(encoding="utf-8"))["variants"]:
        doc = v3.default_variant()
        doc["elements"][1]["params"] = ["1"]                                    # не заданное R — единица
        for e in doc["elements"]:
            if src := item["elements"].get(e["position"]):
                e.update(type=src["type"], params=src["params"])
                if src["type"] == v3.FORMULA_TYPE:
                    e["formula"] = src["formula"]
        doc.update(order=item["order"], letters=item["letters"])
        yield item["id"], v3.dumps_v3(doc), {"openpt": "hx"[item["openpt"] - 1], "pade": item["pade"]}, item


def run(program, args, **kw):
    return subprocess.run([str(program), *map(str, args)], capture_output=True, **kw)


def read_csv(path):
    if not path.exists():
        return None
    head, *rows = path.read_text(encoding="utf-8").splitlines()
    head = head.split(";")
    columns = {name: [] for name in head}
    for row in rows:
        for name, x in zip(head, row.split(";"), strict=True):
            columns[name].append(x)
    return columns


def digits(text):
    """Значащие цифры и порядок записи числа."""
    _, d, e = Decimal(text).as_tuple()
    s = "".join(map(str, d)).lstrip("0")
    cut = s.rstrip("0")
    return cut, e + len(s) - len(cut) if cut else 0


class Case:
    def __init__(self, program, tay4, name, data, keys, item):
        self.problems, self.stats = [], Counter()
        self.name = name
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
            self.folder = Path(folder)
            variant = self.folder / "v.json"
            variant.write_bytes(data)
            common = ["-calc", variant, "-openpt", keys["openpt"], "-pade", keys["pade"]]
            f = self.folder
            for key, (lo, hi, n) in GRIDS.items():
                r = run(program, [*common, f"-{key}", f / key, "-wmin", lo, "-wmax", hi, "-points", n])
                self.codes(key, r)
            r = run(program, [*common, "-step", f / "step", "-roots", f / "roots", "-tab", f / "tab", "-date", DATE,
                              "-quality", f / "quality", "-tf", f / "tf", "-tpoints", 400])
            self.codes("rest", r)
            self.python(tay4, data, keys)
            if item is not None:
                self.delphi(json.loads((ROOT / f"fixtures/delphi/{name}.json").read_text(encoding="utf-8")))

    def bad(self, text):
        self.problems.append(f"{self.name}: {text}")

    def codes(self, key, r):
        self.stats[f"код {r.returncode}"] += 1
        err = r.stderr.decode("utf-8")
        if r.returncode not in (0, 3) or "MSG-067" in err or "panicked" in err:
            self.bad(f"{key}: код {r.returncode}, {err[:300]}")
        if (r.returncode != 0) and not re.search(r"MSG-\d{3}\. ", err):
            self.bad(f"{key}: отказ без номера сообщения: {err[:300]}")

    def same(self, name, csv, series):
        """Числа файла и ряд Python — одни биты; пустому полю отвечает nan."""
        if len(csv) != len(series):
            return self.bad(f"{name}: строк {len(csv)} и {len(series)}")
        for i, (text, x) in enumerate(zip(csv, series)):
            self.stats["чисел"] += 1
            if text == "":
                ok = math.isnan(x)
            else:
                ok = float(text).hex() == (x + 0.0).hex() and digits(text) == digits(repr(x))
            if not ok:
                return self.bad(f"{name}[{i}]: файл {text!r}, Python {x!r}")

    def python(self, tay4, data, keys):
        def attempt(work):
            try:
                return work()
            except tay4.Error as e:
                self.stats["отказов Python"] += 1
                assert e.msg and str(e).startswith(e.msg), e
                return None
        variant = tay4.Variant.loads(data)
        system = attempt(lambda: tay4.System(variant, openpt=keys["openpt"], pade=keys["pade"]))
        for key, (lo, hi, n) in GRIDS.items():
            csv = read_csv(self.folder / key)
            got = system and attempt(lambda: getattr(system, key)(wmin=float(lo), wmax=float(hi), points=n))
            if (csv is None) != (got is None):
                self.bad(f"{key}: файл {'есть' if csv else 'нет'}, Python {'есть' if got else 'нет'}")
            elif csv:
                for column, series in got.items():
                    if column == "code":
                        if [c or None for c in csv["code"]] != series:
                            self.bad(f"{key}: коды точек")
                    else:
                        self.same(f"{key}.{column}", csv[column], series)
        csv, got = read_csv(self.folder / "step"), system and attempt(lambda: system.step(tpoints=400))
        if (csv is None) != (got is None):
            self.bad("step: файл и Python расходятся")
        elif csv:
            for column in ("t", "y", "dy_dt"):
                self.same(f"step.{column}", csv[column], got[column])
        csv, got = read_csv(self.folder / "roots"), system and attempt(system.roots)
        if (csv is None) != (got is None):
            self.bad("roots: файл и Python расходятся")
        elif csv:
            flat = [(kind, z) for kind in ("closed", "open_pole", "open_zero") for z in got[kind]]
            if csv["type"] != [k for k, _ in flat]:
                self.bad("roots: группы")
            self.same("roots.re", csv["re"], [z.real for _, z in flat])
            self.same("roots.im", csv["im"], [z.imag for _, z in flat])
            right, axis = system.routh()
            tol = [1e-9 * max(1, abs(z)) for z in got["closed"]]
            if system.order <= 10 and right != sum(z.real > t for z, t in zip(got["closed"], tol)):
                self.stats["Раус и корни различаются"] += 1

    # --- Delphi ------------------------------------------------------------------------------------------------------

    def delphi(self, doc):
        book = {}
        for v in doc["values"]:
            numbers = v.get("dec", v.get("int"))
            book[v["window"], v["quantity"]] = (dict(zip(v["args"], numbers)), v["quirk"])

        def series(window, quantity):
            values, quirk = book.get((window, quantity), ({}, None))
            return None if quirk or not values else {int(k): x for k, x in values.items()}

        def compare(name, texts, window, quantity, scale=None, turn=None):
            want, codes = series(window, quantity), series(window, "code")
            if texts is None or want is None:
                return
            for i, b in want.items():
                # номер точки Delphi: у ЛАЧХ и АЧХ — номер узла своей сетки (выгружен каждый 40-й и 30-й)
                code = int(codes.get(i, 0)) if codes else 0
                i //= {"lah": 40, "ach": 30}.get(window, 1)
                a = texts[i]
                if a == "" or code != 0:
                    self.stats["точек без значения"] += 1
                    continue
                a, b = float(a), float(b)
                d = a - b
                if turn:
                    d = math.remainder(d, turn)
                size = max(abs(b), scale[i] if scale else 0, 1e-300)
                self.stats["сверено с Delphi"] += 1
                self.stats["наибольшее·1e18"] = max(self.stats["наибольшее·1e18"], int(1e18 * abs(d) / size))
                if abs(d) > COARSE * size:
                    self.bad(f"{name}[{i}]: {a!r}, у Delphi {b!r}")
        bode, nyquist, ach = (read_csv(self.folder / k) for k in GRIDS)
        if bode:
            compare("L", bode["L_dB"], "lah", "L", [1.0] * 21)
            compare("phi", bode["phi_deg"], "lah", "phi", [90.0] * 21, 360.0)
        if nyquist:
            size = [math.hypot(float(a or 0), float(b or 0)) for a, b in zip(nyquist["re"], nyquist["im"])]
            compare("re", nyquist["re"], "nyq", "re", size)
            compare("im", nyquist["im"], "nyq", "im", size)
        if ach:
            compare("A", ach["A"], "ach", "A")
        if (self.folder / "tab").exists():
            self.tab(book)

    def tab(self, book):
        text = (self.folder / "tab").read_bytes().decode("cp1251")
        lines = text.split("\r\n")
        blocks = [b.strip("\r\n").split("\r\n") for b in text.split(DATE + "\r\n")[1:]]
        assert lines[-1] == "" and all(b[0] == b[-1] == "-" * 72 for b in blocks), "линии блока"
        for block, half in zip(blocks[:2], ("c", "o")):
            starts = [i for i, s in enumerate(block) if "Коэфф." in s]
            for start, part in zip(starts, ("den", "num")):
                key = f"{half}{part}"
                want, quirk = book.get(("roottab", f"{key}.c"), ({}, "нет"))
                ok = book.get(("roottab", f"{key}.ok"), ({"-": 0}, None))[0]
                if quirk or not all(map(int, ok.values())):
                    self.stats["таблиц корней пропущено"] += 1
                    continue
                rows = []
                for s in block[start + 1:]:
                    if not re.match(r" *\d+ ", s[:4]):
                        break
                    rows.append(s)
                if len(rows) != len(want):
                    self.bad(f"tab {key}: строк {len(rows)}, у Delphi {len(want)}")
                    continue
                re_, im_ = (list(book.get(("roottab", f"{key}.{q}"), ({}, 0))[0].values()) for q in ("re", "im"))
                for i, (s, c) in enumerate(zip(rows, want.values())):
                    fields = s[4:].split()
                    self.cell(f"tab {key} a{i}", fields[0], c, 6)
                    if i > 0:
                        self.cell(f"tab {key} Re{i}", fields[1], re_[i - 1], 6)
                        im = [f for f in fields[2:] if f != "?"]
                        shown = im[0].rstrip("?") if im else "0"
                        self.cell(f"tab {key} Im{i}", shown, im_[i - 1], 6)

    def cell(self, name, shown, value, decimals):
        """Клетка против числа Delphi: та же строка или соседняя, если число у половины или мало."""
        exact = Decimal(value)
        with localcontext() as ctx:
            ctx.prec = 60
            if abs(exact) >= Decimal(10) ** 15:
                self.stats["клеток с порядком"] += 1
                if abs(Decimal(shown) - exact) > abs(exact) * Decimal("1e-5"):
                    self.bad(f"{name}: {shown}, у Delphi {value}")
                return
            want = exact.quantize(Decimal(1).scaleb(-decimals), ROUND_HALF_UP)
            self.stats["клеток"] += 1
            if shown == ("0" if want == 0 else str(want)):
                return
            step = Decimal(1).scaleb(-decimals)
            # число Delphi — с ошибкой: кратный корень порядка m известен с точностью 1e-19^(1/m)
            if abs(Decimal(shown) - exact) <= step * Decimal("0.5001") + abs(exact) * Decimal("1e-15"):
                self.stats["клеток у половины"] += 1
            elif " Im" in name and abs(Decimal(shown) + exact) <= step:
                # пара ±jω: у ядра первым идёт корень с im > 0 (М-C-021), у Delphi порядок решает шум Re
                self.stats["сопряжённых в другом порядке"] += 1
            else:
                self.stats["клеток с другим корнем"] += 1
                if abs(Decimal(shown) - exact) > max(abs(exact), 1) * Decimal("0.02"):
                    self.bad(f"{name}: {shown}, у Delphi {value}")


def same_numbers(program, tay4):
    """Число float в Python, строка и ключ командной строки — одна дробь: ряды процесса совпадают до бита."""
    path = ROOT / "schemas/examples/uc-05.json"
    variant, wrong = tay4.Variant.load(path), []
    with tempfile.TemporaryDirectory() as folder:
        out = Path(folder) / "s"
        for tmax, a in ((0.1, 0.1), (12.3, 2.3), (0.7, 1 / 8), (1e-3, 1e-5)):
            run(program, ["-calc", path, "-force", "-step", out, "-tmax", tmax, "-A", a])
            csv = read_csv(out)
            for x, y in ((tmax, a), (repr(tmax), repr(a))):
                rows = tay4.System(variant, letters={"A": y}).step(x)
                wrong += [(x, y, k) for k in ("t", "y", "dy_dt") if [float(s) for s in csv[k]] != list(rows[k])]
    print(f"tmax и буква числом: {'совпали до бита' if not wrong else wrong}")
    return not wrong


def minimum(program, tay4, cases):
    """Поиск минимума: файл `/min` и ряды Python — одни биты; одни байты при 1, 3 и 16 потоках."""
    wrong, stats = [], Counter()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        f = Path(folder)
        for name, data, keys, _ in cases:
            letters = {p for e in json.loads(data)["elements"] for p in e["params"] if p in ("A", "B")}
            if not letters:
                continue
            (f / "v.json").write_bytes(data)
            ranges = {"A": ("0.3", "2.7", "0.6"), "B": ("0.2", "0.8", "0.3")}
            for mode in ("main", "1.1"):
                files = []
                args = [w for x in sorted(letters) for w in (f"-{x.lower()}range", ":".join(ranges[x]))]
                args += ["-treg", "6"] if name.endswith(("1", "3", "5", "7", "9")) else []
                for threads in (1, 3, 16):
                    r = run(program, ["-calc", f / "v.json", "-pade", keys["pade"] if mode == "main" else 4, "-mode", mode, *args, "-force",
                                      "-threads", threads, "-min", f / "m", "-minreport", f / "r", "-mincurve", f / "c"])
                    files.append((r.returncode, *((f / x).read_bytes() if (f / x).exists() else b"" for x in "mrc"), r.stderr))
                if len(set(files)) != 1:
                    wrong.append(f"{name} {mode}: байты зависят от потоков")
                csv = read_csv(f / "m") if files[0][1] else None
                try:
                    with warnings.catch_warnings():
                        warnings.simplefilter("ignore")
                        system = tay4.System(tay4.Variant.loads(data), pade=keys["pade"] if mode == "main" else 4, mode=mode,
                                             letters={x: 1 for x in letters})
                        got = system.minimum(**{x.lower(): ranges[x] for x in letters}, settling="6" if "-treg" in args else None, curves=True)
                except tay4.Error as e:
                    stats["отказов"] += 1
                    if csv and e.msg != "MSG-007" and e.msg != "MSG-011":
                        wrong.append(f"{name} {mode}: Python — {e}")
                    csv = None
                    continue
                finally:
                    for x in "mrc":
                        (f / x).unlink(missing_ok=True)
                if csv is None:
                    wrong.append(f"{name} {mode}: файла нет, а Python посчитал")
                    continue
                for x in ("A", "B", "I1", "I2", "treg", "T"):
                    mine = ["" if math.isnan(v) else v for v in got[x]]
                    theirs = ["" if v == "" else float(v) for v in csv[x]]
                    stats["чисел"] += len(mine)
                    if mine != theirs:
                        wrong.append(f"{name} {mode}: столбец {x}")
                if csv["code"] != [c or "" for c in got["code"]] or (files[0][0] == 0) != (got["stop"] is None):
                    wrong.append(f"{name} {mode}: коды")
                stats["поисков"] += 1
                stats["посчитано"] += got["count"]
                stats["вариантов"] += got["total"]
    print(f"поиск минимума: {dict(stats)}, {'совпал до бита' if not wrong else wrong[:9]}")
    return not wrong


def interrupted_minimum(program):
    """Ctrl+C посреди перебора: код 3, строка на каждый вариант, лучший — среди посчитанных."""
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        f = Path(folder)
        args = [str(program), "-calc", str(ROOT / "schemas/examples/uc-04.json"), "-treg", "50", "-arange", "0:1:0.0001", "-min", str(f / "m"),
                "-minreport", str(f / "r"), "-mincurve", str(f / "c"), "-log", str(f / "log")]
        flags = {"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP} if os.name == "nt" else {}
        p = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, **flags)
        time.sleep(1)
        p.send_signal(signal.CTRL_BREAK_EVENT if os.name == "nt" else signal.SIGINT)
        started = time.perf_counter()
        _, err = p.communicate(timeout=60)
        waited = time.perf_counter() - started
        csv, report = read_csv(f / "m"), (f / "r").read_text(encoding="utf-8-sig")
        done = [float(x) if x else math.inf for x in csv["I1"]]
        best = min(range(len(done)), key=lambda i: (done[i], i))
        lost = csv["code"].count("notCounted")
        curve = {n for c, n in zip(*(read_csv(f / "c")[x] for x in ("criterion", "n"))) if c == "I1"}
        ok = (p.returncode == 3 and "Счёт прерван." in err.decode("utf-8") and len(done) == 10001 and 0 < lost < 10001
              and f"Лучший по I1: n = {best}," in report and "Лучшие — среди посчитанных" in report and curve == {str(best)}
              and f"Просчитано вариантов: {10001 - lost} из 10001" in report)
        print(f"прерывание поиска: код {p.returncode}, ответ через {waited * 1000:.0f} мс, не посчитано {lost} из 10001, "
              f"{'верно' if ok else 'НЕВЕРНО'}")
        return ok


def interrupted(program):
    """Ctrl+C посреди долгого счёта: код 3, причина в журнале, начатых файлов нет."""
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        f = Path(folder)
        args = [str(program), "-calc", str(ROOT / "schemas/examples/uc-04.json"), "-A", "50", "-points", "1000000", "-bode", str(f / "b"),
                "-nyquist", str(f / "n"), "-log", str(f / "log")]
        flags = {"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP} if os.name == "nt" else {}
        p = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, **flags)
        time.sleep(0.5)
        p.send_signal(signal.CTRL_BREAK_EVENT if os.name == "nt" else signal.SIGINT)
        started = time.perf_counter()
        _, err = p.communicate(timeout=30)
        waited = time.perf_counter() - started
        log = (f / "log").read_text(encoding="utf-8-sig") if (f / "log").exists() else ""
        left = sorted(x.name for x in f.iterdir())
        ok = p.returncode == 3 and "Счёт прерван." in err.decode("utf-8") and log.endswith("Код возврата: 3\n") and "n" not in left
        print(f"прерывание: код {p.returncode}, ответ через {waited * 1000:.0f} мс, файлы {left}, {'верно' if ok else 'НЕВЕРНО'}")
        return ok


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("program", type=Path)
    ap.add_argument("--module", type=Path, help="папка с модулем tay4")
    ap.add_argument("--every", type=int, default=1, help="каждый N-й вариант")
    ap.add_argument("--jobs", type=int, default=4)
    a = ap.parse_args()
    program = a.program.resolve()
    program = program if program.exists() else program.with_suffix(".exe")
    if a.module:
        sys.path.insert(0, str(a.module.resolve()))
    import tay4
    cases = list(documents())[::a.every]
    stats, problems = Counter(), []
    with ThreadPoolExecutor(a.jobs) as pool:
        for case in pool.map(lambda c: Case(program, tay4, *c), cases):
            top = max(stats["наибольшее·1e18"], case.stats.pop("наибольшее·1e18", 0))
            stats += case.stats
            stats["наибольшее·1e18"] = top
            problems += case.problems
    print(f"вариантов {len(cases)}, расхождений {len(problems)}")
    print(f"наибольшее отличие от Delphi: {stats.pop('наибольшее·1e18') / 1e18:.1e} относительно")
    for k, n in sorted(stats.items()):
        print(f"  {k}: {n}")
    for p in problems[:20]:
        print("  !", p)
    done = [same_numbers(program, tay4), minimum(program, tay4, cases), interrupted(program), interrupted_minimum(program), not problems]
    return 0 if all(done) else 1


if __name__ == "__main__":
    sys.exit(main())
