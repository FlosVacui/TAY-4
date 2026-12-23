"""Проверка по JSON Schema без внешних пакетов: только те ключевые слова, что есть в schemas/variant-v3.schema.json.

Незнакомое ключевое слово — ошибка, чтобы схема не обогнала проверку молча. Если установлен jsonschema, тест
test_same_verdict_as_jsonschema сверяет обе проверки.
"""
import re

IGNORED = {'$schema', '$id', '$defs', 'title', 'description', 'then', 'minContains', 'maxContains'}


def _is(value, name):
    number = isinstance(value, (int, float)) and not isinstance(value, bool)
    return {'object': isinstance(value, dict), 'array': isinstance(value, list), 'string': isinstance(value, str),
            'boolean': isinstance(value, bool), 'integer': number and value == int(value)}[name]


def _same(a, b):
    return a == b and isinstance(a, bool) == isinstance(b, bool)


def is_valid(value, schema, root=None):
    root = root or schema
    if schema is False:
        return False

    def ok(v, s):
        return is_valid(v, s, root)

    for word, arg in schema.items():
        good = True
        if word in IGNORED:
            continue
        if word == '$ref':
            target = root
            for part in arg.removeprefix('#/').split('/'):
                target = target[part]
            good = ok(value, target)
        elif word == 'type':
            good = _is(value, arg)
        elif word == 'const':
            good = _same(value, arg)
        elif word == 'enum':
            good = any(_same(value, x) for x in arg)
        elif word == 'not':
            good = not ok(value, arg)
        elif word == 'allOf':
            good = all(ok(value, s) for s in arg)
        elif word == 'if':
            good = not ok(value, arg) or ok(value, schema['then'])
        elif word in ('minimum', 'maximum'):
            if _is(value, 'integer') or isinstance(value, float):
                good = value >= arg if word == 'minimum' else value <= arg
        elif word in ('maxLength', 'pattern'):
            if isinstance(value, str):
                good = len(value) <= arg if word == 'maxLength' else re.search(arg, value) is not None
        elif word in ('minItems', 'maxItems', 'items', 'contains'):
            if isinstance(value, list):
                if word == 'items':
                    good = all(ok(x, arg) for x in value)
                elif word == 'contains':
                    good = schema.get('minContains', 1) <= sum(ok(x, arg) for x in value) <= schema.get('maxContains',
                                                                                                        len(value))
                else:
                    good = len(value) >= arg if word == 'minItems' else len(value) <= arg
        elif word in ('required', 'properties', 'additionalProperties'):
            if isinstance(value, dict):
                if word == 'required':
                    good = all(k in value for k in arg)
                elif word == 'properties':
                    good = all(ok(value[k], s) for k, s in arg.items() if k in value)
                else:
                    good = all(ok(x, arg) for k, x in value.items() if k not in schema.get('properties', {}))
        else:
            raise NotImplementedError(f'ключевое слово {word}')
        if not good:
            return False
    return True
