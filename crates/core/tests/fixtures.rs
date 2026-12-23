//! Сверка с `fixtures/core` (Delphi Extended, метка `v2-delphi-final`) и с
//! точными дробями. Допуски — `docs/testing/tolerances.md`, ПД-1:
//! T = 4u|x| + ρ_вх·S_p + c_n·u_w·S_c. Чувствительность S_p считается
//! центральной разностью в точных дробях (ПД-4), S_c — по таблице 5.1.
//!
//! Сборка системы здесь — тестовый стенд на многочленах ядра: формулы звеньев
//! М-B-010, М-B-011 и М-B-035. Настоящая сборка будет в `tay4-control` (5.2).
// Чтение фикстур — в тесте, не в ядре.
#![allow(clippy::unwrap_used, clippy::panic, clippy::disallowed_methods, missing_docs)]

use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use tay4_core::axis::nice_axis;
use tay4_core::math::{exp10, ldexp};
use tay4_core::pade::{PadeOrder, pade_fraction};
use tay4_core::poly::{Coeff, JwPoly, RBig};
use tay4_core::{Bounded, Dd, Poly, U, U_DD};

/// Единица округления Extended.
const U_EXT: f64 = 1.0 / 18_446_744_073_709_551_616.0;

fn json(path: &str) -> Value {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    serde_json::from_str(&fs::read_to_string(root.join(path)).unwrap()).unwrap()
}

/// Точное значение hex80: знак и порядок (2 байта), мантисса с явной единицей.
fn hex80(s: &str) -> RBig {
    let head = u16::from_str_radix(&s[..4], 16).unwrap();
    let mantissa = RBig::from(u64::from_str_radix(&s[4..], 16).unwrap());
    let shift = i32::from(head & 0x7FFF) - 16383 - 63;
    let v = mantissa * RBig::from(2).pow(shift as isize);
    if head & 0x8000 != 0 { -v } else { v }
}

fn exact(x: f64) -> RBig {
    RBig::try_from(x).unwrap()
}

fn f(x: &RBig) -> f64 {
    x.to_f64().value()
}

/// Значения величины окна: (аргумент, точное число).
fn values(doc: &Value, window: &str, quantity: &str) -> Vec<(String, RBig)> {
    let row = doc["values"].as_array().unwrap().iter();
    let row = row.clone().find(|r| r["window"] == window && r["quantity"] == quantity).unwrap();
    let text = |v: &Value| v.as_str().unwrap().to_owned();
    let args = row["args"].as_array().unwrap().iter().map(text);
    args.zip(row["hex80"].as_array().unwrap().iter().map(|h| hex80(h.as_str().unwrap()))).collect()
}

type P<T> = Poly<T>;
/// Числитель и знаменатель.
type Pair<T> = (P<T>, P<T>);
/// Дробь Паде по запаздыванию.
type Delay<'a, T> = &'a dyn Fn(&T) -> Pair<T>;

/// Числитель и знаменатель звена вместе с дробью Паде.
fn element<T: Coeff>(kind: u64, v: &[T], pade: Delay<'_, T>) -> Pair<T> {
    let mul = |a: &T, b: &T| a.try_mul(b).unwrap();
    let add = |a: &T, b: &T| a.try_add(b).unwrap();
    let two = add(&T::one(), &T::one());
    let poly = |c: Vec<T>| Poly::new(c).unwrap();
    let (zero, one) = (T::zero(), T::one());
    let (n, d, tau) = match kind {
        1 => (vec![v[0].clone()], vec![one], None),
        2 => {
            let n0 = add(&mul(&v[0], &v[3]), &v[2]);
            let n1 = add(&v[0], &mul(&v[1], &v[3]));
            (vec![n0, n1, v[1].clone()], vec![v[3].clone(), one, zero], None)
        }
        3 => (vec![v[0].clone()], vec![v[1].clone(), one], None),
        4 => {
            let d = vec![mul(&v[2], &v[3]), add(&v[2], &v[3]), one, zero];
            (vec![mul(&v[0], &v[1]), v[0].clone()], d, Some(&v[4]))
        }
        5 => {
            let d = vec![mul(&v[2], &v[3]), add(&v[2], &v[3]), one];
            (vec![v[0].clone()], d, Some(&v[1]))
        }
        6 => (vec![mul(&v[0], &v[1]), v[0].clone()], vec![one, zero], None),
        7 => {
            let n0 = mul(&v[0], &mul(&v[2], &v[3]));
            let n1 = mul(&v[0], &add(&v[2], &v[3]));
            (vec![n0, n1, v[0].clone()], vec![v[1].clone(), one, zero], None)
        }
        8 => {
            let (t, t1, l) = (&v[1], &v[2], &v[3]);
            let damp = mul(&two, &mul(l, t1));
            let sq = mul(t1, t1);
            let d = vec![mul(&sq, t), add(&sq, &mul(&damp, t)), add(t, &damp), one, zero];
            (vec![v[0].clone()], d, Some(&v[4]))
        }
        9 => {
            let (t3, t4, l) = (&v[4], &v[5], &v[6]);
            let damp = mul(&two, &mul(l, t4));
            let sq = mul(t4, t4);
            let n0 = mul(&v[0], &mul(&v[2], &v[3]));
            let n1 = mul(&v[0], &add(&v[2], &v[3]));
            let d = vec![mul(&sq, t3), add(&sq, &mul(&damp, t3)), add(t3, &damp), one];
            (vec![n0, n1, v[0].clone()], d, Some(&v[1]))
        }
        10 => (vec![one], vec![v[0].clone(), T::one()], None),
        11 => (vec![one, zero], vec![v[0].clone(), T::one()], None),
        12 => (v[1..10].iter().map(|b| mul(&v[0], b)).collect(), v[10..].to_vec(), None),
        _ => panic!("тип {kind} в наборе core не встречается"),
    };
    let (n, d) = (poly(n), poly(d));
    match tau.filter(|t| !t.is_zero()) {
        Some(t) => {
            let (en, ed) = pade(t);
            (n.mul(&en).unwrap().trim(), d.mul(&ed).unwrap().trim())
        }
        None => (n.trim(), d.trim()),
    }
}

/// Вход варианта: тип и параметры звеньев W, R, H, G.
struct System {
    links: [(u64, Vec<f64>); 4],
    pade: PadeOrder,
    open_x: bool,
}

impl System {
    fn load(id: &str) -> Self {
        let doc = json("variants.json");
        let v = doc["variants"].as_array().unwrap().iter();
        let v = v.clone().find(|v| v["id"] == id).unwrap();
        let link = |name: &str, default: f64| {
            let e = &v["elements"][name];
            let Some(kind) = e["type"].as_u64() else { return (1, vec![default]) };
            let p = e["params"].as_array().unwrap().iter();
            (kind, p.map(|x| x.as_str().unwrap().parse().unwrap()).collect())
        };
        Self {
            links: [link("W", 1.0), link("R", 1.0), link("H", 1.0), link("G", 0.0)],
            pade: PadeOrder::try_from(v["pade"].as_u64().unwrap() as u32).unwrap(),
            open_x: v["openpt"] == 2,
        }
    }

    fn params(&self) -> Vec<f64> {
        self.links.iter().flat_map(|(_, p)| p.iter().copied()).collect()
    }

    fn links<T: Coeff>(&self, params: &[T], pade: Delay<'_, T>) -> Vec<Pair<T>> {
        let mut rest = params;
        let mut out = Vec::new();
        for (kind, p) in &self.links {
            let (head, tail) = rest.split_at(p.len());
            out.push(element(*kind, head, pade));
            rest = tail;
        }
        out
    }

    /// Числитель и знаменатель Wраз, D и P_f на точных дробях.
    fn exact(&self, params: &[RBig]) -> [P<RBig>; 4] {
        let a = self.pade.coeffs();
        let pade = |tau: &RBig| {
            let q = |tau: RBig| {
                let c = a.iter().enumerate().map(|(k, &a)| exact(a) * tau.pow(k as isize)).rev();
                Poly::new(c.collect()).unwrap()
            };
            (q(-tau.clone()), q(tau.clone()))
        };
        let l = self.links(params, &pade);
        let mul = |f: [&P<RBig>; 4]| Poly::product(&f.map(Clone::clone)).unwrap();
        self.assemble(&l, mul, |a, b| a.add(b).unwrap())
    }

    /// То же ядром: double-double с мажорантой.
    fn bounded(&self) -> [Bounded; 4] {
        let params: Vec<Dd> = self.params().into_iter().map(Dd::from).collect();
        let pade = |tau: &Dd| {
            let f = pade_fraction(self.pade, tau.to_f64()).unwrap();
            (f.num, f.den)
        };
        let l = self.links(&params, &pade);
        let l: Vec<_> = l.into_iter().map(|(n, d)| (n.into(), d.into())).collect();
        self.assemble(&l, |f| Bounded::product(&f).unwrap(), |a, b| a.add(b).unwrap())
    }

    /// М-B-035…039: [числитель Wраз, знаменатель Wраз, D, P_f].
    fn assemble<Q: Clone>(
        &self,
        l: &[(Q, Q)],
        mul: impl Fn([&Q; 4]) -> Q,
        add: impl Fn(&Q, &Q) -> Q,
    ) -> [Q; 4] {
        let [(nw, dw), (nr, dr), (nh, dh), (ng, dg)] = l else {
            panic!("звеньев четыре")
        };
        let p0 = mul([dr, dw, dh, dg]);
        let pg = mul([nr, ng, dh, dw]);
        let ph = mul([nr, nw, nh, dg]);
        let pf = mul([nr, nw, dg, dh]);
        let d = add(&add(&p0, &pg), &ph);
        if self.open_x { [add(&ph, &pg), p0, d, pf] } else { [ph, add(&p0, &pg), d, pf] }
    }

    /// Точные многочлены при параметрах, сдвинутых по одному на ±10⁻²⁰.
    fn shifted(&self) -> Vec<[[P<RBig>; 4]; 2]> {
        let base: Vec<RBig> = self.params().into_iter().map(exact).collect();
        let shift = RBig::from_parts(1.into(), 10_u8.into()).pow(20);
        let one = |i: usize, k: RBig| {
            let mut p = base.clone();
            p[i] = &p[i] * (RBig::ONE + k);
            self.exact(&p)
        };
        (0..base.len()).map(|i| [one(i, shift.clone()), one(i, -shift.clone())]).collect()
    }
}

/// Коэффициент с номером k от старшей степени `n` (короткие дополнены нулями).
fn coeff(p: &P<RBig>, n: usize, k: usize) -> RBig {
    (k + p.degree()).checked_sub(n).map_or(RBig::ZERO, |i| p.coeffs()[i].clone())
}

const NAMES: [&str; 4] = ["P13DC", "P14B0", "P1584", "P1658"];

#[test]
fn polynomials_match_exact_and_delphi() {
    let (mut checked, mut worst) = (0, 0.0_f64);
    for id in 1..=10 {
        let system = System::load(&format!("CORE{id:02}"));
        let doc = json(&format!("core/core{id:02}.json"));
        let params: Vec<RBig> = system.params().into_iter().map(exact).collect();
        let (exact_polys, got, shifted) =
            (system.exact(&params), system.bounded(), system.shifted());
        let order = got[2].degree();
        let cn = 8.0 * (order as f64 + 1.0);
        for (q, name) in NAMES.iter().enumerate() {
            let (g, want) = (got[q].poly().to_exact(), values(&doc, "scheme", name));
            assert_eq!(want.len(), order + 1, "CORE{id:02} {name}");
            for (k, (_, delphi)) in want.iter().enumerate() {
                let (x, model) = (coeff(&g, order, k), coeff(&exact_polys[q], order, k));
                let m =
                    (k + got[q].degree()).checked_sub(order).map_or(0.0, |i| got[q].majorant()[i]);
                // Пара А: ядро против точных дробей от тех же f64.
                let err = f(&(&x - &model)).abs();
                assert!(err <= cn * U_DD * m, "CORE{id:02} {name}[{k}]: {err:e}");
                // Пара Б: ядро против Delphi, у которого другой вход и Extended.
                let sp: f64 = shifted
                    .iter()
                    .map(|[a, b]| {
                        f(&(coeff(&a[q], order, k) - coeff(&b[q], order, k))).abs() / 2e-20
                    })
                    .sum();
                let t = 4.0 * U * f(&x).abs() + (U + U_EXT) * sp + cn * (U_DD + U_EXT) * m;
                let err = f(&(&x - delphi)).abs();
                assert!(err <= t, "CORE{id:02} {name}[{k}]: {err:e} > {t:e}");
                worst = worst.max(if t > 0.0 { err / t } else { 0.0 });
                checked += 1;
            }
        }
    }
    // 204 числа — как в контрольной строке М-B-036.
    assert_eq!(checked, 204);
    assert!(worst > 0.0 && worst < 1.0, "{worst}");
}

/// Точное значение многочлена в jω.
fn at_jw(p: &P<RBig>, w: &RBig) -> (RBig, RBig) {
    p.coeffs().iter().fold((RBig::ZERO, RBig::ZERO), |(re, im), a| (a - &im * w, re * w))
}

/// Точное частное двух многочленов в jω.
fn ratio_jw(n: &P<RBig>, d: &P<RBig>, w: &RBig) -> [RBig; 2] {
    let ((a, b), (c, e)) = (at_jw(n, w), at_jw(d, w));
    let q = &c * &c + &e * &e;
    [(&a * &c + &b * &e) / &q, (&b * &c - &a * &e) / &q]
}

#[test]
fn values_on_the_axis_match_delphi() {
    // freq_n — Wраз = P13DC/P14B0, freq_a — Φ = P1658/P1584
    let (mut checked, mut worst) = (0, 0.0_f64);
    for id in 1..=10 {
        let system = System::load(&format!("CORE{id:02}"));
        let doc = json(&format!("core/core{id:02}.json"));
        let (got, shifted) = (system.bounded(), system.shifted());
        let cn = 8.0 * (got[2].degree() as f64 + 1.0);
        for (window, n, d) in [("freq_n", 0, 1), ("freq_a", 3, 2)] {
            let (re, im) = (values(&doc, window, "re"), values(&doc, window, "im"));
            let (jn, jd) = (JwPoly::from(got[n].poly()), JwPoly::from(got[d].poly()));
            for ((lg, re), (_, im)) in re.iter().zip(&im) {
                let w = exp10(lg.parse().unwrap());
                let (vn, vd) = (jn.at(w).unwrap(), jd.at(w).unwrap());
                let z = vn.div(&vd).unwrap().to_complex().unwrap();
                // κ_c = Σ B_P/|P|
                let bound = |b: &Bounded| b.majorant().iter().fold(0.0, |s, m| s * w + m);
                let size = |v: &tay4_core::poly::Scaled| ldexp(v.mantissa().abs(), v.exponent());
                let kappa = bound(&got[n]) / size(&vn) + bound(&got[d]) / size(&vd);
                let (base, step) =
                    (exact(w), exact(w) * RBig::from_parts(1.into(), 10_u8.into()).pow(20));
                let (hi, lo) = (&base + &step, &base - &step);
                let (pn, pd) = (got[n].poly().to_exact(), got[d].poly().to_exact());
                for (part, (x, delphi)) in [(z.re, re), (z.im, im)].into_iter().enumerate() {
                    let diff = |a: [RBig; 2], b: [RBig; 2]| f(&(&a[part] - &b[part])).abs() / 2e-20;
                    let sp: f64 = shifted
                        .iter()
                        .map(|[a, b]| {
                            diff(ratio_jw(&a[n], &a[d], &base), ratio_jw(&b[n], &b[d], &base))
                        })
                        .sum();
                    // ω = 10^x: ошибка exp10 (≤ 2u) и записи x (≤ u·ln 10·|x|)
                    let sw = diff(ratio_jw(&pn, &pd, &hi), ratio_jw(&pn, &pd, &lo));
                    let t = 4.0 * U * x.abs()
                        + (U + U_EXT) * sp
                        + 7.0 * U * sw
                        + cn * (U_DD + U_EXT) * z.abs() * kappa;
                    let err = f(&(exact(x) - delphi)).abs();
                    assert!(err <= t, "CORE{id:02} {window} lg ω = {lg}: {err:e} > {t:e}");
                    worst = worst.max(err / t);
                    checked += 1;
                }
            }
        }
    }
    assert!(checked >= 200 && worst < 1.0, "{checked} {worst}");
}

#[test]
fn m_h_001_nice_axis_matches_delphi() {
    let doc = json("core/niceaxis.json");
    let cases =
        [(-3.0, 2.0), (0.0, 5.0), (-4.37, -0.2), (0.013, 0.02), (-1234.5, 87.1), (2.5, 2.5)];
    let columns = ["org", "step", "max"].map(|q| values(&doc, "axis", q));
    let mut same_bits = 0;
    for (i, (mn, mx)) in cases.into_iter().enumerate() {
        let a = nice_axis(mn, mx).unwrap();
        for (got, column) in [a.org, a.step, a.max].into_iter().zip(&columns) {
            // hex80 хранит число, сохранённое Delphi в Double: перевод точен
            let want = f(&column[i].1);
            same_bits += usize::from(got.to_bits() == want.to_bits());
            // Д-Т после округления: org и step — до 0,01, max — до 0,001
            assert_eq!((1000.0 * got).round(), (1000.0 * want).round(), "{mn}; {mx}");
        }
    }
    // М-H-001: 17 значений из 18 совпадают до бита, кроме org (−4,37; −0,2).
    assert_eq!(same_bits, 17);
}
