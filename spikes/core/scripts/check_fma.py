"""Проверка: в машинном коде ядра нет инструкций FMA (п. 2 ADR-0001, 2.3).

Собирает крейт ядра и его зависимости с `--emit=asm,link` для цели
(`--target`) и процессора (`--cpu`: default, native или имя), ищет в
ассемблере мнемоники FMA. Код ядра (core_spike) и libm не должны их
содержать; исключения — функции libm с явным вызовом fma (`fma`, `cbrt`),
их ядро не вызывает.
С ключом `--objdump EXE` дополнительно дизассемблирует готовую программу
через llvm-objdump (из `rustup component add llvm-tools`).

Выход 0 — FMA нет, 1 — найдены, 2 — ошибка сборки.

Пример:
    python scripts/check_fma.py --target x86_64-pc-windows-msvc --cpu native
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
CRATE = HERE.parent              # spikes/core
WS = CRATE.parent                # spikes

# Мнемоники FMA по архитектурам
FMA_RE = {
    "x86": re.compile(r"\bvf(?:n?m(?:add|sub)|maddsub|msubadd)\w*\b", re.I),
    # скалярные и векторные формы, а также предикатные SVE (fmad, fmsb, …)
    "aarch64": re.compile(r"\bf(?:n?m(?:add|sub|ad|sb)|ml[as])\b", re.I),
    "wasm": re.compile(r"relaxed_n?madd", re.I),
}
# Крейты, код которых должен быть без FMA
CHECKED = ("core_spike", "libm")
# Явный вызов fma (точная операция IEEE, биты одинаковы везде) — не нарушение.
# Исключения только для крейта libm и только по точному пути символа:
# libm::math::{fma, fmaf, cbrt} и libm::math::arch::<arch>::{fma, fmaf}::*
# (cbrt — порт CORE-MATH, вызывает fma явно). У core_spike исключений нет.
# Нарушение — неявное слияние a*b+c.
LIBM_ALLOWED = {"fma", "fmaf", "cbrt"}
_CRATE_ROOT = re.compile(r"C(?:s[0-9A-Za-z]*_)?(?=\d)")


def v0_path(sym):
    """Путь символа Rust v0: ['libm', 'math', 'cbrt', 'cbrt'] (до первого
    не-идентификатора). Для других схем имён — []."""
    m = _CRATE_ROOT.search(sym)
    if not m or "R" not in sym[:m.start() + 1]:
        return []
    i, out = m.end(), []
    while i < len(sym) and sym[i].isdigit():
        j = i
        while j < len(sym) and sym[j].isdigit():
            j += 1
        n = int(sym[i:j])
        if sym[j:j + 1] == "_":       # разделитель, если имя начинается с цифры или _
            j += 1
        out.append(sym[j:j + n])
        i = j + n
    return out


def libm_allowed(sym):
    p = v0_path(sym)
    if len(p) < 3 or p[0] != "libm" or p[1] != "math":
        return False
    if p[2] in LIBM_ALLOWED:
        return True
    return p[2] == "arch" and len(p) >= 5 and p[4] in ("fma", "fmaf")


def arch_of(target):
    if target.startswith(("x86_64", "i686")):
        return "x86"
    if target.startswith("aarch64"):
        return "aarch64"
    if target.startswith("wasm"):
        return "wasm"
    raise SystemExit(f"неизвестная архитектура {target}")


def host_target():
    out = subprocess.run(["rustc", "-vV"], capture_output=True, text=True, check=True).stdout
    return re.search(r"host: (\S+)", out).group(1)


def build(target, cpu, target_dir, canary=False, contract=False):
    # только файлы этой сборки: каталог очищается (старые .s дали бы двойной счёт)
    td = Path(target_dir)
    if td.exists():
        # удаляем только свой каталог сборки детектора, а не произвольный путь
        if not td.name.startswith("fma-"):
            raise SystemExit(f"отказ: {td} не каталог детектора (имя должно начинаться с fma-)")
        shutil.rmtree(td)
    flags = ["--emit=asm,link"]
    if cpu != "default":
        flags.append(f"-Ctarget-cpu={cpu}")
    if contract:
        flags.append("-Cllvm-args=-fp-contract=fast")
    env = dict(os.environ)
    env["RUSTFLAGS"] = " ".join(flags)
    cmd = ["cargo", "build", "--release", "--lib", "-p", "tay4-core-spike",
           "--target", target, "--target-dir", str(target_dir)]
    if canary:
        cmd += ["--features", "fma-canary"]
    r = subprocess.run(cmd, cwd=WS, env=env, capture_output=True, text=True)
    if r.returncode != 0:
        sys.stderr.write(r.stderr[-4000:])
        raise SystemExit(2)
    # раскладка каталогов у cargo меняется (deps/ или build/<крейт>/<хеш>/out/)
    return Path(target_dir) / target / "release"


LABEL_RE = re.compile(r'^("?[^\s".][^\s"]*"?):\s*(?:#.*|//.*|;.*)?$')


def scan_asm(path, rx):
    """{функция: число FMA} и число просмотренных инструкций."""
    hits = defaultdict(int)
    fn = "?"
    n_instr = 0
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            s = line.rstrip()
            m = LABEL_RE.match(s)
            if m and not s.startswith((".L", "L", "\t", " ")):
                fn = m.group(1).strip('"')
                continue
            if s.startswith(("\t", " ")):
                t = s.strip()
                if not t or t.startswith((".", "#", "//", ";")):
                    continue
                n_instr += 1
                if rx.search(t.split("#")[0].split("//")[0]):
                    hits[fn] += 1
    return hits, n_instr


def crate_of(asm_name):
    return asm_name.split("-")[0]


def run_objdump(exe, rx):
    sysroot = subprocess.run(["rustc", "--print", "sysroot"], capture_output=True,
                             text=True, check=True).stdout.strip()
    host = host_target()
    tool = Path(sysroot) / "lib" / "rustlib" / host / "bin" / "llvm-objdump"
    if os.name == "nt":
        tool = tool.with_suffix(".exe")
    r = subprocess.run([str(tool), "-d", "--no-show-raw-insn", str(exe)],
                       capture_output=True, text=True, errors="replace")
    if r.returncode != 0:
        sys.stderr.write(r.stderr[-2000:])
        raise SystemExit(2)
    hits = defaultdict(int)
    fn = "?"
    n = 0
    for line in r.stdout.splitlines():
        m = re.match(r"^[0-9a-f]+ <(.+)>:$", line)
        if m:
            fn = m.group(1)
            continue
        if re.match(r"^\s*[0-9a-f]+:\s", line):
            n += 1
            if rx.search(line):
                hits[fn] += 1
    return hits, n


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--target", default=None)
    ap.add_argument("--cpu", default="default")
    ap.add_argument("--target-dir", default=None)
    ap.add_argument("--objdump", default=None, help="готовая программа для llvm-objdump")
    ap.add_argument("--json", default=None, help="куда записать итог")
    ap.add_argument("--canary", action="store_true",
                    help="положительный контроль: собрать с явным mul_add и ждать находку")
    ap.add_argument("--contract", action="store_true",
                    help="положительный контроль: собрать с -fp-contract=fast и ждать "
                         "неявное слияние в функциях core_spike")
    a = ap.parse_args()
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    target = a.target or host_target()
    rx = FMA_RE[arch_of(target)]
    suffix = ("-canary" if a.canary else "") + ("-contract" if a.contract else "")
    tdir = Path(a.target_dir or (WS / "target" / f"fma-{target}-{a.cpu}{suffix}"))
    deps = build(target, a.cpu, tdir, a.canary, a.contract)
    report = {"target": target, "cpu": a.cpu, "crates": {}, "violations": []}
    for s in sorted(deps.rglob("*.s")):
        crate = crate_of(s.stem)
        hits, n = scan_asm(s, rx)
        c = report["crates"].setdefault(crate, {"instructions": 0, "fma": 0, "fma_functions": []})
        c["instructions"] += n
        for fn, k in hits.items():
            c["fma"] += k
            c["fma_functions"].append([fn, k])
            if crate in CHECKED and not (crate == "libm" and libm_allowed(fn)):
                report["violations"].append([crate, fn, k])
    if a.objdump:
        hits, n = run_objdump(a.objdump, rx)
        report["objdump"] = {"file": str(a.objdump), "instructions": n,
                             "fma_functions": sorted(hits.items())}
        # Нарушение — FMA в функциях ядра или libm (по имени символа). Код std
        # и compiler_builtins собран заранее и в отчёт идёт как справка. Без
        # символов (PE без PDB) функцию не определить: тоже справка.
        for fn, k in hits.items():
            path = v0_path(fn)
            ours = bool(path) and path[0] in CHECKED
            if ours and not libm_allowed(fn):
                report["violations"].append(["objdump", fn, k])
    for crate in CHECKED:
        c = report["crates"].get(crate)
        if not c or c["instructions"] == 0:
            print(f"нет ассемблера для {crate}", file=sys.stderr)
            raise SystemExit(2)
    print(f"цель {target}, процессор {a.cpu}")
    for crate, c in sorted(report["crates"].items()):
        mark = " (проверяется)" if crate in CHECKED else ""
        print(f"  {crate}{mark}: инструкций {c['instructions']}, FMA {c['fma']}"
              + (f" в {[f for f, _ in c['fma_functions']][:5]}" if c["fma"] else ""))
    if "objdump" in report:
        o = report["objdump"]
        print(f"  objdump {o['file']}: инструкций {o['instructions']}, функций с FMA {len(o['fma_functions'])}")
    if a.json:
        Path(a.json).write_text(json.dumps(report, ensure_ascii=False, indent=1), encoding="utf-8")
    if a.canary:
        found = any("mul_add_canary" in fn for _, fn, _ in report["violations"])
        print("контроль: явный mul_add " + ("найден" if found else "НЕ найден"))
        raise SystemExit(0 if found else 1)
    if a.contract:
        found = [fn for c, fn, _ in report["violations"]
                 if c == "core_spike" and "mul_add_canary" not in fn]
        print(f"контроль: неявное слияние при -fp-contract=fast "
              + (f"найдено в {len(found)} функциях core_spike" if found else "НЕ найдено"))
        raise SystemExit(0 if found else 1)
    if report["violations"]:
        print("НАЙДЕНЫ FMA:", report["violations"][:20])
        raise SystemExit(1)
    print("FMA нет")


if __name__ == "__main__":
    main()
