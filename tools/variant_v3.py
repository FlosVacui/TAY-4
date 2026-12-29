"""Эталонный преобразователь файлов варианта ТАУ-4: CONTROL (подэтап 4.2).

Описание формата — docs/architecture/variant-v3.md, схема — schemas/variant-v3.schema.json. Старые форматы читаются
по правилам М-V-008…М-V-012 (docs/math/k_input_vrt.md). Внешних пакетов не нужно.

  python tools/variant_v3.py check ФАЙЛ…                     проверить файлы (v3, JSON CONTROL 2, .vrt)
  python tools/variant_v3.py convert ОТКУДА КУДА [--to v3|c2|vrt] [--force]
                                                             преобразовать; без --to: .vrt — по расширению, иначе v3

Код возврата: 0 — готово; 1 — ошибка в аргументах или при записи; 2 — файл не читается или испорчен;
3 — вариант не помещается в .vrt.

Из кода: read_bytes(данные, имя) → Loaded(doc, warnings, source); dumps_v3(doc), to_c2(doc), to_vrt(doc) → Export.
doc — словарь формата v3. Значения неизвестных полей в нём — Raw: кусок файла, который пишется обратно дословно.

convert --force сначала копирует заменяемый файл в первое свободное имя <файл>.bak, .bak2…, если он другого формата, не
читается или прочитан не весь.
"""
import argparse
import codecs
import errno
import hashlib
import json
import math
import os
import re
import secrets
import stat
import sys
import time
from collections import Counter
from dataclasses import dataclass, field
from pathlib import Path

FORMAT = 'TAU-4 CONTROL variant'
VERSION = 3
FORMAT_C2 = 'CONTROL 2 variant'
VERSION_C2 = 1

POSITIONS = 'WRHGNfgvz'
LETTERS = 'ABCD'
FORMULA_TYPE = 21
MAX_TYPE = {**dict.fromkeys('WRHG', 21), 'N': 12, **dict.fromkeys('fgvz', 10)}
MAX_TYPE_11 = {**dict.fromkeys('WRHG', 12), 'N': 7, **dict.fromkeys('fgvz', 5)}      # ТАУ-3, CONTROL 1.1
MAX_RECORDS, MAX_RECORDS_11 = 500, 75
MAX_PARAMS = 20
MAX_VALUE, MAX_VALUE_VRT = 16, 8
MAX_FORMULA = 400
MAX_TITLE = 200
MAX_SEED = 2**32 - 1
MAX_FILE = 4 * 1024 * 1024
MAX_UNKNOWN = 256 * 1024                                                # при записи — вместе со снимками
MAX_SNAPSHOTS = 19
MAX_SNAPSHOT_TEXT = 64
MAX_DEPTH = 32
MAX_NAMES = 20                                                          # имён полей в одном предупреждении

TOP_KEYS = ('format', 'version', 'title', 'order', 'randomSeed', 'letters', 'elements', 'snapshots')
SNAPSHOT_KEYS = ('slot', 'family', 'order', 'randomSeed', 'letters', 'params', 'resume', 'elements')
RANGE_KEYS = ('from', 'to', 'step')
ELEMENT_KEYS = ('position', 'type', 'selected', 'params', 'formula')

BLANK = ''.join(map(chr, range(33)))                                   # пробельные знаки Delphi: код ≤ 32
NUMBER = re.compile(r'-?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?')
INTEGER = re.compile(r'-?[0-9]+')
CONTROL_CHARS = re.compile('[\x00-\x1f\x7f]')
RUSSIAN = re.compile('[А-Яа-яЁё]')
JSON_STRING = re.compile(r'"(?:[^"\\]|\\.)*"', re.S)
CP1251 = ''.join('\x98' if b == 0x98 else bytes([b]).decode('cp1251') for b in range(256))      # таблица Windows


class VariantError(Exception):
    """Файл отвергнут. code — постоянный код причины, reason — русский текст (для MSG-004 и MSG-027)."""

    def __init__(self, code, reason):
        super().__init__(reason)
        self.code, self.reason = code, reason


class DoesNotFit(Exception):
    """Вариант не помещается в .vrt; reasons — все причины сразу."""

    def __init__(self, reasons):
        super().__init__('; '.join(reasons))
        self.reasons = reasons


@dataclass(frozen=True)
class Num:
    """Число JSON, как оно записано в файле."""
    token: str


@dataclass(frozen=True)
class Raw:
    """Значение неизвестного поля: его текст в файле, байт в байт."""
    text: str


@dataclass
class Loaded:
    doc: dict
    warnings: list = field(default_factory=list)
    source: str = 'v3'                                                  # 'v3', 'c2' или 'vrt'
    partial: bool = False                                               # прочитано не всё: перед записью нужна копия


@dataclass
class Export:
    data: bytes
    losses: list = field(default_factory=list)                          # что в этом формате не хранится
    notes: list = field(default_factory=list)                           # что не прочтёт CONTROL 1.1


# --- Общее -----------------------------------------------------------------------------------------------------------

def quote(s, limit=32):
    """Кусок файла для сообщения: без управляющих знаков и не длиннее limit."""
    s = CONTROL_CHARS.sub('\N{REPLACEMENT CHARACTER}', str(s))
    return s if len(s) <= limit else s[:limit] + '…'


def russian_hint(s):
    """Подсказка к отказу: латинскую букву часто набирают русской, на вид они одинаковы."""
    found = RUSSIAN.search(s)
    return f'; похоже на русскую «{found.group()}», нужна латинская' if found else ''


def names(fields):
    """Первые имена полей (пары «начало, имя») и сколько их ещё: полей бывают сотни тысяч."""
    fields = list(fields)
    more = f' и ещё {len(fields) - MAX_NAMES}' if len(fields) > MAX_NAMES else ''
    return ', '.join(start + quote(k) for start, k in fields[:MAX_NAMES]) + more


def is_number(s):
    """Число по М-V-001 с конечным f64."""
    return NUMBER.fullmatch(s) is not None and math.isfinite(float(s))


def is_value(s):
    """Значение параметра: пусто, буква A–D или число."""
    return s == '' or (len(s) == 1 and s in LETTERS) or is_number(s)


def as_int(v):
    """Целое число JSON без дробной части и порядка, иначе None. Длинная запись заменяется числом вне любых пределов."""
    if isinstance(v, bool):
        return None
    if isinstance(v, int):
        return v
    if isinstance(v, Num) and INTEGER.fullmatch(v.token):
        return int(v.token) if len(v.token) <= 18 else (-10**18 if v.token[0] == '-' else 10**18)
    return None


def int_text(v):
    return quote(v.token if isinstance(v, Num) else v)


def rec_error(code, n, text):
    return VariantError(code, f'запись {n}: {text}')


def trimmed(params):
    """Параметры до последнего непустого."""
    last = max((k for k, p in enumerate(params, 1) if p != ''), default=0)
    return list(params[:last])


def default_variant():
    """Вариант по умолчанию (FR-SCH-008): девять звеньев типа 1, у H и f первый параметр 1."""
    return {'format': FORMAT, 'version': VERSION,
            'elements': [{'position': c, 'type': 1, 'selected': True, 'params': ['1'] if c in 'Hf' else []}
                         for c in POSITIONS]}


# --- JSON ------------------------------------------------------------------------------------------------------------

def _depth(text):
    """Наибольшая вложенность скобок вне строк."""
    depth = deepest = 0
    for m in re.finditer(r'"(?:[^"\\]|\\.)*"?|[\[{]|[\]}]', text, re.S):
        c = m.group()[0]
        if c in '[{':
            depth += 1
            deepest = max(deepest, depth)
        elif c in ']}':
            depth -= 1
    return deepest


WS = re.compile(r'[ \t\n\r]*')


def _constant(name):
    raise ValueError(name)


SCANNER = json.JSONDecoder(parse_int=Num, parse_float=Num, parse_constant=_constant)


def _first_repeat(text):
    """Первый по тексту повтор ключа. text — верный JSON."""
    stack = []
    for m in re.finditer(r'"(?:[^"\\]|\\.)*"([ \t\n\r]*:)?|[\[{]|[\]}]', text, re.S):
        c = m.group()[0]
        if c in '[{':
            stack.append(set())
        elif c in ']}':
            stack.pop()
        elif m.group(1):
            key = json.loads(m.group()[:-len(m.group(1))])
            if key in stack[-1]:
                return key
            stack[-1].add(key)
    return None


def _raw_items(text, i):
    """Члены объекта или массива, который начинается в text[i]: (ключ или None, начало, конец значения)."""
    is_object = text[i] == '{'
    i = WS.match(text, i + 1).end()
    while text[i] not in '}]':
        key = None
        if is_object:
            key, i = json.decoder.scanstring(text, i + 1)
            i = WS.match(text, WS.match(text, i).end() + 1).end()           # двоеточие и пробелы вокруг него
        end = SCANNER.raw_decode(text, i)[1]
        yield key, i, end
        i = WS.match(text, end).end()
        if text[i] == ',':
            i = WS.match(text, i + 1).end()


def _keep_raw(text, root, start=None, known=None):
    """Неизвестные поля корня, снимков и записей заменяет на Raw. text — верный JSON без повторов ключей."""
    if start is None:
        start, known = WS.match(text).end(), TOP_KEYS
    for key, i, end in _raw_items(text, start):
        if key not in known:
            root[key] = Raw(text[i:end])
        elif key == 'snapshots' and isinstance(root[key], list):
            for own, (_, a, _) in zip(root[key], _raw_items(text, i), strict=True):
                if isinstance(own, dict):
                    _keep_raw(text, own, a, SNAPSHOT_KEYS)
        elif key == 'elements' and isinstance(root[key], list):
            for rec, (_, a, _) in zip(root[key], _raw_items(text, i), strict=True):
                if isinstance(rec, dict) and _split(rec, ELEMENT_KEYS):
                    rec.update((k, Raw(text[b:c])) for k, b, c in _raw_items(text, a) if k not in ELEMENT_KEYS)


def parse_json(data):
    """Байты → (текст, корневой объект). Повтор ключа, NaN, Infinity и одиночные суррогаты не принимаются."""
    repeated = False

    def pairs(items):
        nonlocal repeated
        obj = dict(items)
        repeated |= len(obj) != len(items)
        return obj

    try:
        text = data.removeprefix(codecs.BOM_UTF8).decode('utf-8')
    except UnicodeDecodeError:
        raise VariantError('not_json', 'не JSON') from None
    if _depth(text) > MAX_DEPTH:
        raise VariantError('too_deep', f'вложенность больше {MAX_DEPTH}')
    try:
        root = json.loads(text, object_pairs_hook=pairs, parse_int=Num, parse_float=Num, parse_constant=_constant)
        if re.search(r'\\u[dD][89a-fA-F]', text):
            for m in JSON_STRING.finditer(text):                        # по тексту: повтор ключа прячет значение в root
                json.loads(m.group()).encode('utf-8')                   # одиночный суррогат не кодируется
    except ValueError:                                                  # JSONDecodeError и UnicodeEncodeError — тоже
        raise VariantError('not_json', 'не JSON') from None
    if not isinstance(root, dict):
        raise VariantError('not_json', 'не JSON')
    if repeated:
        raise VariantError('duplicate_key', f'повтор ключа «{quote(_first_repeat(text))}»')
    return text, root


def dumps(value):
    """Запись JSON: отступ 2, «: », пустые [] и {}, без \\u для печатных знаков, LF в конце.

    Совпадает с json.dumps(indent=2, ensure_ascii=False); Raw пишется дословно."""
    out = []

    def put(v, pad):
        if isinstance(v, str):
            out.append(json.dumps(v, ensure_ascii=False))
        elif isinstance(v, Raw):
            out.append(v.text)
        elif v is None or isinstance(v, (bool, int)):
            out.append(json.dumps(v))
        elif isinstance(v, (dict, list)):
            opening, closing = '{}' if isinstance(v, dict) else '[]'
            if not v:
                out.append(opening + closing)
                return
            inner = pad + '  '
            sep = opening + '\n'
            for item in v.items() if isinstance(v, dict) else v:
                out.append(sep + inner)
                sep = ',\n'
                if isinstance(v, dict):
                    out.append(json.dumps(item[0], ensure_ascii=False) + ': ')
                    item = item[1]
                put(item, inner)
            out.append('\n' + pad + closing)
        else:
            raise TypeError(f'в варианте недопустимо значение типа {type(v).__name__}')

    put(value, '')
    return ''.join(out) + '\n'


# --- Формат v3 -------------------------------------------------------------------------------------------------------

def _check_position(n, name):
    if not isinstance(name, str) or len(name) != 1:
        raise rec_error('record_bad_name', n, f"имя '{quote(name) if isinstance(name, str) else ''}'")
    if name not in POSITIONS:
        raise rec_error('record_bad_letter', n, f"буква '{quote(name)}' не из {POSITIONS}{russian_hint(name)}")


def _check_type(n, name, typ, shown):
    if not 1 <= typ <= MAX_TYPE[name]:
        raise rec_error('record_type_range', n, f'тип {shown} вне 1..{MAX_TYPE[name]} для {name}')


def _check_params(n, params, trim=False):
    """Проверенный список значений. trim — старый формат: пробелы по краям значения допустимы и обрезаются."""
    if not isinstance(params, list) or not all(isinstance(p, str) for p in params):
        raise rec_error('record_params_not_strings', n, 'params не массив строк')
    if len(params) > MAX_PARAMS:
        raise rec_error('record_too_many_params', n, f'больше {MAX_PARAMS} параметров')
    out = []
    for k, p in enumerate(params, 1):
        if len(p) > MAX_VALUE:
            raise rec_error('record_param_long', n, f'параметр {k} длиннее {MAX_VALUE} знаков')
        p = p.strip(BLANK) if trim else p
        if not is_value(p):
            raise rec_error('record_param_not_number', n, f'параметр {k} не число{russian_hint(p)}')
        out.append(p)
    return trimmed(out)


def _check_formula(n, formula):
    if not isinstance(formula, str):
        raise rec_error('record_formula_not_string', n, 'формула не строка')
    if len(formula) > MAX_FORMULA:
        raise rec_error('record_formula_long', n, f'формула длиннее {MAX_FORMULA} знаков')
    return formula


def _check_elements(elements, many_is_error):
    """Общие проверки списка: выбор по каждой позиции."""
    for c in POSITIONS:
        count = sum(e['position'] == c and e['selected'] for e in elements)
        if count == 0:
            raise VariantError('not_selected', f'не выбрано звено {c}')
        if count > 1 and many_is_error:
            raise VariantError('many_selected', f'выбрано несколько звеньев {c}')


def _duplicate_warnings(elements):
    pairs = Counter((e['position'], e['type']) for e in elements)
    return [f'{c}: тип {t} записан {k} раза; действует выбранная запись, а если её нет — первая'
            for (c, t), k in pairs.items() if k > 1]


def _split(obj, known):
    return {k: v for k, v in obj.items() if k not in known}


def check_v3(root):
    """Проверка объекта v3. Возвращает (doc в каноническом виде, предупреждения)."""
    if root.get('format') != FORMAT:
        raise VariantError('not_variant', 'не вариант CONTROL 2 и не вариант ТАУ-4')
    version = as_int(root.get('version'))
    if version is None:
        raise VariantError('version_not_integer', 'version не целое')
    if version > VERSION:
        raise VariantError('version_newer', f"версия {int_text(root['version'])} новее программы")
    if version < VERSION:
        raise VariantError('version_unsupported', f"версия {int_text(root['version'])} не поддерживается")
    doc = {'format': FORMAT, 'version': VERSION}

    if 'title' in root:
        title = root['title']
        if not isinstance(title, str) or len(title) > MAX_TITLE or CONTROL_CHARS.search(title):
            raise VariantError('bad_title', f'title не строка до {MAX_TITLE} знаков')
        if title:
            doc['title'] = title
    _check_system(root, doc, unknown := [('', k) for k in _split(root, TOP_KEYS)])
    warnings = _duplicate_warnings(doc['elements'])
    if _unknown_size(doc := {**doc, **_split(root, TOP_KEYS)}, TOP_KEYS) > MAX_UNKNOWN:
        raise VariantError('unknown_too_large', f'неизвестные поля больше {MAX_UNKNOWN // 1024} КиБ')
    if 'snapshots' in root:
        snapshots = _read_snapshots(root['snapshots'], unknown, warnings)
        if snapshots:
            doc = {**{k: doc[k] for k in TOP_KEYS if k in doc}, 'snapshots': snapshots, **_split(doc, TOP_KEYS)}
    if unknown:
        warnings.append('неизвестные поля сохранены без изменений: ' + names(unknown))
    return doc, warnings


def _check_system(root, doc, unknown):
    """Порядок, зерно, буквы и записи: они есть у корня и у снимка. Проверенное кладёт в doc."""
    if 'order' in root:
        if root['order'] not in ('R', 'N'):
            raise VariantError('bad_order', 'order не "R" и не "N"')
        doc['order'] = root['order']
    if 'randomSeed' in root:
        seed = as_int(root['randomSeed'])
        if seed is None or not 0 <= seed <= MAX_SEED:
            raise VariantError('bad_random_seed', f'randomSeed не целое 0..{MAX_SEED}')
        doc['randomSeed'] = seed
    if 'letters' in root:
        letters = root['letters']
        if not isinstance(letters, dict):
            raise VariantError('bad_letters', 'letters не объект')
        for c, v in letters.items():
            if c not in tuple(LETTERS):
                raise VariantError('unknown_letter', f"буква '{quote(c)}' не из {LETTERS}{russian_hint(c)}")
            if not isinstance(v, str) or len(v) > MAX_VALUE or not (v == '' or is_number(v)):
                raise VariantError('bad_letter_value', f'значение {c} не число до {MAX_VALUE} знаков')
        letters = {c: letters[c] for c in LETTERS if letters.get(c)}
        if letters:
            doc['letters'] = letters

    records = root.get('elements')
    if not isinstance(records, list) or not records:
        raise VariantError('no_records', 'нет записей')
    doc['elements'] = elements = []
    for n, rec in enumerate(records, 1):
        if n > MAX_RECORDS:
            raise rec_error('too_many_records', n, f'больше {MAX_RECORDS} записей')
        if not isinstance(rec, dict):
            raise rec_error('record_not_object', n, 'не объект')
        name = rec.get('position')
        _check_position(n, name)
        typ = as_int(rec.get('type'))
        if typ is None:
            raise rec_error('record_type_not_integer', n, 'тип не целое')
        _check_type(n, name, typ, int_text(rec['type']))
        selected = rec.get('selected', False)
        if not isinstance(selected, bool):
            raise rec_error('record_bad_selected', n, 'selected не true и не false')
        e = {'position': name, 'type': typ, 'selected': selected, 'params': _check_params(n, rec.get('params', []))}
        if 'formula' in rec:
            if typ != FORMULA_TYPE:
                raise rec_error('record_formula_extra', n, f'формула у типа {typ}')
            if _check_formula(n, rec['formula']):
                e['formula'] = rec['formula']
        extra = _split(rec, ELEMENT_KEYS)
        unknown += [(f'запись {n}: ', k) for k in extra]
        elements.append({**e, **extra})
    _check_elements(elements, many_is_error=True)


def _unknown_size(doc, known):
    """Сколько байт неизвестные поля объекта и его записей добавляют к файлу."""
    bare = {k: v for k, v in doc.items() if k in known}
    bare['elements'] = [{k: e[k] for k in ELEMENT_KEYS if k in e} for e in doc['elements']]
    return len(dumps(doc).encode('utf-8')) - len(dumps(bare).encode('utf-8'))


def _read_snapshots(value, unknown, warnings):
    """Годные снимки (раздел 3.1). Негодный файлу не помеха: он назван в предупреждении и пропущен. Место неверного поля
    называет программа, здесь его нет."""
    skipped = f'снимки прочитаны не все: snapshots не список до {MAX_SNAPSHOTS} снимков'
    if not isinstance(value, list):
        warnings.append(skipped)
        return []
    out = []
    for n, own in enumerate(value, 1):
        if n > MAX_SNAPSHOTS:
            warnings.append(skipped)
            break
        extra = []
        try:
            good = _snapshot(own, extra)
        except VariantError:
            good = None
        if good is not None and _unknown_size(good, SNAPSHOT_KEYS) > MAX_UNKNOWN:
            good = None
        if good is None:
            warnings.append(f'снимок {n} не прочитан: данные неверны')
            continue
        out.append(good)
        unknown += [('', k) for _, k in extra]
    return out


def _snapshot(own, unknown):
    """Снимок в каноническом виде; None — негодный."""
    def positive(s):
        return isinstance(s, str) and len(s) <= MAX_VALUE and is_number(s) and float(s) > 0

    def number(s):
        return isinstance(s, str) and len(s) <= MAX_VALUE and is_number(s)

    def text(s):
        return isinstance(s, str) and len(s) <= MAX_SNAPSHOT_TEXT and not CONTROL_CHARS.search(s)

    def whole(v, most=MAX_SEED):
        return as_int(v) is not None and 0 <= as_int(v) <= most

    def shaped(v, **checks):
        return isinstance(v, dict) and v.keys() == checks.keys() and all(check(v[k]) for k, check in checks.items())

    def opening(v):
        return v in ('h', 'x')

    if not isinstance(own, dict):
        return None
    unknown += [('', k) for k in _split(own, SNAPSHOT_KEYS)]
    doc = {}
    _check_system(own, doc, unknown)
    params = own.get('params')
    good = (whole(own.get('slot'), MAX_SNAPSHOTS) and as_int(own['slot']) >= 1
            and shaped(params, mode=lambda v: v in ('main', 'compat11'), pade=lambda v: as_int(v) in (2, 4, 6, 8, 10),
                       step=positive, openNyquist=opening, openBode=opening, openSystem=opening,
                       timeTo=lambda v: v == '' or positive(v),
                       locusA=lambda v: shaped(v, **{'from': number, 'to': number, 'step': positive}))
            and (params['mode'] == 'main' or as_int(params['pade']) <= 4)
            and ('family' not in own or shaped(own['family'], **dict.fromkeys(RANGE_KEYS, text),
                                               last=lambda v: v == '' or number(v)))
            and ('resume' not in own or shaped(own['resume'], **{'from': text, 'to': text}, shifts=whole, nodes=whole)))
    if not good:
        return None
    out = {'slot': as_int(own['slot'])}
    if 'family' in own:
        out['family'] = {k: own['family'][k] for k in (*RANGE_KEYS, 'last')}
    out |= {k: doc[k] for k in ('order', 'randomSeed', 'letters') if k in doc}
    out['params'] = {k: params[k] for k in ('mode', 'pade', 'step', 'openNyquist', 'openBode', 'openSystem', 'timeTo')}
    out['params']['pade'] = as_int(params['pade'])
    out['params']['locusA'] = {k: params['locusA'][k] for k in RANGE_KEYS}
    if 'resume' in own:
        out['resume'] = {k: own['resume'][k] for k in ('from', 'to')}
        out['resume'] |= {k: as_int(own['resume'][k]) for k in ('shifts', 'nodes')}
    out['elements'] = doc['elements']
    return {**out, **_split(own, SNAPSHOT_KEYS)}


def _kept_snapshot(own):
    return {**own, 'elements': [e for e in own['elements'] if is_kept(e)]}


def is_kept(e):
    """Отбор при записи (М-V-008): выбрана, есть параметр или формула; в v3 — ещё неизвестное поле."""
    return bool(e['selected'] or any(e['params']) or e.get('formula') or _split(e, ELEMENT_KEYS))


def dumps_v3(doc):
    """doc → байты файла v3. Недопустимый doc не записывается (VariantError)."""
    doc, _ = check_v3(doc)
    doc['elements'] = [e for e in doc['elements'] if is_kept(e)]
    if 'snapshots' in doc:
        doc['snapshots'] = [_kept_snapshot(s) for s in doc['snapshots']]
        _drop_extra(doc)
    return dumps(doc).encode('utf-8')


def _drop_extra(doc):
    """Снимки сверх общего с неизвестными полями предела не пишутся: с конца, семейство — целиком."""
    known = tuple(k for k in TOP_KEYS if k != 'snapshots')
    while doc.get('snapshots') and _unknown_size(doc, known) > MAX_UNKNOWN:
        family = doc['snapshots'].pop().get('family')
        if family:
            doc['snapshots'] = [s for s in doc['snapshots'] if s.get('family') != family]
    if not doc['snapshots']:
        del doc['snapshots']


# --- Чтение старых форматов ------------------------------------------------------------------------------------------

def _from_old(records, warnings):
    """Общая часть переноса: одна выбранная запись на позицию (последняя, М-V-005 шаг 1)."""
    for c in POSITIONS:
        marked = [e for e in records if e['position'] == c and e['selected']]
        if len(marked) > 1:
            warnings.append(f'{c}: выбрано записей {len(marked)}; оставлена последняя')
            for e in marked[:-1]:
                e['selected'] = False
    warnings += _duplicate_warnings(records)
    return {'format': FORMAT, 'version': VERSION, 'elements': records}


def read_vrt(data):
    """Строки .vrt → v3 (М-V-008, М-V-009). Всё, что не прочитано, названо в предупреждениях."""
    body = data.removeprefix(codecs.BOM_UTF8)                           # так файл сохраняет Блокнот; строка с BOM не начинается
    text = codecs.charmap_decode(body, 'strict', CP1251)[0]
    records, warnings, tails, ignored, cut = [], [], [], [], []
    if body != data:
        warnings.append('снята метка UTF-8 в начале файла')
    lines = re.split('\r\n|\r|\n', text)
    for number, line in enumerate(lines, 1):
        s = line[:255]
        if not s.strip(BLANK):
            if line.strip(BLANK):
                ignored.append(number)
            continue
        n = len(records) + 1
        if n > MAX_RECORDS:
            raise rec_error('too_many_records', n, f'больше {MAX_RECORDS} записей')
        if len(s) < 4:
            raise rec_error('record_short', n, 'короче 4 знаков')
        _check_position(n, s[1])
        if not re.fullmatch('[ 0-9][0-9]', s[2:4]):
            raise rec_error('record_type_not_number', n, 'тип не число')
        typ = int(s[2:4])
        _check_type(n, s[1], typ, typ)
        if s[0] not in '* ':
            raise rec_error('record_bad_sel', n, 'Sel не "*" и не " "')
        params = _check_params(n, [s[i:i + 8] for i in range(4, 164, 8)], trim=True)
        if line[164:].strip(BLANK):
            tails.append(f'запись {n}: знаки после позиции 164 не читаются')
        if number == len(lines) and len(line) < 164:                    # конца строки нет только у последней
            cut.append(f'запись {n}: последняя строка обрывается; файл, возможно, оборван, проверьте параметры')
        records.append({'position': s[1], 'type': typ, 'selected': s[0] == '*', 'params': params})
    if not records:
        raise VariantError('no_records', 'нет записей')
    _check_elements(records, many_is_error=False)
    if ignored:
        tails.append(f'строка {ignored[0]}: знаки после позиции 255 не читаются; таких строк {len(ignored)}')
    warnings += tails + cut
    return Loaded(_from_old(records, warnings), warnings, 'vrt', partial=bool(tails or cut))


def read_c2(root):
    """Объект «CONTROL 2 variant» → v3 (М-V-009, М-V-011)."""
    version = as_int(root.get('version'))
    if version is None:
        raise VariantError('version_not_integer', 'version не целое')
    if version > VERSION_C2:
        raise VariantError('version_newer', f"версия {int_text(root['version'])} новее программы")
    items = root.get('elements')
    if not isinstance(items, list) or not items:
        raise VariantError('no_records', 'нет записей')
    ignored = [('', k) for k in _split(root, ('format', 'version', 'elements'))]
    records = []
    for n, rec in enumerate(items, 1):
        if n > MAX_RECORDS:
            raise rec_error('too_many_records', n, f'больше {MAX_RECORDS} записей')
        if not isinstance(rec, dict):
            raise rec_error('record_not_object', n, 'не объект')
        name = rec.get('name')
        _check_position(n, name)
        typ = as_int(rec.get('type'))
        if typ is None:
            raise rec_error('record_type_not_integer', n, 'тип не целое')
        _check_type(n, name, typ, int_text(rec['type']))
        sel = rec.get('sel', ' ')
        if sel not in ('*', ' '):
            raise rec_error('record_bad_sel', n, 'Sel не "*" и не " "')
        e = {'position': name, 'type': typ, 'selected': sel == '*',
             'params': _check_params(n, rec.get('params', []), trim=True)}
        if typ == FORMULA_TYPE and _check_formula(n, rec.get('formula', '')):
            e['formula'] = rec['formula']
        known = ('sel', 'name', 'type', 'params') + (('formula',) if typ == FORMULA_TYPE else ())
        ignored += [(f'запись {n}: ', k) for k in _split(rec, known)]
        records.append(e)
    _check_elements(records, many_is_error=False)
    warnings = ['поля не читаются: ' + names(ignored)] if ignored else []
    return Loaded(_from_old(records, warnings), warnings, 'c2', partial=bool(ignored))


def read_bytes(data, name='x.json'):
    """Байты файла любого из трёх форматов → Loaded. JSON — расширение .json или первый непробельный знак «{»."""
    if len(data) > MAX_FILE:
        raise VariantError('too_large', f'файл больше {MAX_FILE // 1024**2} МиБ')
    is_object = data.removeprefix(codecs.BOM_UTF8).lstrip(b' \t\r\n').startswith(b'{')
    if not name.lower().endswith('.json') and not is_object:
        return read_vrt(data)
    text, root = parse_json(data)
    if root.get('format') == FORMAT_C2:
        return read_c2(root)
    _keep_raw(text, root)
    doc, warnings = check_v3(root)
    return Loaded(doc, warnings, 'v3', partial=any(w.startswith(('снимок ', 'снимки ')) for w in warnings))


def read_file(path):
    try:
        with open(path, 'rb') as f:
            data = f.read(MAX_FILE + 1)                                 # огромный файл целиком в память не читается
    except OSError as err:
        raise VariantError('io_error', f'не удалось прочитать файл: {err.strerror or err}') from None
    return read_bytes(data, str(path))


# --- Запись старых форматов ------------------------------------------------------------------------------------------

def _losses(doc):
    """Поля v3, которым нет места ни в .vrt, ни в JSON CONTROL 2."""
    out = []
    if doc.get('title'):
        out.append('название варианта')
    if doc.get('order'):
        out.append('порядок блоков ' + ('N → R' if doc['order'] == 'N' else 'R → N'))
    if doc.get('letters'):
        out.append('значения букв: ' + ', '.join(f'{c} = {v}' for c, v in doc['letters'].items()))
    if doc.get('randomSeed'):
        out.append(f"зерно случайного воздействия {doc['randomSeed']}")
    if doc.get('snapshots'):
        out.append(f"снимки: {len(doc['snapshots'])}")
    unknown = [('', k) for k in _split(doc, TOP_KEYS)]
    unknown += [(f"{e['position']}, тип {e['type']}: ", k) for e in doc['elements'] for k in _split(e, ELEMENT_KEYS)]
    if unknown:
        out.append('неизвестные поля: ' + names(unknown))
    return out


def _old_records(doc):
    return [e for e in doc['elements'] if e['selected'] or any(e['params']) or e.get('formula')]


def to_vrt(doc):
    """v3 → .vrt (М-V-008, М-V-010). Не помещается — DoesNotFit со всеми причинами."""
    doc, _ = check_v3(doc)
    records = _old_records(doc)
    reasons = []
    for e in records:
        where = f"{e['position']}, тип {e['type']}"
        if e.get('formula'):
            reasons.append(f'{where}: формула')
        reasons += [f'{where}: параметр {k} «{p}» длиннее {MAX_VALUE_VRT} знаков'
                    for k, p in enumerate(e['params'], 1) if len(p) > MAX_VALUE_VRT]
    if reasons:
        raise DoesNotFit(reasons)
    notes = [f"{e['position']}: типа {e['type']} нет в CONTROL 1.1" for e in records
             if e['type'] > MAX_TYPE_11[e['position']]]
    if len(records) > MAX_RECORDS_11:
        notes.append(f'записей {len(records)}, CONTROL 1.1 читает не больше {MAX_RECORDS_11}')
    lines = []
    for e in records:
        params = e['params'] + [''] * (MAX_PARAMS - len(e['params']))
        lines.append(f"{'*' if e['selected'] else ' '}{e['position']}{e['type']:2d}"
                     + ''.join(p.ljust(MAX_VALUE_VRT) for p in params) + '\r\n')
    return Export(''.join(lines).encode('ascii'), _losses(doc), notes)


def to_c2(doc):
    """v3 → JSON «CONTROL 2 variant» версии 1 (М-V-011)."""
    doc, _ = check_v3(doc)
    items = []
    for e in _old_records(doc):
        item = {'sel': '*' if e['selected'] else ' ', 'name': e['position'], 'type': e['type'], 'params': e['params']}
        if e.get('formula'):
            item['formula'] = e['formula']
        items.append(item)
    data = dumps({'format': FORMAT_C2, 'version': VERSION_C2, 'elements': items}).encode('utf-8')
    return Export(data, _losses(doc))


def check_writable(path):
    """Права прежнего файла или None, если его нет. Файл «только для чтения» — PermissionError до любых действий."""
    try:
        mode = os.stat(path).st_mode
    except FileNotFoundError:
        return None
    if not mode & stat.S_IWUSR or not os.access(path, os.W_OK):
        raise PermissionError(errno.EACCES, 'файл только для чтения', str(path))
    return mode


def write_atomic(path, data):
    """Временный файл со случайным именем рядом, затем замена (М-V-010 шаг 4). При сбое и прерывании старый файл цел,
    а временный удаляется."""
    path = os.path.realpath(path)                                       # ссылка остаётся ссылкой, меняется её файл
    mode = check_writable(path)
    tmp = f'{path}.{secrets.token_hex(8)}.tmp'
    f = open(tmp, 'xb')                                                 # 'x': чужой файл не затирается
    try:
        with f:
            f.write(data)
            f.flush()
            os.fsync(f.fileno())
        if mode is not None:                                            # «только для чтения» не переносится никогда:
            os.chmod(tmp, stat.S_IMODE(mode) | stat.S_IWUSR)            # такой временный файл Windows не удалит
        os.replace(tmp, path)
    except BaseException:
        Path(tmp).unlink(missing_ok=True)
        raise


STALE_AFTER = 24 * 3600                                                 # с


def remove_stale_tmp(path):
    """При открытии варианта: убрать его временные файлы, брошенные при снятии процесса. Только точное имя
    <файл>.<16 hex>.tmp и только старше суток; сбой уборки открытию не мешает. Возвращает удалённые имена."""
    path = Path(os.path.realpath(path))
    own = re.compile(re.escape(path.name) + r'\.[0-9a-f]{16}\.tmp')
    removed = []
    try:
        with os.scandir(path.parent) as entries:
            names = [e.name for e in entries if own.fullmatch(e.name) and e.is_file(follow_symlinks=False)
                     and time.time() - e.stat(follow_symlinks=False).st_mtime > STALE_AFTER]
        for name in names:
            (path.parent / name).unlink()
            removed.append(name)
    except OSError:
        pass
    return removed


def backup(path):
    """Копия файла в первое свободное имя .bak, .bak2…; возвращает имя. Сбой — OSError, неполной копии не остаётся."""
    data = Path(path).read_bytes()
    n = 1
    while True:
        copy = f"{path}.bak{n if n > 1 else ''}"
        try:
            f = open(copy, 'xb')
        except FileExistsError:
            n += 1
            continue
        try:
            with f:
                f.write(data)
                f.flush()
                os.fsync(f.fileno())
        except BaseException:
            Path(copy).unlink(missing_ok=True)
            raise
        return copy


def needs_backup(path, target):
    """Заменяемый файл другого формата, не читается или прочитан не весь: сначала нужна копия. Пустой не копируется."""
    if os.path.getsize(path) == 0:
        return False
    try:
        got = read_file(path)
    except VariantError:
        return True
    kept = dict(got.doc, snapshots=[_kept_snapshot(s) for s in got.doc.get('snapshots', [])])
    _drop_extra(kept)                                                   # снимки сверх предела запись выбросит
    return got.source != target or got.partial or len(kept.get('snapshots', [])) < len(got.doc.get('snapshots', []))


def save(path, data, target, copies):
    """Запись поверх варианта: права → копия файла другого формата → замена. Не удалась копия — нет записи.

    copies — словарь «файл и хеш его содержимого → имя копии» на весь сеанс: повтор после отказа новой копии
    не делает, а файл, который тем временем заменила другая программа, копируется заново."""
    check_writable(path)
    key = os.path.normcase(os.path.realpath(path))
    if os.path.exists(path):
        with open(path, 'rb') as f:
            key += '|' + hashlib.sha256(f.read()).hexdigest()
        if key not in copies and needs_backup(path, target):
            copies[key] = backup(path)
    write_atomic(path, data)
    return copies.get(key)


# --- Командная строка ------------------------------------------------------------------------------------------------

def main(argv=None):
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, 'reconfigure'):
            stream.reconfigure(encoding='utf-8')
    ap = argparse.ArgumentParser(description='Файлы варианта ТАУ-4: проверка и преобразование', exit_on_error=False)
    sub = ap.add_subparsers(dest='cmd', required=True)
    sub.add_parser('check').add_argument('files', nargs='+')
    conv = sub.add_parser('convert')
    conv.add_argument('src')
    conv.add_argument('dst')
    conv.add_argument('--to', choices=('v3', 'c2', 'vrt'))
    conv.add_argument('--force', action='store_true', help='перезаписать существующий файл')
    try:
        args = ap.parse_args(argv)
    except argparse.ArgumentError as err:
        print(err, file=sys.stderr)
        return 1
    except SystemExit as stop:                                          # --help или нет обязательного аргумента
        return 1 if stop.code else 0

    if args.cmd == 'check':
        bad = 0
        for path in args.files:
            try:
                got = read_file(path)
            except VariantError as err:
                bad += 1
                print(f'{path}: {err.reason} [{err.code}]')
                continue
            print(f"{path}: {got.source}, записей {len(got.doc['elements'])}")
            for w in got.warnings:
                print(f'  предупреждение: {w}')
        return 2 if bad else 0

    target = args.to or ('vrt' if args.dst.lower().endswith('.vrt') else 'v3')
    if (target == 'vrt') != args.dst.lower().endswith('.vrt'):
        print('расширение .vrt — только у формата vrt', file=sys.stderr)
        return 1
    if os.path.exists(args.dst) and not args.force:
        print(f'{args.dst} уже есть; для перезаписи — --force', file=sys.stderr)
        return 1
    try:
        got = read_file(args.src)
        out = Export(dumps_v3(got.doc)) if target == 'v3' else {'c2': to_c2, 'vrt': to_vrt}[target](got.doc)
        remove_stale_tmp(args.dst)
        copy = save(args.dst, out.data, target, {})
        if copy:
            print('прежний файл сохранён:', copy)
    except VariantError as err:
        print(f'{args.src}: {err.reason} [{err.code}]', file=sys.stderr)
        return 2
    except DoesNotFit as err:
        print('вариант не помещается в .vrt:', *err.reasons, sep='\n  ', file=sys.stderr)
        return 3
    except OSError as err:
        print(f'не удалось записать {args.dst}: {err.strerror or err}', file=sys.stderr)
        return 1
    for title, items in (('предупреждение', got.warnings), ('не сохранено', out.losses), ('CONTROL 1.1', out.notes)):
        for item in items:
            print(f'{title}: {item}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
