"""Точность Горнера (p+1)^60 в jω у трёх double-double (п. 4): своя
реализация, twofloat, xprec. Читает файл значений программы ddcheck и
сравнивает с (1 + jω)^60 в mpmath (200 бит). Ошибка — |z − z*|/|z*|.

    python scripts/ddcheck_ref.py <файл значений>
"""
import sys
from fractions import Fraction

from mpmath import mp, mpc, mpf

mp.prec = 200


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    worst = {"own": 0.0, "twofloat": 0.0, "xprec": 0.0, "f64(hi)": 0.0, "own, М-B-006 с порядком": 0.0}
    n = 0
    for line in open(sys.argv[1], encoding="utf-8"):
        v = [float(x) for x in line.split()]
        w = mpf(v[0])
        exact = (mpc(1, w)) ** 60
        for name, off in (("own", 1), ("twofloat", 5), ("xprec", 9)):
            re = mpf(v[off]) + mpf(v[off + 1])
            im = mpf(v[off + 2]) + mpf(v[off + 3])
            err = abs(mpc(re, im) - exact) / abs(exact)
            worst[name] = max(worst[name], float(err))
        hi = mpc(mpf(v[1]), mpf(v[3]))
        worst["f64(hi)"] = max(worst["f64(hi)"], float(abs(hi - exact) / abs(exact)))
        if len(v) >= 18:
            m = mpc(mpf(v[13]) + mpf(v[14]), mpf(v[15]) + mpf(v[16])) * mpf(2) ** int(v[17])
            worst["own, М-B-006 с порядком"] = max(worst["own, М-B-006 с порядком"], float(abs(m - exact) / abs(exact)))
        n += 1
    print(f"частот {n}; наибольшая относительная ошибка:")
    for k, e in worst.items():
        print(f"  {k}: {e:.3g}")


if __name__ == "__main__":
    main()
