"""Тесты формата варианта v3 и преобразователя tools/variant_v3.py (подэтап 4.2).

  python -m pytest tools/tests/test_variant_v3.py -q

Настоящие .vrt и JSON CONTROL 2 берутся из соседних папок, если они есть; в репозитории их нет.
"""
import copy
import json
import os
import random
import stat
import sys
import time
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / 'tools'), str(ROOT / 'tools/tests')]
import gen_variant_examples as gen                                                          # noqa: E402
import variant_bad_cases as bad                                                             # noqa: E402
import variant_v3 as v3                                                                     # noqa: E402
from mini_schema import is_valid                                                            # noqa: E402

SCHEMA = json.loads((ROOT / 'schemas/variant-v3.schema.json').read_text(encoding='utf-8'))
EXAMPLES = sorted((ROOT / 'schemas/examples').glob('*.json'))
CASES = bad.cases()


def load(doc, name='x.json'):
    """Прочитать как файл: словарь сначала становится байтами."""
    return v3.read_bytes(doc if isinstance(doc, bytes) else json.dumps(doc, ensure_ascii=False).encode('utf-8'), name)


def failure(data, name='x.json'):
    with pytest.raises(v3.VariantError) as err:
        load(data, name)
    return err.value


# --- Примеры и схема -------------------------------------------------------------------------------------------------

def test_examples_are_up_to_date():
    wanted = gen.examples()
    assert {p.stem for p in EXAMPLES} == set(wanted)
    for p in EXAMPLES:
        assert p.read_bytes().replace(b'\r\n', b'\n') == wanted[p.stem], p.name


def test_examples_cover_library_and_scenarios():
    seen = set()
    for p in EXAMPLES:
        seen |= {(e['position'] if e['position'] == 'N' else 'fgvz' if e['position'] in 'fgvz' else 'WRHG', e['type'])
                 for e in json.loads(p.read_text(encoding='utf-8'))['elements'] if e['selected']}
    for group, position in (('WRHG', 'W'), ('N', 'N'), ('fgvz', 'f')):
        assert {t for g, t in seen if g == group} == set(range(1, v3.MAX_TYPE[position] + 1))
    assert {p.stem[:5] for p in EXAMPLES if p.stem.startswith('uc-')} == {f'uc-{i:02d}' for i in range(1, 10)}


@pytest.mark.parametrize('path', EXAMPLES, ids=lambda p: p.stem)
def test_example_is_valid_and_stable(path):
    data = path.read_bytes().replace(b'\r\n', b'\n')
    assert is_valid(json.loads(data), SCHEMA)
    got = v3.read_bytes(data, path.name)
    assert got.source == 'v3' and got.warnings == []
    assert v3.dumps_v3(got.doc) == data


def test_schema_limits_match_code():
    p, element = SCHEMA['properties'], SCHEMA['$defs']['element']['properties']
    assert p['format'] == {'const': v3.FORMAT} and p['version'] == {'const': v3.VERSION}
    assert tuple(p) == v3.TOP_KEYS and tuple(element) == v3.ELEMENT_KEYS
    own = SCHEMA['$defs']['snapshot']['properties']
    assert tuple(own) == v3.SNAPSHOT_KEYS and own['slot']['maximum'] == p['snapshots']['maxItems'] == v3.MAX_SNAPSHOTS
    assert SCHEMA['$defs']['shortText']['maxLength'] == v3.MAX_SNAPSHOT_TEXT
    assert (p['title']['maxLength'], p['randomSeed']['maximum']) == (v3.MAX_TITLE, v3.MAX_SEED)
    assert p['elements']['maxItems'] == v3.MAX_RECORDS and element['params']['maxItems'] == v3.MAX_PARAMS
    assert SCHEMA['$defs']['value']['maxLength'] == v3.MAX_VALUE and element['formula']['maxLength'] == v3.MAX_FORMULA


def test_bad_cases_file_is_up_to_date():
    assert bad.OUT.read_bytes().replace(b'\r\n', b'\n') == bad.dumps()
    assert bad.SKIPPED.read_bytes().replace(b'\r\n', b'\n') == bad.dumps_skipped()


@pytest.mark.parametrize('case', CASES, ids=lambda c: c['name'].encode('ascii', 'backslashreplace').decode())
def test_bad_case(case):
    data = case['text'].encode('utf-8', 'surrogatepass') if 'text' in case else case['latin1'].encode('latin-1')
    err = failure(data, case['file'])
    assert (err.code, err.reason) == (case['code'], case['reason'])
    if case['schema'] is not None:
        assert is_valid(json.loads(data), SCHEMA) is not case['schema']


@pytest.mark.parametrize('case', bad.skipped(), ids=lambda c: c['name'].encode('ascii', 'backslashreplace').decode())
def test_skipped_snapshot(case, tmp_path):
    """Негодный снимок файлу не помеха: вариант открыт, снимок назван, перед записью нужна копия."""
    data = case['text'].encode('utf-8')
    got = v3.read_bytes(data)
    assert got.warnings == case['warnings'] and len(got.doc.get('snapshots', [])) == case['kept'] and got.partial
    assert {k: v for k, v in got.doc.items() if k != 'snapshots'} == load(bad.base()).doc
    (tmp_path / 'x.json').write_bytes(data)
    assert v3.needs_backup(tmp_path / 'x.json', 'v3')
    again = v3.read_bytes(v3.dumps_v3(got.doc))
    assert again.doc == got.doc and not again.partial and not again.warnings
    assert is_valid(json.loads(data), SCHEMA) is not case['schema']


def test_bad_case_bases_are_good():
    assert load(bad.base()).warnings == []
    assert load(bad.base_c2()).doc == load(bad.base()).doc == load(v3.to_vrt(bad.base()).data, 'x.vrt').doc


def test_same_verdict_as_jsonschema():
    if os.environ.get('CI'):
        import jsonschema                                                                   # в CI пропуск — ошибка
    else:
        jsonschema = pytest.importorskip('jsonschema')
    check = jsonschema.Draft202012Validator(SCHEMA)
    check.check_schema(SCHEMA)
    docs = [json.loads(p.read_text(encoding='utf-8')) for p in EXAMPLES]
    docs += [json.loads(c['text']) for c in CASES if c['schema'] is not None]
    for doc in docs:
        assert check.is_valid(doc) == is_valid(doc, SCHEMA)


def _mutate(rng, node):
    """Случайная порча: заменить, удалить или повторить случайный узел."""
    junk = [None, True, 0, 3, -1, 21, 22, 1.5, '', 'W', 'A', '1.5', '1e400', '\n', 'я' * 17, [], {}, ['1'], {'type': 1}]
    while True:
        keys = list(node) if isinstance(node, dict) else list(range(len(node)))
        if not keys:
            return
        k = rng.choice(keys)
        if isinstance(node[k], (dict, list)) and rng.random() < 0.75:
            node = node[k]
            continue
        action = rng.randrange(3)
        if action == 0:
            node[k] = copy.deepcopy(rng.choice(junk))
        elif action == 1:
            del node[k]
        elif isinstance(node, list):
            node.append(copy.deepcopy(node[k]))
        else:
            node[rng.choice(['x', 'formula', 'order', 'selected'])] = copy.deepcopy(rng.choice(junk))
        return


def test_mutations_reader_agrees_with_schema():
    """Прочитанное всегда проходит схему и пишется устойчиво. Отказ при годной схеме — только переполнение f64."""
    rng = random.Random(42)
    docs = [json.loads(p.read_text(encoding='utf-8')) for p in EXAMPLES]
    accepted = 0
    for _ in range(3000):
        doc = copy.deepcopy(rng.choice(docs))
        for _ in range(rng.choice([1, 1, 2, 3])):
            _mutate(rng, doc)
        valid = is_valid(doc, SCHEMA)
        try:
            got = load(doc)
        except v3.VariantError as err:
            assert not valid or '1e400' in json.dumps(doc) and err.code in ('record_param_not_number',
                                                                            'bad_letter_value'), (err.reason, doc)
            continue
        accepted += 1
        # Файл с негодным снимком открывается, но схему не проходит — и только он
        assert valid or got.partial, doc
        assert not (valid and got.partial) or '1e400' in json.dumps(doc), doc
        data = v3.dumps_v3(got.doc)
        assert v3.dumps_v3(v3.read_bytes(data).doc) == data
        assert is_valid(json.loads(data), SCHEMA)
    assert accepted > 300


# --- Чтение v3 -------------------------------------------------------------------------------------------------------

def test_defaults_and_canonical_form():
    short = {'elements': [{'type': 1, 'position': c, 'selected': True} for c in v3.POSITIONS]
             + [{'position': 'R', 'type': 2}], 'version': 3, 'format': v3.FORMAT, 'title': '', 'letters': {'B': ''}}
    got = load(short)
    assert set(got.doc) == {'format', 'version', 'elements'}
    assert got.doc['elements'][-1] == {'position': 'R', 'type': 2, 'selected': False, 'params': []}
    assert len(json.loads(v3.dumps_v3(got.doc))['elements']) == 9                       # пустая невыбранная не пишется
    doc = bad.base()
    doc['elements'][0]['params'] = ['', '1.5', '', '']
    assert load(doc).doc['elements'][0]['params'] == ['', '1.5']


def test_values_are_kept_as_typed():
    typed = ['00.50', '-0', '2.', '.5', '1E+3', '1e-324', '-.12345678901234', '1e-005', '0', 'C', 'A', '']
    doc = bad.base()
    doc['elements'][0].update(type=12, params=typed + ['1'])
    doc['letters'] = {'D': '1.23456789e-5', 'A': '-0.000000004'}
    again = v3.read_bytes(v3.dumps_v3(load(doc).doc)).doc
    assert again['elements'][0]['params'] == typed + ['1']
    assert list(again['letters'].items()) == [('A', '-0.000000004'), ('D', '1.23456789e-5')]


def test_formula_text_is_kept():
    doc = bad.base()
    formula = '2·(p+1)\u2212\n\t"\\" 1/(p^2+3p+2)\u2028\x7f ÷×'
    doc['elements'][0].update(type=21, params=['A'], formula=formula)
    assert v3.read_bytes(v3.dumps_v3(load(doc).doc)).doc['elements'][0]['formula'] == formula


RAW_VALUES = ['-0', '1E+5', '1.50E+400', '123456789012345678901234567890', '[1,2 , 3.0]', '{ "a":{},\r\n\t"b" : [ ] }',
              '"\\u0041\\/ я"', 'null', '{"$serde_json::private::Number":"5"}',
              '{"$serde_json::private::Number":"abc"}', '"} , ] \\" {"']


def test_unknown_fields_survive_verbatim():
    good = json.dumps(bad.base(), ensure_ascii=False)
    for i, value in enumerate(RAW_VALUES):
        top = f'"study" :\n {value} , '
        text = good.replace('"version": 3', top + '"version": 3').replace('"type": 3', f'"note":{value},"type": 3')
        got = load(text.encode('utf-8'))
        assert got.warnings == ['неизвестные поля сохранены без изменений: study, запись 1: note']
        assert got.doc['study'] == got.doc['elements'][0]['note'] == v3.Raw(value), i
        data = v3.dumps_v3(got.doc)
        assert data.count(value.encode('utf-8')) == 2
        assert v3.dumps_v3(v3.read_bytes(data).doc) == data
        root = json.loads(data)
        assert list(root)[-1] == 'study' and list(root['elements'][0])[-1] == 'note'


def test_unselected_record_with_unknown_field_is_kept():
    doc = bad.base()
    doc['elements'].append({'position': 'W', 'type': 7, 'note': 'x'})
    assert len(json.loads(v3.dumps_v3(load(doc).doc))['elements']) == 10


def test_bom_and_line_ends():
    data = v3.dumps_v3(bad.base())
    assert not data.startswith(b'\xef\xbb\xbf') and b'\r' not in data and data.endswith(b'}\n')
    assert v3.read_bytes(b'\xef\xbb\xbf' + data.replace(b'\n', b'\r\n')).doc == v3.read_bytes(data).doc


def test_writer_equals_json_dumps():
    doc = v3.read_bytes((ROOT / 'schemas/examples/link-21.json').read_bytes()).doc
    assert v3.dumps(doc) == json.dumps(doc, ensure_ascii=False, indent=2) + '\n'
    with pytest.raises(TypeError):
        v3.dumps({'x': 1.5})
    with pytest.raises(v3.VariantError):
        v3.dumps_v3({**bad.base(), 'order': 'x'})


def test_duplicate_pair_is_kept():
    doc = bad.base()
    doc['elements'] += [{'position': 'R', 'type': 2, 'params': ['1']}, {'position': 'R', 'type': 2, 'params': ['2']}]
    got = load(doc)
    assert got.warnings == ['R: тип 2 записан 2 раза; действует выбранная запись, а если её нет — первая']
    assert [e['params'] for e in json.loads(v3.dumps_v3(got.doc))['elements'][-2:]] == [['1'], ['2']]


# --- Старые форматы --------------------------------------------------------------------------------------------------

def test_default_variant_control_numbers():
    """Контрольные числа М-V-008 и М-V-011."""
    c2 = v3.to_c2(v3.default_variant()).data
    assert len(c2) == 884 and c2.startswith(b'{\n  "format": "CONTROL 2 variant",\n')
    assert len(v3.to_vrt(v3.default_variant()).data) == 9 * (164 + 2)


def test_vrt_reading_details():
    lines = bad.base_vrt()
    lines[0] = '*W 3' + ' -1     ' + '\t2      ' + '1e-3    '                             # короткая строка, пробелы
    lines[1] = lines[1][:2] + '01' + lines[1][4:]
    lines[2] += ' хвост'
    text = '\r'.join(lines[:3]) + '\n\n   \n' + '\r\n'.join(lines[3:])
    got = v3.read_bytes(text.encode('cp1251'), 'X.VRT')
    assert got.doc['elements'][0]['params'] == ['-1', '2', '1e-3'] and got.doc['elements'][1]['type'] == 1
    assert got.warnings == ['запись 3: знаки после позиции 164 не читаются']
    assert v3.to_vrt(got.doc).data.startswith(b'*W 3-1      2       1e-3    ')
    assert all(v3.CP1251[b] == (chr(0x98) if b == 0x98 else bytes([b]).decode('cp1251')) for b in range(256))


def test_several_selected_in_old_files():
    vrt = bad.base_vrt()
    vrt.append('*W12' + '7'.ljust(160))
    c2 = bad.base_c2()
    c2['elements'].append({'sel': '*', 'name': 'W', 'type': 12, 'params': ['7']})
    for got in (v3.read_bytes('\r\n'.join(vrt).encode(), 'x.vrt'), load(c2)):
        assert [(e['type'], e['selected']) for e in got.doc['elements'] if e['position'] == 'W'] == [(3, False), (12, True)]
        assert got.warnings == ['W: выбрано записей 2; оставлена последняя']


def test_c2_ignored_fields_are_reported():
    c2 = bad.base_c2()
    c2['elements'][0]['formula'] = '1/p'
    c2['author'] = 'x'
    got = load(c2)
    assert got.source == 'c2' and 'formula' not in got.doc['elements'][0] and 'author' not in got.doc
    assert got.warnings == ['поля не читаются: author, запись 1: formula'] and got.partial


def test_long_lists_of_fields_are_cut():
    """В предупреждении — первые 20 имён, каждое до 32 знаков, и сколько ещё."""
    extra = {f'поле {i}': 1 for i in range(1, 21)}
    twenty = ', '.join(extra)
    c2, doc = bad.base_c2(), bad.base()
    assert load({**c2, **extra}).warnings == ['поля не читаются: ' + twenty]
    assert load({**c2, **extra, 'x': 1, 'y': 1}).warnings == [f'поля не читаются: {twenty} и ещё 2']
    got = load({**doc, **extra, 'x': 1})
    assert got.warnings == [f'неизвестные поля сохранены без изменений: {twenty} и ещё 1']
    assert v3.to_c2(got.doc).losses == [f'неизвестные поля: {twenty} и ещё 1']
    assert load({**doc, 'я' * 33: 1}).warnings == [f"неизвестные поля сохранены без изменений: {'я' * 32}…"]


# --- Прочитано не всё ------------------------------------------------------------------------------------------------

def test_skipped_text_is_reported_and_backed_up(tmp_path):
    """Пропущенное при чтении запись поверх файла потеряла бы: нужна копия (variant-v3.md, раздел 6)."""
    vrt, c2 = v3.to_vrt(bad.base()).data, v3.to_c2(bad.base()).data
    note = 'строка 10: знаки после позиции 255 не читаются; таких строк 2'
    cases = [
        (vrt, 'x.vrt', [], False),
        (vrt + b'\x1a', 'x.vrt', [], False),                                                        # конец файла DOS
        (vrt + b' ' * 300, 'x.vrt', [], False),
        (vrt.replace(b'\r\n', b'  my note\r\n', 1), 'x.vrt', ['запись 1: знаки после позиции 164 не читаются'], True),
        (vrt + (b' ' * 255 + b'my note\r\n') * 2, 'x.vrt', [note], True),
        (c2, 'x.json', [], False),
        (c2.replace(b'{', b'{"note": 1,', 1), 'x.json', ['поля не читаются: note'], True),
        (v3.codecs.BOM_UTF8 + vrt, 'x.vrt', ['снята метка UTF-8 в начале файла'], False),
        (b'', 'x.vrt', None, False),
        (b'\r\n', 'x.vrt', None, True),
        (vrt[:-3], 'x.vrt', ['запись 9: последняя строка обрывается; файл, возможно, оборван, проверьте параметры'], True),
    ]
    for data, name, warnings, copied in cases:
        path = tmp_path / name
        path.write_bytes(data)
        assert v3.needs_backup(path, 'vrt' if name == 'x.vrt' else 'c2') is copied, warnings
        if warnings is not None:
            got = v3.read_bytes(data, name)
            assert (got.warnings, got.partial, got.doc) == (warnings, copied, load(bad.base()).doc)


def test_cut_vrt_never_gives_another_system_silently():
    """Обрыв в любом байте: либо отказ, либо предупреждение, либо тот же вариант (R-5.9a-2)."""
    lines = bad.base_vrt()
    lines.append(lines.pop(0)[:4] + ''.join(p.ljust(8) for p in ('2.25', '12.5', '0.125')).ljust(160))   # W — последняя, как в 1.1
    data = '\r\n'.join(lines).encode() + b'\r\n'
    whole, other = v3.read_bytes(data, 'x.vrt').doc, 0
    for size in range(len(data)):
        try:
            got = v3.read_bytes(data[:size], 'x.vrt')
        except v3.VariantError:
            continue
        assert got.doc == whole or got.partial, size
        other += got.doc != whole
    assert other > 10


def test_c2_round_trip_as_written_by_delphi():
    """Delphi пишет BOM, CRLF и пустой массив на двух строках: сверка по полям (М-V-011)."""
    c2 = bad.base_c2()
    c2['elements'][0].update(type=21, params=[], formula='3*(0.5*p+1)/(p+1)*exp(-0.3*p)')
    c2['elements'].append({'sel': ' ', 'name': 'R', 'type': 9, 'params': ['1.2345678e-5', '', 'A']})
    text = json.dumps(c2, indent=2, ensure_ascii=False).replace('[]', '[\n      ]').replace('\n', '\r\n')
    got = v3.read_bytes(b'\xef\xbb\xbf' + text.encode('utf-8'))
    again = v3.read_bytes(v3.dumps_v3(got.doc)).doc
    assert json.loads(v3.to_c2(again).data) == c2


def _random_old(rng, limit):
    """Случайный вариант, который помещается в старый формат."""
    pool = ['', '', '', '0', '1', '-0', '00.50', '2.', '.5', '-.5', '1e-3', '12345678', 'A', 'B', 'C', 'D', '1E+3']
    pool += ['1.23456789e-5', '-.12345678901234'] if limit > 8 else []
    records = [{'position': c, 'type': rng.randint(1, min(v3.MAX_TYPE[c], 20)), 'selected': True} for c in v3.POSITIONS]
    records += [{'position': c, 'type': rng.randint(1, min(v3.MAX_TYPE[c], 20)), 'selected': False}
                for c in rng.choices(v3.POSITIONS, k=rng.randrange(12))]
    rng.shuffle(records)
    for e in records:
        e['params'] = v3.trimmed(rng.choices(pool, k=rng.randrange(21)))
    records = [e for e in records if e['selected'] or e['params']]
    return {'format': v3.FORMAT, 'version': 3, 'elements': records}


def test_random_round_trips():
    rng = random.Random(7)
    for _ in range(300):
        doc = _random_old(rng, 8)
        vrt = v3.to_vrt(doc).data
        assert v3.read_bytes(vrt, 'x.vrt').doc == doc
        assert v3.to_vrt(v3.read_bytes(v3.dumps_v3(doc)).doc).data == vrt
        doc = _random_old(rng, 16)
        c2 = v3.to_c2(doc).data
        assert v3.read_bytes(c2).doc == doc
        assert v3.to_c2(v3.read_bytes(v3.dumps_v3(doc)).doc).data == c2


def test_vrt_refusal_lists_every_reason():
    doc = bad.base()
    doc['elements'][0].update(type=21, params=[], formula='1/p')
    doc['elements'][1]['params'] = ['123456789', '12345678', '-0.123456']
    with pytest.raises(v3.DoesNotFit) as err:
        v3.to_vrt(doc)
    assert err.value.reasons == ['W, тип 21: формула', 'R, тип 1: параметр 1 «123456789» длиннее 8 знаков',
                                 'R, тип 1: параметр 3 «-0.123456» длиннее 8 знаков']


def test_losses_and_notes():
    doc = bad.base()
    assert (v3.to_vrt(doc).losses, v3.to_vrt(doc).notes) == ([], [])
    doc['elements'][1].update(type=19, params=['1', '2', '0', '10'])
    doc['elements'][0]['note'] = 'x'
    doc.update(title='Мой', order='N', letters={'A': '2.15'}, randomSeed=5, study={})
    out = v3.to_vrt(doc)
    assert v3.to_vrt({**bad.base(), 'order': 'R'}).losses == ['порядок блоков R → N']
    assert out.losses == ['название варианта', 'порядок блоков N → R', 'значения букв: A = 2.15',
                          'зерно случайного воздействия 5', 'неизвестные поля: study, W, тип 3: note']
    assert out.notes == ['R: типа 19 нет в CONTROL 1.1'] and v3.to_c2(doc).losses == out.losses
    many = bad.base()
    many['elements'] += [{'position': 'W', 'type': 2, 'params': [str(i)]} for i in range(70)]
    assert v3.to_vrt(many).notes == ['записей 79, CONTROL 1.1 читает не больше 75']


def test_format_is_chosen_by_name_then_content():
    data, vrt = v3.dumps_v3(bad.base()), v3.to_vrt(bad.base()).data
    assert v3.read_bytes(b' \r\n' + data, 'вариант').source == 'v3' and v3.read_bytes(vrt, 'вариант').source == 'vrt'
    assert v3.read_bytes(b'\xef\xbb\xbf' + data, 'x.vrt').source == 'v3'
    assert failure(vrt, 'x.JSON').code == 'not_json'


# --- Враждебный ввод -------------------------------------------------------------------------------------------------

def test_hostile_nesting():
    for data in (b'[' * 1_000_000, b'{"a":' * 500_000, b'{"x": "' + b'\\"[' * 1_000_000 + b'"}'):
        started = time.perf_counter()
        assert failure(data).code in ('too_deep', 'not_variant')
        assert time.perf_counter() - started < 5
    good = json.dumps(bad.base())[:-1]
    assert load((good + ', "x": ' + '[' * 31 + ']' * 31 + '}').encode()).warnings                       # ровно 32
    assert load((good + ', "x": "' + '[' * 100 + '\\\\"}').encode()).warnings                           # скобки в строке


def test_hostile_size(tmp_path):
    big = tmp_path / 'big.json'
    with open(big, 'wb') as f:
        f.truncate(64 * 1024**2)
    with pytest.raises(v3.VariantError) as err:
        v3.read_file(big)
    assert (err.value.code, err.value.reason) == ('too_large', 'файл больше 4 МиБ')
    assert failure(b' ' * v3.MAX_FILE).code == 'not_json'                                               # ровно предел
    assert failure(b'\n' * v3.MAX_FILE, 'x.vrt').code == 'no_records'


def test_hostile_numbers():
    text = json.dumps(bad.base())
    long = '9' * 100_000                                                                                # int() отказал бы
    assert failure(text.replace('"version": 3', f'"version": {long}').encode()).reason == f"версия {'9' * 32}… новее программы"
    assert failure(text.replace('"type": 3', f'"type": -{long}').encode()).code == 'record_type_range'
    assert load((text[:-1] + f', "x": {long}}}').encode()).warnings


def test_too_many_records():
    doc = bad.base()
    doc['elements'] += [{'position': 'W', 'type': 2, 'params': ['1']}] * 491
    assert len(load(doc).doc['elements']) == 500
    doc['elements'].append('не объект')
    assert not is_valid(doc, SCHEMA)
    assert failure(json.dumps(doc).encode()).reason == 'запись 501: больше 500 записей'
    lines = bad.base_vrt() + [' W 1' + '1'.ljust(160)] * 491
    assert len(v3.read_bytes('\r\n'.join(lines).encode(), 'x.vrt').doc['elements']) == 500
    assert failure('\r\n'.join(lines + ['x']).encode(), 'x.vrt').reason == 'запись 501: больше 500 записей'


def test_unknown_fields_limit_and_largest_file_can_be_written():
    """Всё, что прочитано, можно записать: наибольший вариант с наибольшими неизвестными полями меньше 4 МиБ."""
    doc = bad.base()
    doc['title'] = '\U0001f600' * 200
    doc['elements'][0].update(type=21, params=['-1.2345678901234'] * 20, formula='\x01' * 400)
    doc['elements'] += [{**doc['elements'][0], 'selected': False}] * 491
    doc['x'] = 'я' * (v3.MAX_UNKNOWN // 2 - 20)
    got = load(doc)
    data = v3.dumps_v3(got.doc)
    assert v3.read_bytes(data).doc == got.doc and len(data) < v3.MAX_FILE
    doc['x'] += 'я' * 20
    assert failure(json.dumps(doc, ensure_ascii=False).encode()).reason == 'неизвестные поля больше 256 КиБ'
    flat = json.dumps(bad.base())[:-1] + ', "x": [' + '1,' * 1_000_000 + '1]}'
    assert failure(flat.encode()).code == 'unknown_too_large'


def test_snapshots_come_back_and_old_program_keeps_them():
    data = (ROOT / 'schemas/examples/snapshots.json').read_bytes().replace(b'\r\n', b'\n')
    doc = json.loads(data)
    doc['snapshots'][1]['note'] = {'x': 1}
    doc['snapshots'][1]['elements'][0]['mine'] = [1]
    got = load(doc)
    assert got.warnings == ['неизвестные поля сохранены без изменений: note, mine']
    assert json.loads(v3.dumps_v3(got.doc)) == doc
    # Программа до 6.1 снимков не знает: поле для неё незнакомое, как здесь — с чужим именем
    strange = data.replace(b'"snapshots"', b'"snapshotz"')
    old = v3.read_bytes(strange)
    assert old.warnings == ['неизвестные поля сохранены без изменений: snapshotz']
    assert v3.dumps_v3(old.doc) == strange
    for write in (v3.to_vrt, v3.to_c2):
        assert 'снимки: 3' in write(v3.read_bytes(data).doc).losses


def test_snapshots_over_the_limit_are_read_but_not_written(tmp_path):
    """Прежняя программа не открыла бы файл, где незнакомого больше 256 КиБ: столько эта и пишет. Читает — всё."""
    doc = bad.base()
    many = [{**doc['elements'][0], 'selected': False, 'type': 12, 'params': ['1.2345678901234'] * 20}] * 60
    doc['snapshots'] = [{**bad._snapshot(), 'elements': doc['elements'] + many}] * 4
    size = len(v3.dumps_v3(load(doc).doc)) - len(v3.dumps_v3(bad.base()))
    doc['x'] = 'y' * (v3.MAX_UNKNOWN - size - len(',\n  "x": ""'))
    assert len(load(v3.dumps_v3(load(doc).doc)).doc['snapshots']) == 4
    doc['x'] += 'y'
    got = load(doc)
    assert len(got.doc['snapshots']) == 4 and not got.partial
    assert len(load(v3.dumps_v3(got.doc)).doc['snapshots']) == 3
    for name, data, copy_ in (('a', json.dumps(doc).encode(), True), ('b', v3.dumps_v3(got.doc), False)):
        (tmp_path / name).write_bytes(data)
        assert v3.needs_backup(tmp_path / name, 'v3') is copy_


def test_random_bytes_never_crash():
    rng = random.Random(1)
    seeds = [v3.dumps_v3(bad.base()), v3.to_c2(bad.base()).data, v3.to_vrt(bad.base()).data]
    for i in range(3000):
        data = bytearray(rng.choice(seeds))
        for _ in range(rng.randint(1, 4)):
            data[rng.randrange(len(data))] = rng.randrange(256)
        for name in ('x.json', 'x.vrt', 'x'):
            try:
                v3.dumps_v3(v3.read_bytes(bytes(data), name).doc)
            except v3.VariantError:
                pass


# --- Командная строка ------------------------------------------------------------------------------------------------

def test_cli(tmp_path, capsys):
    src, vrt, back = tmp_path / 'a.json', tmp_path / 'a.vrt', tmp_path / 'b.json'
    src.write_bytes(v3.dumps_v3(bad.base()))
    assert v3.main(['convert', str(src), str(vrt)]) == 0
    assert v3.main(['convert', str(vrt), str(back)]) == 0 and back.read_bytes() == src.read_bytes()
    assert v3.main(['convert', str(vrt), str(back)]) == 1                                               # уже есть
    assert v3.main(['convert', str(vrt), str(back), '--to', 'c2', '--force']) == 0
    assert v3.read_file(back).source == 'c2' and not list(tmp_path.glob('*.tmp'))
    assert v3.main(['convert', str(src), str(tmp_path / 'c.json'), '--to', 'vrt']) == 1
    assert v3.main(['check', str(src), str(vrt)]) == 0
    assert v3.main(['check', str(tmp_path / 'нет.json')]) == 2
    assert 'не удалось прочитать файл: ' in capsys.readouterr().out
    long = bad.base()
    long['elements'][0]['params'] = ['1.23456789']
    src.write_bytes(v3.dumps_v3(long))
    before = vrt.read_bytes()
    assert v3.main(['convert', str(src), str(vrt), '--force']) == 3 and vrt.read_bytes() == before
    assert v3.main(['convert', str(src), str(tmp_path / 'нет папки' / 'x.json')]) == 1
    assert v3.main(['convert']) == 1


def test_replacing_other_format_makes_a_copy(tmp_path, capsys, monkeypatch):
    path = tmp_path / 'a.json'
    c2 = v3.to_c2(bad.base()).data
    path.write_bytes(c2)
    (tmp_path / 'a.json.bak').write_bytes(b'mine')
    assert v3.main(['convert', str(path), str(path), '--force']) == 0
    assert v3.read_file(path).source == 'v3'
    assert (tmp_path / 'a.json.bak').read_bytes() == b'mine' and (tmp_path / 'a.json.bak2').read_bytes() == c2
    assert v3.main(['convert', str(path), str(path), '--force']) == 0                                   # v3 поверх v3
    assert len(list(tmp_path.iterdir())) == 3
    newer = path.read_bytes().replace(b'"version": 3', b'"version": 4')
    path.write_bytes(newer)
    src = tmp_path / 'b.json'
    src.write_bytes(c2)

    def broken(_):
        raise OSError(28, 'нет места')
    with monkeypatch.context() as m:                                                                    # нет копии — нет записи
        m.setattr(v3, 'backup', broken)
        assert v3.main(['convert', str(src), str(path), '--force']) == 1 and path.read_bytes() == newer
    assert v3.main(['convert', str(src), str(path), '--force']) == 0
    assert (tmp_path / 'a.json.bak3').read_bytes() == newer


@pytest.mark.parametrize('error', [OSError(28, 'нет места'), KeyboardInterrupt()])
@pytest.mark.parametrize('step', ['fsync', 'replace'])
def test_failed_write_keeps_old_file(tmp_path, monkeypatch, error, step):
    path, foreign = tmp_path / 'a.json', tmp_path / 'a.json.tmp'
    path.write_bytes(b'old')
    foreign.write_bytes(b'FOREIGN')

    def broken(*_):
        raise error
    with monkeypatch.context() as m:
        m.setattr(v3.os, step, broken)
        with pytest.raises(type(error)):
            v3.write_atomic(path, b'new')
        if step == 'fsync':
            with pytest.raises(type(error)):
                v3.backup(path)
    assert path.read_bytes() == b'old' and sorted(tmp_path.iterdir()) == [path, foreign]
    v3.write_atomic(path, b'new')
    assert path.read_bytes() == b'new' and foreign.read_bytes() == b'FOREIGN'
    assert sorted(tmp_path.iterdir()) == [path, foreign]


def test_read_only_file_is_refused_without_leftovers(tmp_path, capsys):
    path, src = tmp_path / 'a.json', tmp_path / 'b.json'
    old = v3.to_c2(bad.base()).data                                                 # старый формат: просил бы копию
    path.write_bytes(old)
    src.write_bytes(v3.dumps_v3(bad.base()))
    os.chmod(path, stat.S_IREAD)
    try:
        copies = {}
        for _ in range(3):
            with pytest.raises(PermissionError, match='только для чтения'):
                v3.write_atomic(path, b'new')
            with pytest.raises(PermissionError, match='только для чтения'):
                v3.save(path, b'new', 'v3', copies)
            assert v3.main(['convert', str(src), str(path), '--force']) == 1
        assert 'файл только для чтения' in capsys.readouterr().err
        assert copies == {} and path.read_bytes() == old and sorted(tmp_path.iterdir()) == [path, src]
        assert not path.stat().st_mode & stat.S_IWUSR
    finally:
        os.chmod(path, stat.S_IREAD | stat.S_IWRITE)
    v3.save(path, b'new', 'v3', copies)
    assert path.read_bytes() == b'new' and path.stat().st_mode & stat.S_IWUSR


def test_one_copy_per_file_and_session(tmp_path, monkeypatch):
    path, other = tmp_path / 'a.json', tmp_path / 'other.json'
    old, new = v3.to_c2(bad.base()).data, v3.dumps_v3(bad.base())
    path.write_bytes(old)
    other.write_bytes(old)
    copies = {}

    def busy(*_):
        raise PermissionError(13, 'файл занят')
    with monkeypatch.context() as m:
        m.setattr(v3.os, 'replace', busy)
        for _ in range(3):
            with pytest.raises(PermissionError, match='занят'):
                v3.save(path, new, 'v3', copies)
    copy = tmp_path / 'a.json.bak'
    assert sorted(tmp_path.iterdir()) == [path, copy, other]
    assert path.read_bytes() == copy.read_bytes() == old
    assert v3.save(path, new, 'v3', copies) == str(copy) and path.read_bytes() == new
    v3.save(other, new, 'v3', copies)                                               # у другого файла своя копия
    assert sorted(p.name for p in tmp_path.glob('*.bak*')) == ['a.json.bak', 'other.json.bak']
    path.write_bytes(old)
    v3.save(path, new, 'v3', {})                                                    # новый сеанс — новая копия
    assert (tmp_path / 'a.json.bak2').read_bytes() == old


def test_file_replaced_by_another_program_is_copied_again(tmp_path):
    path, copies = tmp_path / 'a.json', {}
    first = v3.to_c2(bad.base()).data
    second = first + b' '                                                           # другой файл CONTROL 2
    new = v3.dumps_v3(bad.base())
    path.write_bytes(first)
    v3.save(path, new, 'v3', copies)
    path.write_bytes(second)                                                        # подменён посреди сеанса
    v3.save(path, new, 'v3', copies)
    assert (tmp_path / 'a.json.bak').read_bytes() == first
    assert (tmp_path / 'a.json.bak2').read_bytes() == second


def test_stale_temporary_files_are_removed(tmp_path):
    path = tmp_path / 'a[1].json'                                                   # знаки шаблона в имени
    day, hex16 = 24 * 3600, '0123456789abcdef'
    now = time.time()

    def make(name, age):
        (tmp_path / name).write_bytes(b'x')
        os.utime(tmp_path / name, (now - age, now - age))
    stale = [f'a[1].json.{hex16}.tmp', f'a[1].json.{hex16[::-1]}.tmp']
    kept = ['a[1].json', 'a[1].json.tmp', 'a[1].json.bak', f'a[1].json.{hex16[:-1]}.tmp', f'a[1].json.{hex16}0.tmp',
            f'a[1].json.{hex16[:-1]}g.tmp', f'a[1].json.{hex16}.tmp.bak', f'b.json.{hex16}.tmp', f'a1.json.{hex16}.tmp',
            f'xa[1].json.{hex16}.tmp', f'{hex16}.tmp']
    for name in stale + kept:
        make(name, 2 * day)
    fresh = [f'a[1].json.{c * 16}.tmp' for c in '123']
    for name, age in zip(fresh, (0, day - 600, -day), strict=True):                 # свежие и «из будущего»
        make(name, age)
    folder = tmp_path / f"a[1].json.{'4' * 16}.tmp"
    folder.mkdir()
    os.utime(folder, (now - 2 * day, now - 2 * day))
    assert sorted(v3.remove_stale_tmp(path)) == sorted(stale)
    assert {p.name for p in tmp_path.iterdir()} == {*kept, *fresh, folder.name}
    assert v3.remove_stale_tmp(tmp_path / 'нет папки' / 'a.json') == []              # сбой уборки не мешает


# --- Настоящие файлы -------------------------------------------------------------------------------------------------

REA = ROOT.parent
VRT_DIRS = ('work/compare', 'CONTROL_src/bin', 'TAY_3')


def real_vrt():
    found = [p for d in VRT_DIRS for p in (REA / d).rglob('*') if p.suffix.lower() == '.vrt']
    return [p for p in found if p.relative_to(REA).parts[0] != 'TAY_3' or p.name.lower().startswith('control')]


def test_real_vrt_files():
    files = real_vrt()
    if not files:
        pytest.skip('рядом нет файлов .vrt')
    for p in files:
        data = p.read_bytes()
        got = v3.read_file(p)
        assert got.source == 'vrt' and got.warnings == [], p
        again = v3.read_bytes(v3.dumps_v3(got.doc))
        # пустые невыбранные строки не пишутся (М-V-008), конец строки — CRLF; остальное — байт в байт
        lines = [s for s in data.split(b'\n') if s.startswith(b'*') or s[4:].strip()]
        want = b''.join(s.rstrip(b'\r').ljust(164) + b'\r\n' for s in lines if s.strip())
        assert v3.to_vrt(again.doc).data == want, p


def test_other_programs_vrt_are_refused():
    files = [p for p in (REA / 'TAY_3').glob('*') if p.suffix.lower() == '.vrt' and not p.name.lower().startswith('control')]
    if not files:
        pytest.skip('рядом нет файлов других программ ТАУ-3')
    for p in files:
        with pytest.raises(v3.VariantError):
            v3.read_file(p)


def test_real_c2_files():
    files = sorted((REA / 'CONTROL_src_help/examples').glob('*.json'))
    if not files:
        pytest.skip('рядом нет примеров CONTROL 2')
    for p in files:
        got = v3.read_file(p)
        assert got.source == 'c2' and got.warnings == []
        assert json.loads(v3.to_c2(v3.read_bytes(v3.dumps_v3(got.doc)).doc).data) == json.loads(p.read_text('utf-8-sig'))


def test_fixture_variants_convert():
    """Все варианты эталонов 1.4 записываются в v3 и читаются обратно."""
    data = json.loads((ROOT / 'fixtures/variants.json').read_text(encoding='utf-8'))
    for item in data['variants']:
        doc = v3.default_variant()
        for e in doc['elements']:
            src = item['elements'].get(e['position'])
            if src:
                e.update(type=src['type'], params=src['params'])
                if src['type'] == v3.FORMULA_TYPE:
                    e['formula'] = src['formula']
        doc.update(title=item['title'], order=item['order'], letters=item['letters'])
        got = v3.read_bytes(v3.dumps_v3(doc)).doc
        for e, old in zip(got['elements'], doc['elements'], strict=True):
            assert e['params'] == v3.trimmed(old['params']) and e.get('formula') == old.get('formula')
