"""Проверка: в машинном коде ядра нет инструкций FMA (ADR-0002, правило 1).

Собирает `tay4-core` и пример `hashes` с `--emit=asm`, ищет в ассемблере
мнемоники FMA. Пример нужен потому, что обобщённые и встраиваемые функции ядра
попадают в машинный код только там, где их вызывают. Проверяются крейты
`tay4_core`, `hashes` и `libm`; у libm разрешены функции с явным вызовом fma
(`fma`, `fmaf`, `cbrt`): это точная операция IEEE 754, и ядро их не вызывает.
Ищется неявное слияние a·b + c.

Доказательна проверка только там, где FMA есть в наборе команд: x86_64 с
`--cpu native` на новом процессоре, aarch64. Положительный контроль
`--contract` собирает с `-fp-contract=fast` и требует найти слияние.

    python crates/core/scripts/check_fma.py [--target T] [--cpu native] [--contract]

Код 0 — FMA нет (или контроль сработал), 1 — нарушение, 2 — ошибка сборки.
"""
import argparse
import os
import re
import shutil
import subprocess
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
FMA = {
    "x86_64": re.compile(r"\bvf(?:n?m(?:add|sub)|maddsub|msubadd)\w*\b", re.I),
    "aarch64": re.compile(r"\bf(?:n?m(?:add|sub|ad|sb)|ml[as])\b", re.I),
    "wasm32": re.compile(r"relaxed_n?madd", re.I),
}
OURS = ("tay4_core", "hashes")
LIBM_ALLOWED = re.compile(r"4libm4math(?:4arch\w*?)?(?:3fma|4fmaf|4cbrt)")
LABEL = re.compile(r'^("?[^\s".][^\s"]*"?):\s*(?:#.*|//.*|;.*)?$')


def host():
    out = subprocess.run(["rustc", "-vV"], capture_output=True, text=True, check=True).stdout
    return re.search(r"host: (\S+)", out).group(1)


def build(target, cpu, contract):
    name = f"fma-{target}-{cpu}" + ("-contract" if contract else "")
    out = ROOT / "target" / name
    if out.exists():
        shutil.rmtree(out)      # только свой каталог: старые .s дали бы двойной счёт
    flags = ["--emit=asm,link", "-Csymbol-mangling-version=v0"]
    if cpu != "default":
        flags.append(f"-Ctarget-cpu={cpu}")
    if contract:
        flags.append("-Cllvm-args=-fp-contract=fast")
    linkable = target == host() or target.startswith("wasm32")
    if not linkable:
        # для чужой ОС нет компоновщика: программа не нужна, хватает ассемблера
        flags[0] = "--emit=asm,metadata,obj"
    env = {**os.environ, "RUSTFLAGS": " ".join(flags)}
    kind = ["--lib", "--example", "hashes"] if linkable else ["--lib"]
    cmd = ["cargo", "build", "--release", "-p", "tay4-core", *kind, "--target", target,
           "--target-dir", str(out)]
    r = subprocess.run(cmd, cwd=ROOT, env=env, capture_output=True, text=True, encoding="utf-8")
    if r.returncode:
        sys.stderr.write(r.stderr[-4000:])
        raise SystemExit(2)
    return out / target / "release"


def scan(path, rx):
    hits, total, fn = Counter(), 0, "?"
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        m = LABEL.match(line)
        if m:
            if not line.startswith((".L", "L", "$")):
                fn = m.group(1).strip('"')
            continue
        code = line.strip()
        if not line.startswith(("\t", " ")) or not code or code.startswith((".", "#", "//", ";")):
            continue
        total += 1
        if rx.search(code.split("#")[0].split("//")[0]):
            hits[fn] += 1
    return hits, total


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("--target", default=None)
    ap.add_argument("--cpu", default="default")
    ap.add_argument("--contract", action="store_true")
    a = ap.parse_args()
    target = a.target or host()
    rx = FMA[target.split("-")[0]]
    totals, found = Counter(), Counter()
    for s in sorted(build(target, a.cpu, a.contract).rglob("*.s")):
        crate = s.stem.split("-")[0].split(".")[0]
        if crate not in (*OURS, "libm"):
            continue
        hits, n = scan(s, rx)
        totals[crate] += n
        for fn, k in hits.items():
            if not (crate == "libm" and LIBM_ALLOWED.search(fn)):
                found[(crate, fn)] += k
    print(f"{target}, процессор {a.cpu}: инструкций {dict(totals)}")
    if not totals["tay4_core"] or not totals["libm"]:
        print("нет ассемблера ядра или libm")
        return 2
    ours = [k for k in found if k[0] in OURS]
    if a.contract:
        print(f"контроль: слияние найдено в {len(ours)} функциях" if ours else "контроль НЕ сработал")
        return 0 if ours else 1
    for (crate, fn), k in list(found.items())[:20]:
        print(f"FMA: {crate} {fn}: {k}")
    print("НАЙДЕНЫ FMA" if found else "FMA нет")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
