"""Сверка файлов варианта `tay4_control::files` с эталоном `tools/variant_v3.py`.

Один и тот же файл читают обе программы. Сравнивается всё: код и текст отказа,
формат, предупреждения, байты записи в v3, JSON CONTROL 2 и `.vrt`, потери,
примечания, причины «не помещается», биты каждого числа, нужна ли копия.
Проверяется и место отказа: путь JSON обязан вести туда, куда указывают строка
и позиция.

Наборы: 55 примеров, 118 порченых файлов, 34 с негодными снимками, 354 варианта `fixtures`, случайные варианты в трёх форматах,
случайные порчи байт, знаков и узлов JSON, враждебный ввод; `--local ПАПКА…` —
настоящие `.vrt` и JSON с этой машины (в репозитории их нет).

    cargo build --release --example variant_files
    python crates/control/scripts/files_check.py target/release/examples/variant_files
        [--random N] [--seed S] [--local ПАПКА…]

Код 0 — расхождений нет.
"""
import argparse
import copy
import json
import math
import random
import re
import struct
import subprocess
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path[:0] = [str(ROOT / "tools"), str(ROOT / "tools/tests")]

import variant_bad_cases as bad  # noqa: E402
import variant_v3 as v3  # noqa: E402

EXAMPLES = [(p.name, p.read_bytes().replace(b"\r\n", b"\n")) for p in sorted((ROOT / "schemas/examples").glob("*.json"))]
VALUES = ["", "", "0", "1", "-0", "00.50", "2.", ".5", "-.5", "1e-3", "12345678", "A", "B", "C", "D", "1E+3", "1e-324",
          "1.23456789e-5", "-.12345678901234", "1.7976931348e308", "4.9e-324", "0.1", "1e23", "9007199254740993",
          "2.225073858e-308", "-1e-005", "8.5e22"]
JUNK = [None, True, False, 0, 3, -1, 21, 22, 1.5, "", "W", "A", "1.5", "1e400", "\n", "я" * 17, [], {}, ["1"], {"type": 1},
        "*", " ", "N", 10**19, "\U0001f600", "\ud800", " 1 "]
RAW = ["-0", "1E+5", "1.50E+400", "9" * 40, "[1,2 , 3.0]", '{ "a":{},\r\n\t"b" : [ ] }', '"\\u0041\\/ я"', "null",
       '{"$serde_json::private::Number":"5"}', '{"$serde_json::private::RawValue":"5"}', '"} , ] \\" {"', '"\\ud83d\\ude00"',
       '{"":{"~/":[]}}']


# --- Наборы ----------------------------------------------------------------------------------------------------------

def skipped_cases():
    for case in json.loads((ROOT / "schemas/skipped-snapshots.json").read_text(encoding="utf-8")):
        yield "x.json", case["text"].encode()


def bad_cases():
    for c in bad.cases():
        yield c["file"], c["text"].encode("utf-8", "surrogatepass") if "text" in c else c["latin1"].encode("latin-1")


def number(rng):
    """Случайная запись числа до 16 знаков, иногда на границе f64."""
    if rng.random() < 0.4:
        return rng.choice(VALUES)
    text = repr(struct.unpack("<d", rng.randbytes(8))[0]) if rng.random() < 0.3 else f"{rng.uniform(-9, 9):.{rng.randrange(14)}f}"
    text = text if math.isfinite(float(text)) else "1"
    return text if len(text) <= 16 else text[:rng.randint(3, 16)].rstrip("-+e")


def variant(rng):
    """Случайный верный объект v3 с неизвестными полями и повторами записей; половина помещается в `.vrt`."""
    short = rng.random() < 0.5
    def record(c, selected):
        e = {"position": c, "type": rng.randint(1, v3.MAX_TYPE[c]), "selected": selected}
        e["params"] = [x if len(x := number(rng)) <= 8 or not short else x[:8].rstrip("-+eE") for _ in range(rng.choice([0, 1, 3, 5, 20]))]
        if e["type"] == 21 and not short and rng.random() < 0.8:
            e["formula"] = "".join(rng.choice('p+1/()*AB.5e"\\\n\t\x01\x7f\u2028я😀') for _ in range(rng.randrange(40)))
        if rng.random() < 0.05:
            e[rng.choice(["note", "цвет", "a/b~", "\n", "Type"])] = v3.Raw(rng.choice(RAW))
        return e
    records = [record(c, True) for c in v3.POSITIONS]
    records += [record(rng.choice(v3.POSITIONS), False) for _ in range(rng.choice([0, 1, 1, 5, 5, 80]))]
    if rng.random() < 0.5:
        rng.shuffle(records)
    doc = {"format": v3.FORMAT, "version": 3}
    if rng.random() < 0.5:
        doc["title"] = rng.choice(["Реле", "😀" * 200, "\u0085 \\ \" / \u2028", ""])
    if rng.random() < 0.5:
        doc["order"] = rng.choice("RN")
    if rng.random() < 0.5:
        doc["randomSeed"] = rng.choice([0, 1, 2**32 - 1, rng.randrange(2**32)])
    if rng.random() < 0.5:
        doc["letters"] = {c: "" if rng.random() < 0.2 else x if (x := number(rng)) not in "ABCD" else "7"
                          for c in rng.sample("ABCD", rng.randint(1, 4))}
    doc["elements"] = records
    if rng.random() < 0.3:
        doc["study"] = v3.Raw(rng.choice(RAW))
    return doc


def with_formats(doc):
    """Тот же вариант в трёх форматах, если помещается."""
    yield "x.json", v3.dumps(doc).encode()
    try:
        yield "x.json", v3.to_c2(doc).data
        yield "x.vrt", v3.to_vrt(doc).data
    except (v3.DoesNotFit, v3.VariantError):
        pass


def to_old(rng, name, data):
    """Те же данные, как их мог записать Delphi или блокнот."""
    if name == "x.vrt":
        end = rng.choice([b"\r\n", b"\n", b"\r", b"\r\n\r\n", b"\n \t\n"])
        lines = data.split(b"\r\n")[:-1]
        if rng.random() < 0.3:
            lines[rng.randrange(len(lines))] += rng.choice([b" ", b"   \x98", b" tail", b" " * 200 + b"x", b"\x1a"])
        if rng.random() < 0.3:
            i = rng.randrange(len(lines))
            lines[i] = b"*" + lines[i][1:]
        if rng.random() < 0.3:
            lines = [s.rstrip() if len(s.rstrip()) > 3 else s for s in lines]
        if rng.random() < 0.2:
            lines.insert(rng.randrange(len(lines) + 1), b" " * rng.choice([1, 254, 255, 300]) + rng.choice([b"", b"\x1a", b"note"]))
        out = v3.codecs.BOM_UTF8 * (rng.random() < 0.2) + end.join(lines) + rng.choice([b"", end, end + b"\x1a"])
        return out[:-rng.randrange(1, 200)] if rng.random() < 0.2 else out                       # обрыв последней строки
    if rng.random() < 0.3:
        return v3.codecs.BOM_UTF8 + data.replace(b"[]", b"[\n      ]").replace(b"\n", b"\r\n")
    return data


def spoil_bytes(rng, data):
    data = bytearray(data)
    for _ in range(rng.randint(1, 4)):
        i = rng.randrange(len(data) + 1)
        action = rng.randrange(7)
        if action == 0:
            data[i:i + 1] = bytes([rng.randrange(256)])
        elif action == 1:
            data[i:i + rng.choice([1, 2, 8, 100])] = b""
        elif action == 2:
            data[i:i] = rng.choice([b'"', b"{", b"}", b"[", b"]", b",", b":", b"\\", b"\\u0041", b"\\ud800", b" ", b"\n", b"\r", b"*",
                                    b"0", b"-", b"e5", b"null", b"\xef\xbb\xbf", b"\xd1", b"\0", b"[" * 33, b'"a":1,"a":2,'])
        elif action == 3:
            j = rng.randrange(len(data) + 1)
            data[i:i] = data[j:j + rng.choice([4, 30, 170, 400])]
        elif action == 4:
            data[i:i + 1] = data[i:i + 1].swapcase()
        elif marks := [k for k, b in enumerate(data) if b in b'{}[]",:*']:
            data[rng.choice(marks)] = rng.choice(b'{}[]",:* ')                      # один знак разметки вместо другого
    return bytes(data)


def spoil_node(rng, doc):
    """Заменить, удалить или повторить случайный узел JSON."""
    node = doc
    while True:
        keys = list(node) if isinstance(node, dict) else list(range(len(node)))
        if not keys:
            return
        k = rng.choice(keys)
        if isinstance(node[k], (dict, list)) and rng.random() < 0.8:
            node = node[k]
            continue
        action = rng.randrange(4)
        if action == 0:
            node[k] = copy.deepcopy(rng.choice(JUNK))
        elif action == 1:
            del node[k]
        elif isinstance(node, list):
            node.append(copy.deepcopy(node[k]))
        elif action == 2:
            node[rng.choice(["x", "formula", "order", "selected", "sel", "params", "letters", "randomSeed", "title", "type"])] = \
                copy.deepcopy(rng.choice(JUNK))
        else:
            node[k] = copy.deepcopy(node[rng.choice(keys)])
        return


def fixtures():
    """354 варианта эталонов 1.4 во всех форматах."""
    for item in json.loads((ROOT / "fixtures/variants.json").read_text(encoding="utf-8"))["variants"]:
        doc = v3.default_variant()
        for e in doc["elements"]:
            if src := item["elements"].get(e["position"]):
                e.update(type=src["type"], params=src["params"])
                if src["type"] == v3.FORMULA_TYPE:
                    e["formula"] = src["formula"]
        doc.update(title=item["title"], order=item["order"], letters=item["letters"])
        yield from with_formats(v3.check_v3(doc)[0])


def random_files(rng, count):
    texts = EXAMPLES + list(bad_cases())
    made = 0
    while made < count:
        kind = rng.randrange(4)
        if kind == 0:
            batch = [(n, to_old(rng, n, d)) for n, d in with_formats(variant(rng))]
        elif kind == 1:
            batch = [(n, spoil_bytes(rng, d)) for n, d in with_formats(variant(rng))]
        elif kind == 2:
            name, data = rng.choice(texts)
            batch = [(rng.choice([name, name, "x.vrt", "x", "X.JSON"]), spoil_bytes(rng, data))]
        else:
            doc = json.loads(rng.choice(EXAMPLES)[1])
            doc = json.loads(v3.to_c2(doc).data) if rng.random() < 0.4 else doc
            for _ in range(rng.choice([1, 1, 2, 3])):
                spoil_node(rng, doc)
            batch = [("x.json", json.dumps(doc, ensure_ascii=rng.random() < 0.5, indent=rng.choice([None, 1]))
                      .encode("utf-8", "surrogatepass"))]
        yield from batch
        made += len(batch)


def hostile():
    good = v3.dumps_v3(bad.base()).decode().rstrip()[:-2]
    c2 = v3.to_c2(bad.base()).data.decode().rstrip()[:-2]
    limit = v3.MAX_FILE
    yield "x.json", b"[" * 1_000_000
    yield "x.json", b'{"a":' * 500_000
    yield "x.json", b"]" * 40 + b"[" * 60
    yield "x.json", b'{"x": "' + b'\\"[' * 1_000_000 + b'"}'
    yield "x.json", b" " * limit
    yield "x.json", b" " * (limit + 1)
    yield "x.vrt", b"\n" * limit
    yield "x.vrt", b"x" * limit
    yield "x.vrt", bytes(range(256)) * 100
    yield "x.vrt", b""
    for b in range(256):
        yield "x.vrt", bytes([42, b, 32, 49])                                       # каждый знак cp1251
    yield "", b""
    # запуск 52708408101, зерно 2: байты метки UTF-8 посреди `.vrt` — три знака cp1251
    yield "x", b"\r\xef\xbb\xbf\n \xef\xbb\xbf\n  \r\n\t\r\n\n\t\r\n"
    yield "x.json", (good + ', "x": ' + "[" * 31 + "]" * 31 + "}").encode()
    yield "x.json", (good + ', "x": ' + "[" * 32 + "]" * 32 + "}").encode()
    yield "x.json", (good + ', "x": [' + "1," * 2_000_000 + "1]}").encode()
    yield "x.json", (good + ', "x": ' + "[" * 29 + "[],[[1]]," * 400_000 + "1" + "]" * 29 + "}").encode()
    yield "x.json", (good + ', "x": {' + ",".join(f'"{i:x}":1' for i in range(300_000)) + "}}").encode()
    yield "x.json", (c2 + "," + ",".join(f'"{i:x}":1' for i in range(100_000)) + "}").encode()
    yield "x.json", (good + ', "x": "' + "\\u0041" * 600_000 + '"}').encode()
    for size in (v3.MAX_UNKNOWN - 11, v3.MAX_UNKNOWN - 10, v3.MAX_UNKNOWN - 9, v3.MAX_UNKNOWN - 8):
        yield "x.json", (good + ', "x": "' + "я" * ((size - 2) // 2) + "x" * (size % 2) + '"}').encode()
    for size in (v3.MAX_UNKNOWN - 18, v3.MAX_UNKNOWN - 17, v3.MAX_UNKNOWN - 16, v3.MAX_UNKNOWN - 15, v3.MAX_UNKNOWN - 14):
        yield "x.json", good.replace('"type": 3', '"x": "' + "y" * (size - 2) + '", "type": 3').encode() + b"}"
    for old, new in (('"version": 3', f'"version": {"9" * 100_000}'), ('"version": 3', f'"version": -{"9" * 100_000}'),
                     ('"version": 3', '"version": -0'), ('"type": 3', '"type": -0'), ('"type": 3', '"type": 3e0'),
                     ('"type": 3', '"type": 100000000000000000003'), ('"version": 3', '"version": 3, "randomSeed": -0')):
        yield "x.json", good.replace(old, new).encode() + b"}"
    for v in ("-0", "-5", "0", "1", "2", "1.0"):
        yield "x.json", c2.replace('"version": 1', f'"version": {v}').encode() + b"}"
    doc = bad.base()
    doc["title"] = "\U0001f600" * 200
    doc["elements"][0].update(type=21, params=["-1.2345678901234"] * 20, formula="\x01" * 400)
    doc["elements"] += [{**doc["elements"][0], "selected": False}] * 491
    doc["x"] = "я" * (v3.MAX_UNKNOWN // 2 - 20)
    yield "x.json", v3.dumps(doc).encode()
    doc["elements"].append("x")
    yield "x.json", v3.dumps(doc).encode()
    lines = bad.base_vrt() + [" W 1" + "1".ljust(160)] * 491
    yield "x.vrt", "\r\n".join(lines).encode()
    yield "x.vrt", "\r\n".join(lines + ["x"]).encode()
    yield "x.json", (good + ', "x": "\\ud800", "x": 1}').encode()
    yield "x.json", (good + ', "x": {"a": 1, "a": ["\\udc00"], "a": 1}}').encode()
    for value in RAW:
        yield "x.json", (good.replace('"type": 3', f'"note": {value}, "type": 3') + f', "study" :\n {value} }}').encode()


# --- Сравнение -------------------------------------------------------------------------------------------------------

def bits(doc):
    def one(t):
        return t if t in tuple("ABCD") else struct.pack(">d", float(t or "0") + 0.0).hex()
    return [one(p) for e in doc["elements"] for p in e["params"]] + [one(doc.get("letters", {}).get(c, "")) for c in "ABCD"]


def reference(name, data):
    try:
        got = v3.read_bytes(data, name)
    except v3.VariantError as err:
        return {"code": err.code, "reason": err.reason, "backup": bool(data)}

    def export(e):
        return {"data": e.data.decode(), "losses": e.losses, "notes": e.notes}
    try:
        vrt, fits = export(v3.to_vrt(got.doc)), True
    except v3.DoesNotFit as err:
        vrt, fits = {"reasons": err.reasons}, False
    beside = not fits if got.source == "vrt" else name.lower().endswith(".vrt")
    return {"source": got.source, "warnings": got.warnings, "v3": v3.dumps_v3(got.doc).decode(), "c2": export(v3.to_c2(got.doc)),
            "vrt": vrt, "bits": bits(got.doc), "partial": got.partial,
            "backup": [bool(data) and (got.source != t or got.partial) for t in ("v3", "c2", "vrt")], "beside": beside}


def is_json(name, data):
    """Файл читается как JSON, а не как `.vrt`: `variant-v3.md`, раздел 7."""
    return name.lower().endswith(".json") or data.removeprefix(v3.codecs.BOM_UTF8).lstrip(b" \t\r\n").startswith(b"{")


def offset_of(data, line, column, encoding):
    """Байт по строке и позиции; None — такого места нет. Позиция — в знаках: у JSON это знаки UTF-8,
    у `.vrt` — cp1251, где знак равен байту, даже если байты похожи на UTF-8."""
    data = data.removeprefix(v3.codecs.BOM_UTF8)
    lines = re.split(b"(\r\n|\r|\n)", data)
    if 2 * (line - 1) >= len(lines):
        return None
    before = b"".join(lines[:2 * (line - 1)])
    chars = lines[2 * (line - 1)].decode(encoding, "replace")
    if column > len(chars) + 1:
        return None
    return len(before) + len(chars[:column - 1].encode(encoding))


def place_error(name, data, got):
    """Место отказа: есть в файле, а путь ведёт к тому же значению."""
    place = got["place"]
    if place is None:
        return None if got["code"] in ("too_large", "no_records", "not_selected") else "нет места"
    line, column, path = place
    if not is_json(name, data):
        # latin-1 вместо cp1251: важно только, что знак — один байт
        return "места нет в файле" if offset_of(data, line, column, "latin-1") is None else None
    try:
        data.decode("utf-8")
    except UnicodeDecodeError:
        return None if got["code"] == "not_json" or line <= data.count(b"\r") + data.count(b"\n") + 1 \
            else "места нет в файле"
    at = offset_of(data, line, column, "utf-8")
    if at is None:
        return "места нет в файле"
    if not path or got["code"] == "duplicate_key" or "…" in path or "\ufffd" in path:
        return None
    text = data.removeprefix(v3.codecs.BOM_UTF8).decode("utf-8")
    at = len(text.encode()[:at].decode())
    start, end = v3.WS.match(text).end(), None
    for step in path[1:].split("/"):
        step = step.replace("~1", "/").replace("~0", "~")
        is_object = text[start] == "{"
        for i, (key, a, b) in enumerate(v3._raw_items(text, start)):
            if key == step if is_object else i == int(step):
                start, end = a, b
                break
        else:
            return None if at == start else "поля нет, а место — не начало объекта"
    return None if at == start else f"путь {path} ведёт на знак {start}, место — {at}"


def compare(binary, files, title):
    """Сверка набора. Возвращает (коды, расхождения)."""
    codes, wrong = Counter(), []
    for start in range(0, len(files), 2000):
        part = files[start:start + 2000]
        packed = b"".join(struct.pack("<II", len(n.encode()), len(d)) + n.encode() + d for n, d in part)
        out = subprocess.run([binary], input=packed, stdout=subprocess.PIPE, check=True).stdout.split(b"\n")
        assert len(out) == len(part) + 1, "ответов не столько, сколько файлов"
        for (name, data), line in zip(part, out):
            got, want = json.loads(line), reference(name, data)
            codes[got.get("code", got.get("source"))] += 1
            why = place_error(name, data, got) if "code" in got else None
            got.pop("place", None)
            if got != want:
                keys = [k for k in {**want, **got} if want.get(k) != got.get(k)]
                why = "; ".join(f"{k}: эталон {str(want.get(k))[:200]!r}, ядро {str(got.get(k))[:200]!r}" for k in keys)
            if why:
                wrong.append((name, data, why))
    accepted = sum(codes[k] for k in ("v3", "c2", "vrt"))
    print(f"{title}: файлов {len(files)}, прочитано {accepted}, кодов отказа {len(codes) - sum(k in codes for k in ('v3', 'c2', 'vrt'))}, "
          f"расхождений {len(wrong)}")
    for name, data, why in wrong[:5]:
        print(f"  {name} {data[:300]!r}\n    {why}")
    return codes, wrong


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("binary")
    ap.add_argument("--random", type=int, default=20000)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--local", nargs="*", default=[])
    a = ap.parse_args()
    binary = Path(a.binary).resolve()
    binary = binary if binary.exists() else binary.with_suffix(".exe")
    sets = [("примеры", EXAMPLES), ("порченые", list(bad_cases())), ("негодные снимки", list(skipped_cases())), ("враждебные", list(hostile())), ("fixtures", list(fixtures())),
            (f"случайные, зерно {a.seed}", list(random_files(random.Random(a.seed), a.random)))]
    local = [p for d in a.local for p in Path(d).rglob("*") if p.suffix.lower() in (".vrt", ".json") and p.is_file()]
    if a.local:
        sets.append(("файлы этой машины", [(p.name, p.read_bytes()) for p in local if p.stat().st_size < 2**23]))
    total, failed = Counter(), 0
    for title, files in sets:
        codes, wrong = compare(binary, files, title)
        total += codes
        failed += len(wrong)
    print("коды:", ", ".join(f"{k} {n}" for k, n in total.most_common()))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
