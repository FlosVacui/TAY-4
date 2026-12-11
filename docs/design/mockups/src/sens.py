"""Оценка концепций 3.3 и чувствительность к весам (раздел 7.6 3.3-concepts.md).
Перенормировка: вес выбранного критерия меняется на d процентных пунктов (не ниже 0),
остальные веса умножаются на общий множитель так, чтобы сумма снова была 100 %.
Запуск: python docs/design/mockups/src/sens.py"""
import sys

CRIT = ['Пути UC', 'Плотность', 'Доступность', 'Обучаемость', 'Применимость']
BASE = [25, 15, 20, 20, 20]
SCORES = {'А': [3, 5, 2, 3, 4], 'Б': [4, 3, 5, 4, 5], 'В': [4, 2, 5, 5, 3], 'Итоговая': [5, 4, 5, 4, 5]}


def total(w):
    return {k: sum(a * b for a, b in zip(v, w)) / sum(w) for k, v in SCORES.items()}


def shifted(i, d):
    wi = min(100, max(0, BASE[i] + d)); rest = 100 - BASE[i]
    return [wi if j == i else BASE[j] * (100 - wi) / rest for j in range(5)]


def row(name, r):
    best = max(r, key=r.get)
    return f'| {name} | ' + ' | '.join(f'{r[k]:.2f}'.replace('.', ',') for k in SCORES) + f' | {best} |'


if __name__ == '__main__':
    if hasattr(sys.stdout, 'reconfigure'):
        sys.stdout.reconfigure(encoding='utf-8')
    print('| Веса | ' + ' | '.join(SCORES) + ' | Лучшая |\n|---|' + '---|' * (len(SCORES) + 1))
    print(row('Базовые (25/15/20/20/20)', total(BASE)))
    print(row('Все равны', total([20] * 5)))
    lo = {k: 9 for k in SCORES}; hi = {k: 0 for k in SCORES}; wins = {}
    for i in range(5):
        for d in (10, -10):
            r = total(shifted(i, d)); b = max(r, key=r.get); wins[b] = wins.get(b, 0) + 1
            for k in r: lo[k] = min(lo[k], r[k]); hi[k] = max(hi[k], r[k])
    print('| Любой вес ±10 п. п. (10 случаев) | ' + ' | '.join(f'{lo[k]:.2f}…{hi[k]:.2f}'.replace('.', ',') for k in SCORES) + ' | ' + ', '.join(f'{k}: {v}' for k, v in wins.items()) + ' |')
    for i, c in enumerate(CRIT):
        w = [10] * 5; w[i] = 60
        print(row(f'{c} 60 %, остальные по 10 %', total(w)))
    print('\nБез итоговой:')
    for name, w in [('базовые', BASE), ('равные', [20] * 5)] + [(f'{c} 60 %', [60 if j == i else 10 for j in range(5)]) for i, c in enumerate(CRIT)]:
        r = {k: v for k, v in total(w).items() if k != 'Итоговая'}; print(name, max(r, key=r.get))
