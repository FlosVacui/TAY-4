//! Пара Дормана–Принса 5(4) и плотный вывод (М-F-013, М-F-014).

/// Число стадий.
pub(super) const STAGES: usize = 7;

const fn row<const N: usize>(q: [(f64, f64); N]) -> [f64; N] {
    let mut out = [0.0; N];
    let mut i = 0;
    while i < N {
        out[i] = q[i].0 / q[i].1;
        i += 1;
    }
    out
}

const Z: (f64, f64) = (0.0, 1.0);

/// Дроби таблицы: числитель и знаменатель точны в f64.
pub(super) const C_Q: [(f64, f64); 7] =
    [Z, (1.0, 5.0), (3.0, 10.0), (4.0, 5.0), (8.0, 9.0), (1.0, 1.0), (1.0, 1.0)];
pub(super) const A_Q: [[(f64, f64); 6]; 7] = [
    [Z, Z, Z, Z, Z, Z],
    [(1.0, 5.0), Z, Z, Z, Z, Z],
    [(3.0, 40.0), (9.0, 40.0), Z, Z, Z, Z],
    [(44.0, 45.0), (-56.0, 15.0), (32.0, 9.0), Z, Z, Z],
    [(19372.0, 6561.0), (-25360.0, 2187.0), (64448.0, 6561.0), (-212.0, 729.0), Z, Z],
    [(9017.0, 3168.0), (-355.0, 33.0), (46732.0, 5247.0), (49.0, 176.0), (-5103.0, 18656.0), Z],
    [(35.0, 384.0), Z, (500.0, 1113.0), (125.0, 192.0), (-2187.0, 6784.0), (11.0, 84.0)],
];
/// b⁽⁵⁾ − b⁽⁴⁾: разность пары считается по весам, а не вычитанием решений.
pub(super) const E_Q: [(f64, f64); 7] = [
    (71.0, 57600.0),
    Z,
    (-71.0, 16695.0),
    (71.0, 1920.0),
    (-17253.0, 339_200.0),
    (22.0, 525.0),
    (-1.0, 40.0),
];
pub(super) const D_Q: [(f64, f64); 7] = [
    (-12_715_105_075.0, 11_282_082_432.0),
    Z,
    (87_487_479_700.0, 32_700_410_799.0),
    (-10_690_763_975.0, 1_880_347_072.0),
    (701_980_252_875.0, 199_316_789_632.0),
    (-1_453_857_185.0, 822_651_844.0),
    (69_997_945.0, 29_380_423.0),
];

pub(super) const C: [f64; 7] = row(C_Q);
pub(super) const A: [[f64; 6]; 7] =
    [row(A_Q[0]), row(A_Q[1]), row(A_Q[2]), row(A_Q[3]), row(A_Q[4]), row(A_Q[5]), row(A_Q[6])];
pub(super) const E: [f64; 7] = row(E_Q);
pub(super) const D: [f64; 7] = row(D_Q);

/// h·Σ wᵢ·kᵢⱼ по стадиям с ненулевым весом; стадии лежат в `k` подряд по n
/// чисел. Сумма — слева направо.
#[inline]
fn combine<const S: usize>(w: &[f64; S], h: f64, k: &[f64], out: &mut [f64]) {
    let mut used = [(0.0, 0); S];
    let mut count = 0;
    for (s, &a) in w.iter().enumerate() {
        if a != 0.0 {
            used[count] = (a, s);
            count += 1;
        }
    }
    match count {
        1 => fused::<1>(&used, h, k, out),
        2 => fused::<2>(&used, h, k, out),
        3 => fused::<3>(&used, h, k, out),
        4 => fused::<4>(&used, h, k, out),
        5 => fused::<5>(&used, h, k, out),
        _ => fused::<6>(&used, h, k, out),
    }
}

/// Один проход по координатам: стадий ровно `M`.
#[inline]
fn fused<const M: usize>(used: &[(f64, usize)], h: f64, k: &[f64], out: &mut [f64]) {
    let n = out.len();
    let mut rows: [(f64, &[f64]); M] = [(0.0, &[]); M];
    for (row, &(a, s)) in rows.iter_mut().zip(used) {
        *row = (a, &k[s * n..(s + 1) * n]);
    }
    for (i, o) in out.iter_mut().enumerate() {
        let mut sum = 0.0;
        for (a, x) in &rows {
            sum += a * x[i];
        }
        *o = h * sum;
    }
}

/// Приращение состояния перед стадией `s`: h·Σ a_sj·k_j (при s = 6 — всего шага).
#[inline]
pub(super) fn increment(s: usize, h: f64, k: &[f64], out: &mut [f64]) {
    combine(&A[s], h, k, out);
}

/// h·Σ (b⁽⁵⁾ᵢ − b⁽⁴⁾ᵢ)·kᵢ — вектор оценки ошибки.
#[inline]
pub(super) fn error_vector(h: f64, k: &[f64], out: &mut [f64]) {
    combine(&E, h, k, out);
}

/// Коэффициенты плотного вывода r₂…r₅, подряд по n чисел. М-F-014.
pub(super) fn dense_coeffs(h: f64, y0: &[f64], y1: &[f64], k: &[f64], r: &mut [f64]) {
    let n = y0.len();
    let (r2, rest) = r.split_at_mut(n);
    let (r3, rest) = rest.split_at_mut(n);
    let (r4, r5) = rest.split_at_mut(n);
    combine(&D, h, k, r5);
    for i in 0..n {
        r2[i] = y1[i] - y0[i];
        r3[i] = h * k[i] - r2[i];
        r4[i] = r2[i] - h * k[6 * n + i] - r3[i];
    }
}

/// Плотный вывод на принятой пробе. М-F-014.
#[derive(Clone, Copy)]
pub(super) struct Dense<'a> {
    pub(super) t: f64,
    pub(super) t1: f64,
    pub(super) h: f64,
    pub(super) y0: &'a [f64],
    pub(super) y1: &'a [f64],
    pub(super) r: &'a [f64],
}

impl Dense<'_> {
    /// P(θ); на концах — ровно принятые состояния.
    pub(super) fn at(&self, theta: f64, out: &mut [f64]) {
        if theta <= 0.0 {
            out.copy_from_slice(self.y0);
            return;
        }
        if theta >= 1.0 {
            out.copy_from_slice(self.y1);
            return;
        }
        let n = self.y0.len();
        let q = 1.0 - theta;
        let (y0, out) = (&self.y0[..n], &mut out[..n]);
        let part = |i: usize| &self.r[i * n..(i + 1) * n];
        let [ra, rb, rc, rd] = [part(0), part(1), part(2), part(3)];
        for i in 0..n {
            let [a, b, c, d] = [ra[i], rb[i], rc[i], rd[i]];
            out[i] = y0[i] + theta * (a + q * (b + theta * (c + q * d)));
        }
    }

    /// Время при данном θ.
    pub(super) fn time(&self, theta: f64) -> f64 {
        if theta >= 1.0 { self.t1 } else { self.t + theta * self.h }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::poly::RBig;

    fn q((a, b): (f64, f64)) -> RBig {
        RBig::try_from(a).unwrap() / RBig::try_from(b).unwrap()
    }

    fn sum(row: impl IntoIterator<Item = RBig>) -> RBig {
        row.into_iter().fold(RBig::ZERO, |a, b| a + b)
    }

    #[test]
    fn m_f_013_exact_tableau() {
        for (row, c) in A_Q.iter().zip(C_Q) {
            assert_eq!(sum(row.map(q)), q(c));
        }
        // b⁽⁴⁾ из спецификации; b⁽⁵⁾ — последняя строка и ноль.
        let b4 = [
            (5179.0, 57600.0),
            Z,
            (7571.0, 16695.0),
            (393.0, 640.0),
            (-92097.0, 339_200.0),
            (187.0, 2100.0),
            (1.0, 40.0),
        ]
        .map(q);
        let b5: Vec<RBig> = A_Q[6].map(q).into_iter().chain([RBig::ZERO]).collect();
        assert_eq!((sum(b4.clone()), sum(b5.clone())), (RBig::ONE, RBig::ONE));
        for i in 0..7 {
            assert_eq!(&b5[i] - &b4[i], q(E_Q[i]), "{i}");
        }
        // Условия порядка Σ bᵢcᵢᵏ = 1/(k + 1): до k = 4 у пятого, до 3 у четвёртого.
        let moment = |b: &[RBig], k: usize| {
            sum(b.iter().zip(C_Q).map(|(b, c)| (0..k).fold(b.clone(), |p, _| p * q(c))))
        };
        let want = |k: usize| RBig::ONE / RBig::from(k + 1);
        assert!((0..5).all(|k| moment(&b5, k) == want(k)));
        assert!((0..4).all(|k| moment(&b4, k) == want(k)) && moment(&b4, 4) != want(4));
        // Плотный вывод: поправка r₅ не меняет степеней до третьей.
        let d = D_Q.map(q);
        assert!((0..3).all(|k| moment(&d, k) == RBig::ZERO));
    }

    /// Проба шага h = 1 от y для одной координаты: y⁽⁵⁾, ошибка, стадии.
    fn step(f: impl Fn(f64, f64) -> f64, y: f64) -> (f64, f64, [f64; 7]) {
        let mut k = [0.0; 7];
        k[0] = f(0.0, y);
        let mut last = y;
        for s in 1..STAGES {
            let mut inc = [0.0];
            increment(s, 1.0, &k[..s], &mut inc);
            last = y + inc[0];
            k[s] = f(C[s], last);
        }
        let mut e = [0.0];
        error_vector(1.0, &k, &mut e);
        (last, e[0], k)
    }

    #[test]
    fn m_f_013_trial_step() {
        let (y, e, _) = step(|_, y| y, 1.0);
        assert!((y - 1631.0 / 600.0).abs() < 1e-15);
        // y⁽⁵⁾ − y⁽⁴⁾ через условия порядка: разность пары на экспоненте.
        assert!(e.abs() / 1e-9 > 1.0 && e.abs() < 2e-3, "{e}");
    }

    #[test]
    fn m_f_014_cubic_is_exact() {
        let (y1, _, k) = step(|t, _| 3.0 * t * t, 0.0);
        let mut r = [0.0; 4];
        dense_coeffs(1.0, &[0.0], &[y1], &k, &mut r);
        let p = Dense { t: 2.0, t1: 3.0, h: 1.0, y0: &[0.0], y1: &[y1], r: &r };
        let at = |x: f64| {
            let mut out = [0.0];
            p.at(x, &mut out);
            out[0]
        };
        assert!((at(0.5) - 0.125).abs() < 1e-15);
        for i in 0..=32 {
            let x = f64::from(i) / 32.0;
            assert!((at(x) - x * x * x).abs() < 1e-15);
        }
        // P′(1/2) = 3/4: у кубики центральная разность ошибается ровно на d².
        let d = 1.0 / 1024.0;
        assert!(((at(0.5 + d) - at(0.5 - d)) / (2.0 * d) - d * d - 0.75).abs() < 1e-12);
        assert_eq!((at(0.0), at(1.0)), (0.0, y1));
        assert_eq!((p.time(0.0), p.time(0.5), p.time(1.0)), (2.0, 2.5, 3.0));
    }

    #[test]
    fn m_f_014_end_slopes_are_the_stages() {
        // Две координаты: вторая — настоящая, первая стоит на месте.
        let (y1, _, k) = step(|t, y| t - y * y, 0.7);
        let k2: Vec<f64> = k.iter().flat_map(|&x| [0.0, x]).collect();
        let mut r = [0.0; 8];
        dense_coeffs(1.0, &[5.0, 0.7], &[5.0, y1], &k2, &mut r);
        let p = Dense { t: 0.0, t1: 1.0, h: 1.0, y0: &[5.0, 0.7], y1: &[5.0, y1], r: &r };
        let d = 1e-6;
        let mut out = [0.0; 2];
        p.at(d, &mut out);
        assert!(out[0] == 5.0 && ((out[1] - 0.7) / d - k[0]).abs() < 1e-5);
        p.at(1.0 - d, &mut out);
        assert!(out[0] == 5.0 && ((y1 - out[1]) / d - k[6]).abs() < 1e-5);
    }
}
