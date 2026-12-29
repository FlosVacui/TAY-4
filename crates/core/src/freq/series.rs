//! Ряды Тейлора многочлена и экспоненты на оси jω.
//!
//! Внутренний блок: на нём стоят проверка диском (М-E-006), поиск частот
//! (М-E-010) и кратности (`e_freq.md`, §8). Значение в точке — тот же ряд из
//! одного члена: у значения, производных и мажоранты один путь счёта.

use crate::complex::{Complex, ComplexDd, Cx, Real};
use crate::dd::Dd;
use crate::math::{cos, exponent, ldexp, sin};
use crate::poly::Bounded;

/// 2π в double-double.
pub(super) const TWO_PI: Dd = Dd::raw(core::f64::consts::TAU, 2.449_293_598_294_706_4e-16);
/// π/2 в double-double.
pub(super) const HALF_PI: Dd = Dd::raw(core::f64::consts::FRAC_PI_2, 6.123_233_995_736_766e-17);

/// 1/k! для k = 2…27.
const INV_FACTORIAL: [Dd; 26] = [
    Dd::raw(0.5, 0.0),
    Dd::raw(0.166_666_666_666_666_66, 9.251_858_538_542_97e-18),
    Dd::raw(0.041_666_666_666_666_664, 2.312_964_634_635_742_7e-18),
    Dd::raw(0.008_333_333_333_333_333, 1.156_482_317_317_871_4e-19),
    Dd::raw(0.001_388_888_888_888_889, -5.300_543_954_373_577e-20),
    Dd::raw(0.000_198_412_698_412_698_4, 1.720_955_829_342_070_5e-22),
    Dd::raw(2.480_158_730_158_73e-5, 2.151_194_786_677_588_2e-23),
    Dd::raw(2.755_731_922_398_589_3e-6, -1.858_393_274_046_472e-22),
    Dd::raw(2.755_731_922_398_589e-7, 2.376_771_462_225_029_7e-23),
    Dd::raw(2.505_210_838_544_172e-8, -1.448_814_070_935_912e-24),
    Dd::raw(2.087_675_698_786_81e-9, -1.207_345_059_113_26e-25),
    Dd::raw(1.605_904_383_682_161_3e-10, 1.258_529_458_875_209_8e-26),
    Dd::raw(1.147_074_559_772_972_5e-11, 2.065_551_275_283_074_5e-28),
    Dd::raw(7.647_163_731_819_816e-13, 7.038_728_777_334_53e-30),
    Dd::raw(4.779_477_332_387_385e-14, 4.399_205_485_834_081e-31),
    Dd::raw(2.811_457_254_345_520_6e-15, 1.650_884_273_086_143_3e-31),
    Dd::raw(1.561_920_696_858_622_5e-16, 1.191_067_966_027_375_4e-32),
    Dd::raw(8.220_635_246_624_33e-18, 2.214_189_411_960_426_5e-34),
    Dd::raw(4.110_317_623_312_165e-19, 1.441_297_337_865_952_7e-36),
    Dd::raw(1.957_294_106_339_126_3e-20, -1.364_350_383_008_790_8e-36),
    Dd::raw(8.896_791_392_450_574e-22, -7.911_402_614_872_376e-38),
    Dd::raw(3.868_170_170_630_684e-23, -8.843_177_655_482_344e-40),
    Dd::raw(1.611_737_571_096_118_4e-24, -3.684_657_356_450_976_6e-41),
    Dd::raw(6.446_950_284_384_474e-26, -1.933_040_423_370_346_5e-42),
    Dd::raw(2.479_596_263_224_797_6e-27, -1.295_373_096_476_522_9e-43),
    Dd::raw(9.183_689_863_795_546e-29, 1.430_315_039_678_732_2e-45),
];

/// 2⁵⁰ рад: дальше остаток ωτ по модулю 2π недостоверен. М-B-050.
pub(super) const MAX_PHASE: f64 = 1_125_899_906_842_624.0;

/// Поворот задержки ωτ. Масштаб сомножителей сохраняет точность и при τ около
/// края f64; если результат вне диапазона, — ближайшее f64 или бесконечность.
pub(super) fn turn(tau: Dd, omega: Dd) -> Dd {
    tau.checked_mul(omega).unwrap_or_else(|_| (tau.to_f64() * omega.to_f64()).into())
}

fn inv_factorial(k: usize) -> Dd {
    if k < 2 { Dd::ONE } else { INV_FACTORIAL[k - 2] }
}

/// Членов ряда экспоненты: при |x| ≤ 1 остаток меньше 1/25! ≈ 6,4·10⁻²⁶.
pub(super) const EXP_TERMS: usize = 25;
/// Граница остатка ряда экспоненты при |x| ≤ 1.
pub(super) const EXP_TAIL: f64 = 1.4e-25;

/// Целое число оборотов и остаток x − 2π·k. При |x| ≤ 2⁵⁰ остаток верен до
/// 2⁻⁵³ рад. М-B-050.
pub(super) fn reduce_turns(x: Dd) -> (f64, Dd) {
    let turns = (x / TWO_PI).to_f64().round_ties_even();
    (turns, x - TWO_PI * turns)
}

/// e^(−jx) в double-double.
///
/// Множитель [`crate::tf::delay_factor`] верен до u. В сумме, где слагаемые
/// почти уничтожаются, эта ошибка растёт в κ раз, поэтому здесь синус и косинус
/// считаются рядом: ошибка — 2⁻¹⁰² от единицы и приведение аргумента.
///
/// Модуль — единица при любом x (М-B-050). За 2⁵⁰ на остаток не хватает
/// точности, а ряд от него расходился бы: там берётся f64, и фаза недостоверна.
pub(super) fn unit_phase(x: Dd) -> ComplexDd {
    if x.abs() > MAX_PHASE.into() || !x.is_finite() {
        let x = if x.to_f64().is_finite() { x.to_f64() } else { 0.0 };
        return Complex::new(cos(x), -sin(x)).into();
    }
    let (_, r) = reduce_turns(x);
    let q = (r / HALF_PI).to_f64().round_ties_even();
    let r = r - HALF_PI * q;
    let r2 = -(r * r);
    // |r| ≤ π/4: остаток r²⁸/28! < 2⁻¹⁰⁶
    let tail =
        |from: usize| (0..14).rev().fold(Dd::ZERO, |s, i| s * r2 + inv_factorial(from + 2 * i));
    let (sin, cos) = (r * tail(1), tail(0));
    // e^(−j(r + qπ/2)) = (cos r − j sin r)·(−j)^q; |q| ≤ 2
    match (q as i32).rem_euclid(4) {
        0 => ComplexDd::new(cos, -sin),
        1 => ComplexDd::new(-sin, -cos),
        2 => ComplexDd::new(-cos, sin),
        _ => ComplexDd::new(sin, cos),
    }
}

/// Поле счёта ряда: f64 для быстрой проверки или double-double.
pub(super) trait Field: Real {
    /// Единица ошибки одной операции.
    const UNIT: f64;
    fn from_dd(x: Dd) -> Self;
    fn shifted(self, k: i32) -> Self;
    fn times(self, k: f64) -> Self;
}

impl Field for f64 {
    const UNIT: f64 = crate::U;
    #[inline]
    fn from_dd(x: Dd) -> Self {
        x.to_f64()
    }
    #[inline]
    fn shifted(self, k: i32) -> Self {
        ldexp(self, k)
    }
    #[inline]
    fn times(self, k: f64) -> Self {
        self * k
    }
}

impl Field for Dd {
    const UNIT: f64 = crate::U_DD;
    #[inline]
    fn from_dd(x: Dd) -> Self {
        x
    }
    #[inline]
    fn shifted(self, k: i32) -> Self {
        self.ldexp(k)
    }
    #[inline]
    fn times(self, k: f64) -> Self {
        self * k
    }
}

/// Комплексное число в поле счёта.
pub(super) fn narrow<T: Field>(z: ComplexDd) -> Cx<T> {
    Cx::new(T::from_dd(z.re), T::from_dd(z.im))
}

/// Ряд 2ᵉ·Σ c_k·hᵏ с мажорантой коэффициентов.
#[derive(Clone, Debug)]
pub(super) struct Series<T> {
    pub(super) c: Vec<Cx<T>>,
    /// Мера ошибки коэффициента: ошибка — `m`, умноженная на c_n·u. У
    /// многочлена это сумма модулей слагаемых B_P, у произведения
    /// |ab|·(m_a/|a| + m_b/|b|): относительные ошибки складываются.
    pub(super) m: Vec<f64>,
    pub(super) e: i32,
}

/// Сдвиг порядка дальше этого — ноль: вклад ниже 2⁻¹⁰⁰⁰ от старшего члена.
const DROP: i32 = -1000;

pub(super) fn shift<T: Field>(x: T, k: i32) -> T {
    if k == 0 {
        x
    } else if k < DROP {
        T::ZERO
    } else {
        x.shifted(k)
    }
}

pub(super) fn shift_c<T: Field>(z: Cx<T>, k: i32) -> Cx<T> {
    Cx::new(shift(z.re, k), shift(z.im, k))
}

/// Мера ошибки произведения чисел (модуль, мера). Последнее слагаемое нужно,
/// когда оба модуля меньше своих ошибок; 2¹² ≥ c_n при степени до 400.
pub(super) fn product_error<T: Field>(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.1 + a.1 * b.0 + 4096.0 * T::UNIT * a.1 * b.1
}

impl<T: Field> Series<T> {
    /// Произведение, обрезанное до `len` членов.
    pub(super) fn mul(&self, b: &Self, len: usize) -> Self {
        let n = (self.c.len() + b.c.len() - 1).min(len);
        let mut r = Self { c: vec![Cx::ZERO; n], m: vec![0.0; n], e: self.e + b.e };
        let sizes: Vec<f64> = b.c.iter().map(|z| z.abs()).collect();
        for (i, (x, mx)) in self.c.iter().zip(&self.m).enumerate().take(n) {
            let size = x.abs();
            for (k, (y, my)) in b.c.iter().zip(&b.m).enumerate().take(n - i) {
                r.c[i + k] = r.c[i + k] + *x * *y;
                r.m[i + k] += product_error::<T>((size, *mx), (sizes[k], *my));
            }
        }
        r
    }

    /// Сумма с выравниванием порядка по большему.
    pub(super) fn add(self, b: &Self) -> Self {
        let e = self.e.max(b.e);
        let (da, db) = (self.e - e, b.e - e);
        let n = self.c.len().max(b.c.len());
        let get = |s: &Self, k: usize, d: i32| {
            let c = s.c.get(k).map_or(Cx::ZERO, |&z| shift_c(z, d));
            (c, s.m.get(k).map_or(0.0, |&m| shift(m, d)))
        };
        let (c, m) = (0..n)
            .map(|k| {
                let ((x, mx), (y, my)) = (get(&self, k, da), get(b, k, db));
                (x + y, mx + my)
            })
            .unzip();
        Self { c, m, e }
    }

    /// Тот же ряд с порядком на `-k` больше: мантиссы сдвигаются на k ≤ 0.
    pub(super) fn lowered(mut self, k: i32) -> Self {
        if k != 0 {
            self.c.iter_mut().for_each(|z| *z = shift_c(*z, k));
            self.m.iter_mut().for_each(|m| *m = shift(*m, k));
            self.e -= k;
        }
        self
    }

    /// Умножение на число.
    pub(super) fn scale(mut self, k: Cx<T>) -> Self {
        for z in &mut self.c {
            *z = *z * k;
        }
        self
    }

    /// Модуль коэффициента k в f64; за концом ряда — ноль.
    pub(super) fn abs(&self, k: usize) -> f64 {
        self.c.get(k).map_or(0.0, |z| z.abs())
    }

    /// Направление коэффициента k: комплексное f64.
    pub(super) fn dir(&self, k: usize) -> Complex {
        self.c.get(k).map_or(Complex::ZERO, |z| z.to_f64())
    }
}

/// Ряд e^(−jx·h), `x` = τ·2ˢ, |x| ≤ 1.
pub(super) fn exp_series<T: Field>(x: Dd, len: usize) -> Series<T> {
    let mut power = Dd::ONE;
    let mut c = Vec::with_capacity(len.min(EXP_TERMS));
    for k in 0..len.min(EXP_TERMS) {
        let v = T::from_dd(power * inv_factorial(k));
        c.push(match k % 4 {
            0 => Cx::new(v, T::ZERO),
            1 => Cx::new(T::ZERO, v.negate()),
            2 => Cx::new(v.negate(), T::ZERO),
            _ => Cx::new(T::ZERO, v),
        });
        power = power * x;
    }
    let m = c.iter().map(|z| z.abs()).collect();
    Series { c, m, e: 0 }
}

/// Многочлен с вынесенными порядками коэффициентов, по возрастанию степеней.
#[derive(Clone, Debug)]
pub(super) struct Prep {
    a: Vec<Dd>,
    m: Vec<f64>,
    e: Vec<i32>,
}

impl From<&Bounded> for Prep {
    fn from(p: &Bounded) -> Self {
        let n = p.degree() + 1;
        let mut r =
            Self { a: Vec::with_capacity(n), m: Vec::with_capacity(n), e: Vec::with_capacity(n) };
        for (a, m) in p.poly().coeffs().iter().zip(p.majorant()).rev() {
            let k = exponent(m.max(a.hi().abs())).map_or(0, |k| k + 1);
            r.a.push(a.ldexp(-k));
            r.m.push(ldexp(*m, -k));
            r.e.push(k);
        }
        r
    }
}

impl Prep {
    pub(super) fn degree(&self) -> usize {
        self.a.len() - 1
    }

    /// Порядок частоты t, частота c/2ᵗ < 1 и порядок старшего члена.
    fn frame(&self, c: Dd, s: i32) -> (i32, Dd, i32) {
        let t = exponent(c.hi()).map_or(s, |k| (k + 1).max(s));
        // порядок нулевого коэффициента не должен задавать масштаб
        let top = (0..self.a.len()).filter(|&k| self.m[k] != 0.0);
        let top = top.map(|k| self.e[k] + t * k as i32).max().unwrap_or(0);
        (t, c.ldexp(-t), top)
    }

    /// Значение P(jc) = z·2ᵉ и мажоранта B_P(c)·2⁻ᵉ. М-E-002.
    ///
    /// P(jy) = E(−y²) + jy·O(−y²): две схемы Горнера половинной длины.
    pub(super) fn value(&self, c: Dd) -> (ComplexDd, f64, i32) {
        let (t, w, top) = self.frame(c, -1100);
        let square = -(w * w);
        let (mut z, mut m) = ([Dd::ZERO; 2], 0.0);
        let wf = w.to_f64();
        for k in (0..self.a.len()).rev() {
            let down = self.e[k] + t * k as i32 - top;
            z[k % 2] = z[k % 2] * square + shift(self.a[k], down);
            m = m * wf + shift(self.m[k], down);
        }
        (ComplexDd::new(z[0], z[1] * w), m, top)
    }

    /// Ряд P(j(c + 2ˢh)) по h: первые `len` членов. М-E-002.
    ///
    /// P(jy) = Re(y) + j·Im(y), где обе части — вещественные многочлены от y,
    /// поэтому сдвиг центра — две таблицы Горнера. Частота масштабируется
    /// степенью двойки к y < 1: при степени n суммы не больше n + 1.
    pub(super) fn series<T: Field>(&self, c: Dd, s: i32, len: usize) -> Series<T> {
        let n = self.degree();
        let len = len.min(n + 1);
        let (t, w, top) = self.frame(c, s);
        let mut z = vec![Cx::<T>::ZERO; n + 1];
        let mut m = vec![0.0; n + 1];
        for k in 0..=n {
            let down = self.e[k] + t * k as i32 - top;
            let a = T::from_dd(shift(self.a[k], down));
            m[k] = shift(self.m[k], down);
            z[k] = match k % 4 {
                0 => Cx::new(a, T::ZERO),
                1 => Cx::new(T::ZERO, a),
                2 => Cx::new(a.negate(), T::ZERO),
                _ => Cx::new(T::ZERO, a.negate()),
            };
        }
        if !w.is_zero() {
            let (wt, wf) = (T::from_dd(w), w.to_f64());
            for l in 0..len {
                for k in (l..n).rev() {
                    z[k] = z[k] + z[k + 1] * wt;
                    m[k] += m[k + 1] * wf;
                }
            }
        }
        z.truncate(len);
        m.truncate(len);
        for (k, (z, m)) in z.iter_mut().zip(&mut m).enumerate() {
            let down = (s - t) * k as i32;
            *z = shift_c(*z, down);
            *m = shift(*m, down);
        }
        Series { c: z, m, e: top }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Poly;
    use crate::poly::JwPoly;

    fn prep(c: &[f64]) -> Prep {
        Prep::from(&Bounded::from(&Poly::new(c.to_vec()).unwrap()))
    }

    #[test]
    fn unit_phase_is_double_double() {
        // cos 1 и sin 1, mpmath, 40 знаков
        let z = unit_phase(Dd::ONE);
        let cos1 = Dd::from_sum(0.5403023058681398, -4.760954612604417e-17);
        assert!((z.re - cos1).abs().to_f64() < 1e-31);
        // тождества: |e|² = 1 и e(a)·e(b) = e(a + b)
        for i in 0..200 {
            let a = Dd::from_sum(f64::from(i) * 0.37 - 40.0, 1e-18);
            let b = Dd::from(f64::from(i) * 1.1);
            let (x, y) = (unit_phase(a), unit_phase(b));
            assert!((x.re * x.re + x.im * x.im - Dd::ONE).abs().to_f64() < 1e-30, "{i}");
            assert!((x * y - unit_phase(a + b)).abs() < 1e-29, "{i}");
            let (e, _) = crate::tf::delay_factor(a.hi(), 1.0).unwrap();
            assert!((unit_phase(a.hi().into()).to_f64() - e).abs() < 3e-16, "{i}");
        }
        // четверти оборота
        for (q, re, im) in [(1.0, 0.0, -1.0), (2.0, -1.0, 0.0), (3.0, 0.0, 1.0), (4.0, 1.0, 0.0)] {
            let z = unit_phase(HALF_PI * q);
            assert!((z.re - Dd::from(re)).abs().to_f64() < 1e-31);
            assert!((z.im - Dd::from(im)).abs().to_f64() < 1e-31);
        }
    }

    #[test]
    fn series_reproduces_the_polynomial() {
        // (p + 1)³(p − 2) со сдвигом центра: Σc_k·hᵏ = P(j(c + sh))
        let p = [1.0, 1.0, -3.0, -5.0, -2.0];
        let (q, jw) = (prep(&p), JwPoly::from(&Poly::new(p.to_vec()).unwrap().to_dd()));
        for (c, s) in [(1.5, -2), (0.0, 3), (1e-3, -9), (700.0, 9)] {
            let r = q.series::<Dd>(c.into(), s, 99);
            assert_eq!(r.c.len(), 5);
            for h in [-1.0, -0.3, 0.0, 0.7] {
                let omega = c + ldexp(h, s);
                let mut z = ComplexDd::ZERO;
                for a in r.c.iter().rev() {
                    z = z * Dd::from(h) + *a;
                }
                let want = jw.at(omega).unwrap().to_complex().unwrap();
                let got = shift_c(z, r.e).to_f64();
                assert!((got - want).abs() <= 1e-15 * want.abs(), "{c} {h}: {got:?} {want:?}");
            }
        }
    }

    #[test]
    fn majorant_is_the_sum_of_moduli() {
        // B_P(ω) = Σ|a_k|·ω^(m−k): p² − 3p + 2 при ω = 2 → 4 + 6 + 2
        let q = prep(&[1.0, -3.0, 2.0]);
        let r = q.series::<Dd>(2.0.into(), 1, 1);
        assert_eq!(shift(r.m[0], r.e), 12.0);
        assert_eq!(shift_c(r.c[0], r.e).to_f64(), Complex::new(-2.0, -6.0));
        let (z, m, e) = q.value(2.0.into());
        assert_eq!((shift_c(z, e).to_f64(), shift(m, e)), (Complex::new(-2.0, -6.0), 12.0));
    }

    #[test]
    fn exponential_series() {
        let r = exp_series::<Dd>(Dd::from(0.75), 99);
        assert_eq!(r.c.len(), EXP_TERMS);
        let sum = r.c.iter().rev().fold(ComplexDd::ZERO, |z, a| z + *a);
        assert!((sum - unit_phase(Dd::from(0.75))).abs() < EXP_TAIL);
    }
}
