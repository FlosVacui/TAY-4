"""Запуск оболочки 2.4 для замеров (Windows; на CI — и Linux/macOS без снимков).

Что делает:
- с ключом --display2 ставит окно на второй монитор без активации
  (TAY4_DISPLAY2=1; без второго монитора оболочка выходит). Локально — с ключом,
  в CI — без него: у раннеров один экран;
- меряет время от запуска процесса до окна и до первого кадра с кривыми
  (страница пишет first-frame.json с временем эпохи);
- суммирует память дерева процессов (оболочка + WebView2/Chromium);
- проверяет, не стало ли окно активным (GetForegroundWindow до и после);
- по ключу --shot снимает окно оболочки или (--shot-full, CI) весь экран;
- ждёт отчёт страницы (bench.json, keys-*.json) или гасит дерево процессов.

Код возврата 1 (R-2.4-14), если хоть в одном запуске:
- ждали отчёт (--wait-report) и не дождались;
- без --wait-report нет первого кадра или кадр не пришёл (rAF, first-frame.json: raf=false);
- с --require-fps в отчёте нет строк кадров.

Пример:
  python launch.py --exe <путь к exe> --flags "bench=1&autoquit=1" --out <папка> --wait-report bench
  python launch.py --exe <exe> --runs 10 --out <папка>          # старт и память
"""

from __future__ import annotations

import argparse
import shlex
import json
import os
import statistics
import subprocess
import sys
import time
from pathlib import Path

import psutil

sys.stdout.reconfigure(encoding="utf-8")

IS_WIN = sys.platform == "win32"
if IS_WIN:
    import ctypes

    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(2)
    except Exception:  # noqa: BLE001
        ctypes.windll.user32.SetProcessDPIAware()


def foreground() -> tuple[int, str]:
    if not IS_WIN:
        return (0, "")
    u = ctypes.windll.user32
    h = u.GetForegroundWindow()
    buf = ctypes.create_unicode_buffer(256)
    u.GetWindowTextW(h, buf, 256)
    pid = ctypes.c_ulong()
    u.GetWindowThreadProcessId(h, ctypes.byref(pid))
    return (pid.value, buf.value)


def tree(p: psutil.Process) -> list[psutil.Process]:
    try:
        return [p, *p.children(recursive=True)]
    except psutil.Error:
        return [p]


def memory(p: psutil.Process) -> dict:
    ws = priv = 0
    names: dict[str, int] = {}
    for q in tree(p):
        try:
            mi = q.memory_info()
            ws += mi.rss
            priv += getattr(mi, "private", getattr(mi, "vms", 0)) if IS_WIN else mi.rss
            names[q.name()] = names.get(q.name(), 0) + 1
        except psutil.Error:
            pass
    return {"ws_mb": round(ws / 2**20, 1), "private_mb": round(priv / 2**20, 1), "processes": names}


def kill(p: psutil.Process) -> None:
    for q in reversed(tree(p)):
        try:
            q.kill()
        except psutil.Error:
            pass


def window_rect(pids: set[int]) -> tuple[int, int, int, int] | None:
    """Прямоугольник самого большого видимого окна верхнего уровня у процессов (Windows)."""
    if not IS_WIN:
        return None
    from ctypes import wintypes

    u = ctypes.windll.user32
    best: list = [None, 0]
    proc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

    def cb(h, _):
        pid = wintypes.DWORD()
        u.GetWindowThreadProcessId(h, ctypes.byref(pid))
        if pid.value in pids and u.IsWindowVisible(h):
            r = wintypes.RECT()
            u.GetWindowRect(h, ctypes.byref(r))
            area = (r.right - r.left) * (r.bottom - r.top)
            if area > best[1]:
                best[0], best[1] = (r.left, r.top, r.right, r.bottom), area
        return True

    u.EnumWindows(proc(cb), 0)
    return best[0]


def shot(path: Path, full: bool = False, rect: tuple[int, int, int, int] | None = None) -> None:
    from PIL import ImageGrab

    if full:
        # CI: весь экран раннера (на Linux — экран xvfb)
        img = ImageGrab.grab()
    elif rect is None:
        # окна нет — экран не снимаем (на нём может быть чужое)
        print("снимок пропущен: окно оболочки не найдено", file=sys.stderr)
        return
    else:
        # локально: только окно оболочки (прямоугольник окна по PID, R-2.4-11)
        img = ImageGrab.grab(bbox=rect, all_screens=True)
    path.parent.mkdir(parents=True, exist_ok=True)
    img.save(path)


def make_env(a: argparse.Namespace, out: Path, base: dict | None = None) -> dict:
    """Окружение оболочки. TAY4_DISPLAY2 — только с ключом --display2 (R-2.4-14)."""
    env = dict(os.environ if base is None else base)
    env.pop("TAY4_DISPLAY2", None)
    env["TAY4_FLAGS"] = a.flags
    env["TAY4_OUT"] = str(out)
    if a.display2:
        env["TAY4_DISPLAY2"] = "1"
    env["TAY4_BENCH"] = "1"  # служебные вызовы замеров есть только в этом режиме
    env.update(dict(kv.split("=", 1) for kv in a.env))
    return env


def run_once(a: argparse.Namespace, out: Path) -> dict:
    out.mkdir(parents=True, exist_ok=True)
    for f in out.glob("*.json"):
        f.unlink()
    env = make_env(a, out)
    fg0 = foreground()
    exe = str(Path(a.exe).resolve()) if Path(a.exe).exists() else a.exe
    cmd = [exe, *a.args, *shlex.split(a.extra)]
    t0 = time.time() * 1000
    proc = subprocess.Popen(cmd, env=env, cwd=a.cwd or None)
    p = psutil.Process(proc.pid)
    res: dict = {"cmd": cmd, "flags": a.flags}
    try:
        ff = out / "first-frame.json"
        deadline = time.time() + a.timeout
        while time.time() < deadline and not ff.exists() and proc.poll() is None:
            time.sleep(0.005)
        if ff.exists():
            time.sleep(0.05)
            f = json.loads(ff.read_text(encoding="utf-8"))
            if f.get("raf", True):
                res["first_frame_ms"] = round(f["epoch_ms"] - t0, 1)
            else:
                # кадр не показан (скрытое или закрытое окно): время в таблицы не берём
                res["first_frame_error"] = "кадр не пришёл (requestAnimationFrame)"
        ws = out / "window-shown.json"
        if ws.exists():
            res["window_shown_ms"] = round(json.loads(ws.read_text(encoding="utf-8"))["epoch_ms"] - t0, 1)
        fg1 = foreground()
        res["focus_stolen"] = fg1 != fg0 and fg1[0] in {q.pid for q in tree(p)}
        if a.shot:
            time.sleep(a.shot_delay)
            shot(Path(a.shot), a.shot_full, None if a.shot_full else window_rect({q.pid for q in tree(p)}))
            res["shot"] = a.shot
        if a.wait_report:
            rep = out / f"{a.wait_report}.json"
            while time.time() < deadline and not rep.exists() and proc.poll() is None:
                time.sleep(0.1)
            time.sleep(0.3)
            res["report"] = json.loads(rep.read_text(encoding="utf-8")) if rep.exists() else None
        else:
            time.sleep(a.settle)
            res["memory"] = memory(p)
        if proc.poll() is None:
            try:
                proc.wait(timeout=a.grace)
            except subprocess.TimeoutExpired:
                pass
    finally:
        if proc.poll() is None:
            kill(p)
        res["exit_code"] = proc.wait(timeout=10)
    return res


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", required=True)
    ap.add_argument("--args", nargs="*", default=[])
    ap.add_argument("--extra", default="", help="ещё ключи программе одной строкой: --extra=--no-sandbox")
    ap.add_argument("--cwd")
    ap.add_argument("--env", nargs="*", default=[], help="KEY=VALUE")
    ap.add_argument("--flags", default="")
    ap.add_argument("--out", required=True)
    ap.add_argument("--runs", type=int, default=1)
    ap.add_argument("--timeout", type=float, default=120)
    ap.add_argument("--settle", type=float, default=3.0, help="пауза перед замером памяти, с")
    ap.add_argument("--grace", type=float, default=0.5)
    ap.add_argument("--wait-report")
    ap.add_argument("--shot")
    ap.add_argument("--shot-delay", type=float, default=2.0)
    ap.add_argument("--shot-full", action="store_true", help="снимать весь экран (CI)")
    ap.add_argument("--json", help="куда записать сводку")
    ap.add_argument("--display2", action="store_true", help="окно на второй монитор (локально); в CI не ставить")
    ap.add_argument("--require-fps", action="store_true", help="ошибка, если в отчёте нет строк кадров")
    ap.add_argument("--affinity", help="логические ЦП через запятую: «слабый ПК» (дерево процессов наследует)")
    a = ap.parse_args()
    if a.affinity:
        psutil.Process().cpu_affinity([int(x) for x in a.affinity.split(",")])
    out = Path(a.out)
    runs = []
    for i in range(a.runs):
        r = run_once(a, out)
        runs.append(r)
        print(json.dumps({k: v for k, v in r.items() if k != "report"}, ensure_ascii=False))
        time.sleep(1.0)
    summary: dict = {"runs": runs}
    ff = [r["first_frame_ms"] for r in runs if "first_frame_ms" in r]
    if ff:
        summary["first_frame_ms_median"] = statistics.median(ff)
        summary["first_frame_ms_min"] = min(ff)
        summary["first_frame_ms_max"] = max(ff)
        print(f"первый кадр: медиана {statistics.median(ff):.0f} мс, мин {min(ff):.0f}, макс {max(ff):.0f} ({len(ff)} запусков)")
    if a.json:
        Path(a.json).parent.mkdir(parents=True, exist_ok=True)
        Path(a.json).write_text(json.dumps(summary, ensure_ascii=False, indent=1), encoding="utf-8")
    errors = check(a, runs)
    for e in errors:
        print(f"ОШИБКА: {e}", file=sys.stderr)
    return 1 if errors else 0


def check(a: argparse.Namespace, runs: list[dict]) -> list[str]:
    """Почему замер не годится для выводов (пусто — годится)."""
    errors: list[str] = []
    for i, r in enumerate(runs, 1):
        if a.wait_report:
            rep = r.get("report")
            if not rep:
                errors.append(f"запуск {i}: нет отчёта {a.wait_report}.json (код выхода {r.get('exit_code')})")
            elif a.require_fps and not rep.get("fps"):
                errors.append(f"запуск {i}: в отчёте нет строк кадров (fps)")
        elif "first_frame_ms" not in r:
            why = r.get("first_frame_error", "нет first-frame.json")
            errors.append(f"запуск {i}: {why} (код выхода {r.get('exit_code')})")
    return errors


if __name__ == "__main__":
    raise SystemExit(main())
