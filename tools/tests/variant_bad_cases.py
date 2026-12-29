"""Порченые файлы: одна причина — один или несколько случаев.

Общий набор для Python и Rust (5.9) — schemas/invalid-cases.json; он собирается из этого описания:
  python tools/tests/variant_bad_cases.py
Поля случая: name; file — имя с расширением; text — содержимое файла (UTF-8) или latin1 — байты как знаки Latin-1;
code и reason — ожидаемая причина; schema — отвергает ли файл сама схема v3 (null — не v3 или не JSON).
"""
import copy
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools'))
import variant_v3 as v3                                                                     # noqa: E402

OUT = ROOT / 'schemas/invalid-cases.json'
SKIPPED = ROOT / 'schemas/skipped-snapshots.json'


def base():
    """Правильный вариант: W — тип 3, остальное по умолчанию. Запись 1 — W, 5 — N, 6 — f."""
    doc = v3.default_variant()
    doc['elements'][0].update(type=3, params=['2', '1.5'])
    return doc


def base_c2():
    return json.loads(v3.to_c2(base()).data)


def base_vrt():
    return v3.to_vrt(base()).data.decode('ascii').split('\r\n')[:-1]


def _changed(doc, change):
    doc = copy.deepcopy(doc)
    change(doc)
    return json.dumps(doc, ensure_ascii=False)


def _set(**values):
    return lambda d: d.update(values)


def _rec(**values):
    return lambda d: d['elements'][0].update(values)


def _snapshot():
    """Годный снимок варианта base()."""
    return {'slot': 1, 'params': {'mode': 'main', 'pade': 4, 'step': '0.01', 'openNyquist': 'h', 'openBode': 'h',
                                  'openSystem': 'h', 'timeTo': '', 'locusA': {'from': '0', 'to': '10', 'step': '1'}},
            'elements': base()['elements']}


def cases():
    out = []

    def add(name, code, reason, text=None, latin1=None, file='x.json', schema=None):
        case = {'name': name, 'file': file, 'code': code, 'reason': reason, 'schema': schema}
        case['text' if latin1 is None else 'latin1'] = text if latin1 is None else latin1
        out.append(case)

    def v(name, code, reason, change, schema=True):
        add('v3: ' + name, code, reason, _changed(base(), change), schema=schema)

    def raw(name, code, reason, old, new, schema=None):
        text = json.dumps(base(), ensure_ascii=False)
        assert text.count(old) == 1, name
        add('v3: ' + name, code, reason, text.replace(old, new), schema=schema)

    def c2(name, code, reason, change):
        add('c2: ' + name, code, reason, _changed(base_c2(), change))

    def vrt(name, code, reason, change):
        lines = base_vrt()
        change(lines)
        add('vrt: ' + name, code, reason, latin1=''.join(s + '\r\n' for s in lines), file='x.vrt')

    good = json.dumps(base(), ensure_ascii=False)
    # файл целиком
    add('json: пустой файл', 'not_json', 'не JSON', '')
    add('json: обрыв', 'not_json', 'не JSON', good[:-5])
    add('json: знаки после объекта', 'not_json', 'не JSON', good + ' x')
    add('json: корень — массив', 'not_json', 'не JSON', '[]')
    add('json: NaN', 'not_json', 'не JSON', good[:-1] + ', "x": NaN}')
    add('json: Infinity', 'not_json', 'не JSON', good[:-1] + ', "x": -Infinity}')
    add('json: комментарий', 'not_json', 'не JSON', '// вариант\n' + good)
    add('json: одиночный суррогат', 'not_json', 'не JSON', good[:-1] + ', "x": "\\ud800"}')
    add('json: одиночный суррогат в ключе', 'not_json', 'не JSON', good[:-1] + ', "\\udc00": 1}')
    add('json: суррогат важнее повтора', 'not_json', 'не JSON', good[:-1] + ', "x": 1, "x": "\\ud800"}')
    add('json: суррогат спрятан повтором ключа', 'not_json', 'не JSON', good[:-1] + ', "x": "\\ud800", "x": 1}')
    add('json: суррогат в массиве под повтором', 'not_json', 'не JSON', good[:-1] + ', "x": {"a": ["\\udc00"], "a": 1}}')
    add('json: чужая скобка в пустом массиве', 'not_json', 'не JSON', good[:-1] + ', "x": [}}')
    add('json: не UTF-8', 'not_json', 'не JSON', latin1='{"format": "\xff"}')
    add('json: UTF-16', 'not_json', 'не JSON', latin1='\xff\xfe{\0}\0')
    add('json: вложенность 33', 'too_deep', 'вложенность больше 32', good[:-1] + ', "x": ' + '[' * 32 + ']' * 32 + '}')
    raw('повтор поля', 'duplicate_key', 'повтор ключа «version»', '"version": 3', '"version": 3, "version": 3')
    raw('повтор поля через \\u', 'duplicate_key', 'повтор ключа «type»', '"type": 3', '"type": 3, "\\u0074ype": 1')
    add('v3: повтор в неизвестном поле', 'duplicate_key', 'повтор ключа «a»', good[:-1] + ', "x": {"a": 1, "a": 1}}')
    add('v3: из нескольких повторов назван первый по тексту', 'duplicate_key', 'повтор ключа «a»',
        good[:-1] + ', "a": 1, "a": {"b": 1, "b": 2}, "c": 1, "c": 2}')
    # шапка v3
    not_ours = 'не вариант CONTROL 2 и не вариант ТАУ-4'
    v('чужой format', 'not_variant', not_ours, _set(format='TAU-4 IMPULS variant'))
    v('нет format', 'not_variant', not_ours, lambda d: d.pop('format'))
    v('нет version', 'version_not_integer', 'version не целое', lambda d: d.pop('version'))
    v('version — строка', 'version_not_integer', 'version не целое', _set(version='3'))
    v('version — true', 'version_not_integer', 'version не целое', _set(version=True))
    raw('version 3.0', 'version_not_integer', 'version не целое', '"version": 3', '"version": 3.0', schema=False)
    v('version 4', 'version_newer', 'версия 4 новее программы', _set(version=4))
    v('version 2', 'version_unsupported', 'версия 2 не поддерживается', _set(version=2))
    v('title — число', 'bad_title', 'title не строка до 200 знаков', _set(title=1))
    v('title 201 знак', 'bad_title', 'title не строка до 200 знаков', _set(title='я' * 201))
    v('title с переводом строки', 'bad_title', 'title не строка до 200 знаков', _set(title='а\nб'))
    v('order — r', 'bad_order', 'order не "R" и не "N"', _set(order='r'))
    v('order — null', 'bad_order', 'order не "R" и не "N"', _set(order=None))
    seed = f'randomSeed не целое 0..{2**32 - 1}'
    v('зерно −1', 'bad_random_seed', seed, _set(randomSeed=-1))
    v('зерно 2^32', 'bad_random_seed', seed, _set(randomSeed=2**32))
    v('зерно 1.5', 'bad_random_seed', seed, _set(randomSeed=1.5))
    v('letters — массив', 'bad_letters', 'letters не объект', _set(letters=[]))
    v('буква E', 'unknown_letter', "буква 'E' не из ABCD", _set(letters={'E': '1'}))
    v('русская буква А', 'unknown_letter', "буква 'А' не из ABCD; похоже на русскую «А», нужна латинская", _set(letters={'А': '1'}))
    v('буква вместо значения', 'bad_letter_value', 'значение A не число до 16 знаков', _set(letters={'A': 'B'}))
    v('значение буквы — число JSON', 'bad_letter_value', 'значение A не число до 16 знаков', _set(letters={'A': 1}))
    v('значение буквы 1e400', 'bad_letter_value', 'значение B не число до 16 знаков', _set(letters={'B': '1e400'}),
      schema=False)
    # записи v3
    v('нет elements', 'no_records', 'нет записей', lambda d: d.pop('elements'))
    v('elements пуст', 'no_records', 'нет записей', _set(elements=[]))
    v('запись — строка', 'record_not_object', 'запись 1: не объект', lambda d: d['elements'].insert(0, 'W'))
    v('нет position', 'record_bad_name', "запись 1: имя ''", lambda d: d['elements'][0].pop('position'))
    v('position WW', 'record_bad_name', "запись 1: имя 'WW'", _rec(position='WW'))
    v('position w', 'record_bad_letter', "запись 1: буква 'w' не из WRHGNfgvz", _rec(position='w'))
    v('position — русская Н', 'record_bad_letter',
      "запись 1: буква 'Н' не из WRHGNfgvz; похоже на русскую «Н», нужна латинская", _rec(position='Н'))
    v('type — строка', 'record_type_not_integer', 'запись 1: тип не целое', _rec(type='3'))
    v('type 0', 'record_type_range', 'запись 1: тип 0 вне 1..21 для W', _rec(type=0))
    v('type 22 у W', 'record_type_range', 'запись 1: тип 22 вне 1..21 для W', _rec(type=22))
    v('type 13 у N', 'record_type_range', 'запись 5: тип 13 вне 1..12 для N', lambda d: d['elements'][4].update(type=13))
    v('type 11 у f', 'record_type_range', 'запись 6: тип 11 вне 1..10 для f', lambda d: d['elements'][5].update(type=11))
    v('selected — *', 'record_bad_selected', 'запись 1: selected не true и не false', _rec(selected='*'))
    v('params — строка', 'record_params_not_strings', 'запись 1: params не массив строк', _rec(params='2'))
    v('параметр — число JSON', 'record_params_not_strings', 'запись 1: params не массив строк', _rec(params=[2]))
    v('21 параметр', 'record_too_many_params', 'запись 1: больше 20 параметров', _rec(params=['1'] * 21))
    v('параметр 17 знаков', 'record_param_long', 'запись 1: параметр 2 длиннее 16 знаков', _rec(params=['1', '1' * 17]))
    for bad in ('1,5', '+5', ' 1', '1 ', '1\n', 'e3', '.', '-', '1e', '1.2.3', 'inf', 'NaN', 'nan', '1_0', '\uff11', 'E', 'AB', '-A'):
        v(f'параметр {bad!r}', 'record_param_not_number', 'запись 1: параметр 1 не число', _rec(params=[bad]))
    v('параметр — русская В', 'record_param_not_number',
      'запись 1: параметр 1 не число; похоже на русскую «В», нужна латинская', _rec(params=['В']))
    v('параметр 1e400', 'record_param_not_number', 'запись 1: параметр 1 не число', _rec(params=['1e400']), schema=False)
    v('formula — число', 'record_formula_not_string', 'запись 1: формула не строка', _rec(type=21, formula=1))
    v('formula 401 знак', 'record_formula_long', 'запись 1: формула длиннее 400 знаков', _rec(type=21, formula='1' * 401))
    v('formula у типа 3', 'record_formula_extra', 'запись 1: формула у типа 3', _rec(formula='1/p'))
    v('не выбрано f', 'not_selected', 'не выбрано звено f', lambda d: d['elements'][5].update(selected=False))
    v('нет записи z', 'not_selected', 'не выбрано звено z', lambda d: d['elements'].pop())
    v('два выбранных W', 'many_selected', 'выбрано несколько звеньев W',
      lambda d: d['elements'].append({'position': 'W', 'type': 1, 'selected': True}))
    # JSON CONTROL 2: таблица М-V-012
    c2('version 2', 'version_newer', 'версия 2 новее программы', _set(version=2))
    c2('нет version', 'version_not_integer', 'version не целое', lambda d: d.pop('version'))
    c2('elements пуст', 'no_records', 'нет записей', _set(elements=[]))
    c2('запись не объект', 'record_not_object', 'запись 1: не объект', lambda d: d['elements'].insert(0, 1))
    c2('name WW', 'record_bad_name', "запись 1: имя 'WW'", _rec(name='WW'))
    c2('name Q', 'record_bad_letter', "запись 1: буква 'Q' не из WRHGNfgvz", _rec(name='Q'))
    c2('type 3.5', 'record_type_not_integer', 'запись 1: тип не целое', _rec(type=3.5))
    c2('type 22', 'record_type_range', 'запись 1: тип 22 вне 1..21 для W', _rec(type=22))
    c2('sel x', 'record_bad_sel', 'запись 1: Sel не "*" и не " "', _rec(sel='x'))
    c2('params — объект', 'record_params_not_strings', 'запись 1: params не массив строк', _rec(params={}))
    c2('21 параметр', 'record_too_many_params', 'запись 1: больше 20 параметров', _rec(params=[''] * 21))
    c2('параметр 17 знаков', 'record_param_long', 'запись 1: параметр 1 длиннее 16 знаков', _rec(params=['1' * 17]))
    c2('параметр 1.5x', 'record_param_not_number', 'запись 1: параметр 1 не число', _rec(params=['1.5x']))
    c2('formula — null', 'record_formula_not_string', 'запись 1: формула не строка', _rec(type=21, formula=None))
    c2('formula 401 знак', 'record_formula_long', 'запись 1: формула длиннее 400 знаков', _rec(type=21, formula='p' * 401))
    c2('не выбрано W', 'not_selected', 'не выбрано звено W', _rec(sel=' '))

    # .vrt: таблица М-V-012
    def line(i, text, at=1):
        def change(lines):
            lines[i] = lines[i][:at - 1] + text + lines[i][at - 1 + len(text):]
        return change
    vrt('только пустые строки', 'no_records', 'нет записей', lambda s: s.__setitem__(slice(None), ['', '   ', '\t']))
    vrt('короткая строка', 'record_short', 'запись 10: короче 4 знаков', lambda s: s.append('xW'))
    vrt('байт 0x98', 'record_short', 'запись 10: короче 4 знаков', lambda s: s.append('\x98'))
    vrt('0x98 вместо Sel', 'record_bad_sel', 'запись 1: Sel не "*" и не " "', line(0, '\x98'))
    vrt('буква Q', 'record_bad_letter', "запись 2: буква 'Q' не из WRHGNfgvz", line(1, 'Q', 2))
    vrt('русская буква Н', 'record_bad_letter',
        "запись 3: буква 'Н' не из WRHGNfgvz; похоже на русскую «Н», нужна латинская", line(2, '\xcd', 2))
    vrt('табуляция в типе', 'record_type_not_number', 'запись 1: тип не число', line(0, '\t1', 3))
    vrt('неразрывный пробел у значения', 'record_param_not_number', 'запись 1: параметр 1 не число', line(0, '\xa01.5', 5))
    vrt('тип «1 »', 'record_type_not_number', 'запись 1: тип не число', line(0, '1 ', 3))
    vrt('тип +1', 'record_type_not_number', 'запись 1: тип не число', line(0, '+1', 3))
    vrt('тип 22', 'record_type_range', 'запись 1: тип 22 вне 1..21 для W', line(0, '22', 3))
    vrt('тип 00', 'record_type_range', 'запись 1: тип 0 вне 1..21 для W', line(0, '00', 3))
    vrt('Sel = x', 'record_bad_sel', 'запись 1: Sel не "*" и не " "', line(0, 'x'))
    vrt('параметр 1.5x', 'record_param_not_number', 'запись 1: параметр 3 не число', line(0, '1.5x', 21))
    vrt('параметр 1e400', 'record_param_not_number', 'запись 1: параметр 20 не число', line(0, '1e400', 157))
    vrt('не выбрано f', 'not_selected', 'не выбрано звено f', line(5, ' '))
    vrt('JSON с расширением .vrt', 'version_not_integer', 'version не целое',
        lambda s: s.__setitem__(slice(None), ['{"format": "CONTROL 2 variant"}']))
    return out


def skipped():
    """Негодные снимки: файл открывается без них (variant-v3, раздел 3.1). warnings — что сказано, path — какое поле
    неверно, kept — сколько снимков прочитано, schema — отвергает ли файл схема."""
    out = []
    many = 'снимки прочитаны не все: snapshots не список до 19 снимков'

    def add(name, change, path, kept, *warnings, schema=True):
        out.append({'name': name, 'text': _changed(base(), change), 'path': path, 'kept': kept, 'warnings': list(warnings),
                    'schema': schema})

    def shot(name, change, path, schema=True):
        def second(d):
            own = _snapshot()
            change(own)
            d['snapshots'] = [_snapshot(), own, _snapshot()]
        add(name, second, f'/snapshots/1{path}', 2, 'снимок 2 не прочитан: данные неверны', schema=schema)

    add('snapshots — объект', _set(snapshots={}), '/snapshots', 0, many)
    add('20 снимков', _set(snapshots=[_snapshot()] * 20), '/snapshots/19', 19, many)
    add('снимок — строка', _set(snapshots=['x']), '/snapshots/0', 0, 'снимок 1 не прочитан: данные неверны')
    shot('нет params', lambda s: s.pop('params'), '/params')
    shot('нет elements', lambda s: s.pop('elements'), '/elements')
    shot('параметр 1,5 в звене', lambda s: s['elements'][0].update(params=['1,5']), '/elements/0/params/0')
    shot('не выбрано W', lambda s: s['elements'][0].update(selected=False), '/elements')
    shot('order — r', _set(order='r'), '/order')
    for name, value in (('0', 0), ('20', 20), ('строка', '1')):
        shot('slot — ' + name, _set(slot=value), '/slot')
    for key, value, path in (('mode', '1.1', ''), ('pade', 3, ''), ('pade', 12, ''), ('step', '0', ''),
                             ('step', '0.00e5', ''), ('step', '-1', ''), ('step', '', ''), ('openNyquist', 'H', ''),
                             ('openBode', None, ''), ('openSystem', '', ''), ('timeTo', '0', ''), ('timeTo', 'A', ''),
                             ('locusA', {'from': '', 'to': '1', 'step': '1'}, '/from'),
                             ('locusA', {'from': '0', 'to': '1'}, '/step'),
                             ('locusA', {'from': '0', 'to': '1', 'step': '0'}, '/step'), ('digits', 5, '')):
        shot(f'{key} — {json.dumps(value)}', lambda s, k=key, x=value: s['params'].update({k: x}), f'/params/{key}{path}')
    shot('режим 1.1 и Паде 6', lambda s: s['params'].update(mode='compat11', pade=6), '/params/pade')
    shot('step — 1e-400', lambda s: s['params'].update(step='1e-400'), '/params/step', schema=False)
    family = {'from': '0', 'to': '1', 'step': '1', 'last': '1'}
    shot('family без last', _set(family={'from': '0', 'to': '1', 'step': '1'}), '/family/last')
    shot('family.last — буква', _set(family={**family, 'last': 'B'}), '/family/last')
    shot('family.from длиннее 64', _set(family={**family, 'from': '1' * 65}), '/family/from')
    shot('resume.shifts — дробь', _set(resume={'from': '0', 'to': '1', 'shifts': 1.5, 'nodes': 1}), '/resume/shifts')
    shot('resume — null', _set(resume=None), '/resume')
    return out


def _dumps(value):
    return (json.dumps(value, ensure_ascii=True, indent=1) + '\n').encode('ascii')


def dumps():
    return _dumps(cases())


def dumps_skipped():
    return _dumps(skipped())


if __name__ == '__main__':
    sys.stdout.reconfigure(encoding='utf-8')
    OUT.write_bytes(dumps())
    SKIPPED.write_bytes(dumps_skipped())
    print('записано случаев:', len(cases()), 'и', len(skipped()))
