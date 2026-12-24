//! Комплексный коэффициент N(a) по формулам и его границы на отрезке амплитуд
//! (М-K-040, М-K-041).
//!
//! Все законы типов 2…12, кроме полинома, — кусочно-линейные, поэтому первая
//! гармоника складывается из двух функций порога v:
//! - излом наклона на κ в точках ±v даёт κ·E(v/a), E(s) = 1 − g(s);
//! - скачок даёт J·√(1 − (v/a)²)/a.
//!
//! Обе монотонны или имеют один максимум, и границы на отрезке точны.

use core::f64::consts::PI;

use super::interval::{Civ, Iv};
use crate::ETA;
use crate::complex::Complex;
use crate::math::{atan2, sin};
use crate::nonlin::{Nonlinearity, RELAY_BAND};

/// Скачков квантователя, которые считаются по одному: дальше |N − 1| ≤ 2q/(πa).
const MAX_JUMPS: f64 = 1000.0;

/// √(1 − s²); за единицей — ноль.
fn root(s: f64) -> f64 {
    ((1.0 - s) * (1.0 + s)).max(0.0).sqrt()
}

/// E(s) = 1 − g(s) = (2θ − sin 2θ)/π по cos θ = s и sin θ. М-K-041.
fn ramp(sine: f64, cosine: f64) -> f64 {
    let x = 2.0 * atan2(sine, cosine);
    if x < 0.5 {
        // у порога разность двух близких чисел: ряд x³/3! − x⁵/5! + …; при
        // x < ½ отброшено меньше 2⁻⁵³
        let q = x * x;
        let tail = [272.0, 210.0, 156.0, 110.0, 72.0, 42.0, 20.0];
        let tail = tail.iter().fold(1.0, |s, k| 1.0 - q / k * s);
        return x * q / (6.0 * PI) * tail;
    }
    (x - sin(x)) / PI
}

/// E(s) при любом s: g нечётна, за порогом — 0 и 2.
fn ramp_at(s: f64) -> f64 {
    if s >= 1.0 {
        0.0
    } else if s <= -1.0 {
        2.0
    } else {
        ramp(root(s), s)
    }
}

/// g(s) при любом s: нечётна, за порогом ±1. У малых s — без потери цифр.
fn curve_at(s: f64) -> f64 {
    if s.abs() >= 1.0 {
        s.signum()
    } else {
        let r = root(s);
        2.0 / PI * (atan2(s, r) + s * r)
    }
}

/// Re N/k люфта: (1 + g(β))/2 при w = a_N/a и `rest` = 1 − w, β = 1 − 2w.
/// Около порога и на больших амплитудах считается меньшая из двух частей.
fn follow(w: f64, rest: f64) -> f64 {
    let sine = 2.0 * (w * rest).sqrt();
    if w > 0.5 { 0.5 * ramp(sine, 1.0 - 2.0 * rest) } else { 1.0 - 0.5 * ramp(sine, 1.0 - 2.0 * w) }
}

/// Зависимость N от параметра куска t.
#[derive(Clone, Debug, PartialEq)]
enum Form {
    /// t = 1/a. Вещественная часть — inner + Σκ·E(vt) + Σ J·t√(1 − (vt)²), то
    /// же самое outer − Σκ·g(vt) + …: у порога точна первая запись, на больших
    /// амплитудах — вторая. Мнимая — square·t².
    Sum {
        /// Наклон закона внутри всех порогов.
        inner: f64,
        /// Наклон снаружи: N(∞).
        outer: f64,
        /// (κ, v).
        ramps: Vec<(f64, f64)>,
        /// (J, v).
        jumps: Vec<(f64, f64)>,
        square: f64,
        /// Относительная к Σ|κ| ошибка наклонов, посчитанных с округлением.
        fuzz: f64,
    },
    /// t = 1/a: люфт с наклоном k и полушириной.
    Backlash { k: f64, half: f64 },
    /// t = 1/a: квантователь с шагом q.
    Quantizer(f64),
    /// Коэффициент не зависит от амплитуды до `top`.
    Flat { gain: f64, top: f64 },
    /// t = a²: a₁ + c₃t + c₅t².
    Low([f64; 3]),
    /// t = a, идеальное реле у нуля: N = P/R = (jump + slope·t)/t.
    Pole { jump: f64, slope: f64 },
    /// t = 1/a²: отношение (c₅ + c₃t + a₁t²)/t² или (c₃ + a₁t)/t.
    High([f64; 3]),
}

/// Кусок оси амплитуд.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Piece {
    form: Form,
    pub(super) lo: f64,
    pub(super) hi: f64,
}

/// Коэффициент на отрезке параметра: N = P/R, и производные.
#[derive(Clone, Copy, Debug)]
pub(super) struct Gain {
    pub(super) p: Civ,
    pub(super) r: Iv,
    pub(super) dp: Civ,
    pub(super) dr: Iv,
}

impl Gain {
    fn plain(p: Civ, dp: Civ) -> Self {
        Self { p, r: Iv::ONE, dp, dr: Iv::ZERO }
    }
}

fn real(x: Iv) -> Civ {
    Civ { re: x, im: Iv::ZERO }
}

/// Наклон закона: частное двух разностей или тангенс. Ноль — точный.
fn rounded(slope: f64) -> Iv {
    if slope == 0.0 { Iv::ZERO } else { Iv::point(slope).padded() }
}

/// Границы монотонной функции на отрезке.
fn ends(f: impl Fn(f64) -> f64, s: Iv) -> Iv {
    // у почти нулевого отрезка порядок значений решает округление
    Iv::point(f(s.lo)).hull(Iv::point(f(s.hi))).padded()
}

/// Наименьший и наибольший |s| отрезка.
fn moduli(s: Iv) -> (f64, f64) {
    (s.bottom(), s.top())
}

/// Излом в пороге v на отрезке t: E(vt), g(vt) и производная E.
fn ramp_on(v: f64, t: Iv) -> (Iv, Iv, Iv) {
    let s = t.mul(Iv::point(v));
    let (low, high) = moduli(s);
    let slope = ends(root, Iv::new(low, high));
    let factor = Iv::point(-4.0 * v / PI).padded();
    (ends(ramp_at, s), ends(curve_at, s), slope.mul(factor))
}

/// Скачок в пороге v на отрезке t: t√(1 − (vt)²) и производная.
fn jump_on(v: f64, t: Iv) -> (Iv, Iv) {
    if v == 0.0 {
        return (t, Iv::ONE);
    }
    let s = t.mul(Iv::point(v));
    // s√(1 − s²) растёт до s = 1/√2, дальше убывает; функция нечётна
    let f = |s: f64| s * root(s);
    let mut value = Iv::point(f(s.lo)).hull(Iv::point(f(s.hi)));
    // корень у самого порога чувствителен: край сам — отрезок
    let peak = core::f64::consts::FRAC_1_SQRT_2;
    if s.contains(peak) {
        value = value.hull(Iv::point(0.5));
    }
    if s.contains(-peak) {
        value = value.hull(Iv::point(-0.5));
    }
    let (low, high) = moduli(s);
    let d = |s: f64| (1.0 - 2.0 * s * s) / root(s);
    let slope = if low >= 1.0 {
        Iv::ZERO
    } else if high >= 1.0 {
        // за порогом — ноль, у порога — минус бесконечность
        Iv { lo: f64::NEG_INFINITY, hi: d(low).max(0.0) }.padded()
    } else {
        ends(d, Iv::new(low, high))
    };
    (value.padded().div(Iv::point(v)), slope)
}

impl Piece {
    fn new(form: Form, lo: f64, hi: f64) -> Self {
        Self { form, lo, hi }
    }

    /// N не меняется с амплитудой: делить кусок незачем.
    pub(super) fn is_flat(&self) -> bool {
        matches!(self.form, Form::Flat { .. })
    }

    /// Амплитуда по параметру.
    pub(super) fn amplitude(&self, t: f64) -> f64 {
        match self.form {
            Form::Flat { top, .. } => t * top,
            Form::Low(_) => t.max(0.0).sqrt(),
            Form::High(_) => 1.0 / t.max(0.0).sqrt(),
            Form::Pole { .. } => t.max(0.0),
            _ => 1.0 / t.max(0.0),
        }
    }

    /// Амплитуды отрезка по возрастанию.
    pub(super) fn amplitudes(&self, t: Iv) -> (f64, f64) {
        let (a, b) = (self.amplitude(t.lo), self.amplitude(t.hi));
        (a.min(b), a.max(b))
    }

    /// P = 0 при t = 0: на бесконечной (у полинома — нулевой) амплитуде N = 0,
    /// и полюс канала там — корень уравнения, но не автоколебание.
    pub(super) fn vanishes(&self) -> bool {
        match &self.form {
            Form::Sum { outer, .. } => self.lo == 0.0 && *outer == 0.0,
            Form::Low(c) => c[0] == 0.0,
            _ => false,
        }
    }

    /// Угол у бесконечной амплитуды, где N = t(ρ + j·square·t): параметры
    /// t ≤ `hi`/2, на них отрезок ρ и `square`. У остальных кусков его нет.
    pub(super) fn far_corner(&self) -> Option<(Iv, Iv, f64)> {
        let Form::Sum { outer, ramps, jumps, square, .. } = &self.form else { return None };
        if self.lo != 0.0 || *outer != 0.0 || !ramps.is_empty() || *square == 0.0 {
            return None;
        }
        let near = 0.5 * self.hi;
        let sum = |t: f64| jumps.iter().map(|&(j, v)| j * root(v * t)).sum::<f64>();
        Some((Iv::new(f64::NEG_INFINITY, near), Iv::new(sum(near), sum(0.0)).padded(), *square))
    }

    /// Угол у порога люфта, σ = 1 − a_N/a не больше 1/16: параметры t, наклон k
    /// и наибольшее σ.
    pub(super) fn threshold_corner(&self) -> Option<(Iv, f64, f64)> {
        let Form::Backlash { k, .. } = self.form else { return None };
        let sigma = 1.0 / 16.0;
        // σ = 1 − t/hi
        Some((Iv::new(self.hi * (1.0 - sigma), f64::INFINITY), k, sigma * (1.0 + 1e-12)))
    }

    /// N вещественен на всём куске.
    pub(super) fn is_real(&self) -> bool {
        match self.form {
            Form::Sum { square, .. } => square == 0.0,
            Form::Backlash { .. } => false,
            _ => true,
        }
    }

    /// N → 0 у порога срабатывания, t → `hi`.
    pub(super) fn starts_from_zero(&self) -> bool {
        let open = |&&(_, v): &&(f64, f64)| v * self.hi < 1.0 - 1e-12;
        match &self.form {
            Form::Sum { inner, ramps, jumps, square, .. } => {
                *inner == 0.0 && *square == 0.0 && !ramps.iter().chain(jumps).any(|j| open(&j))
            }
            Form::Backlash { .. } | Form::Quantizer(_) => true,
            _ => false,
        }
    }

    /// R = 0 при t = 0: на бесконечной амплитуде N = ∞, и там корень — нуль
    /// канала.
    pub(super) fn diverges(&self) -> bool {
        matches!(self.form, Form::High(_) | Form::Pole { .. })
    }

    /// N на отрезке параметра. Для любой точки отрезка — внутри.
    pub(super) fn enclose(&self, t: Iv) -> Gain {
        match &self.form {
            Form::Sum { inner, outer, ramps, jumps, square, fuzz } => {
                let (mut near, mut far) = (rounded(*inner), rounded(*outer));
                let (mut near_error, mut far_error, mut d) = (0.0, 0.0, Iv::ZERO);
                for &(k, v) in ramps {
                    let (e, g, de) = ramp_on(v, t);
                    let size = k.abs() * fuzz;
                    let k = Iv::point(k);
                    near = near.add(e.mul(k));
                    far = far.sub(g.mul(k));
                    near_error += size * e.top();
                    far_error += size * g.top();
                    d = d.add(de.mul(k)).add(Iv::around(0.0, size * de.top()));
                }
                let near = near.add(Iv::around(0.0, near_error));
                let far = far.add(Iv::around(0.0, far_error));
                // обе записи верны
                let mut p = near.meet(far);
                for &(k, v) in jumps {
                    let (e, de) = jump_on(v, t);
                    let k = Iv::point(k).padded();
                    p = p.add(e.mul(k));
                    d = d.add(de.mul(k));
                }
                let k = Iv::point(*square).padded();
                let (low, high) = moduli(t);
                let im = Iv::new(low * low, high * high).padded().mul(k);
                let dim = t.mul(k).mul(Iv::point(2.0));
                Gain::plain(Civ { re: p, im }, Civ { re: d, im: dim })
            }
            Form::Backlash { k, half } => {
                let w = t.mul(Iv::point(*half));
                // √(1 − β²) = 2√(w(1 − w)) при β = 1 − 2w
                let half_root = |w: f64| (w * (1.0 - w)).max(0.0).sqrt();
                let kept = |w: f64| {
                    if w <= 0.0 {
                        1.0
                    } else if w >= 1.0 {
                        0.0
                    } else {
                        follow(w, 1.0 - w)
                    }
                };
                let re = ends(kept, w);
                let area = |w: f64| w * (1.0 - w);
                let mut im = Iv::point(area(w.lo)).hull(Iv::point(area(w.hi)));
                let mut slope = Iv::point(half_root(w.lo)).hull(Iv::point(half_root(w.hi)));
                if w.contains(0.5) {
                    im = im.hull(Iv::point(0.25));
                    slope = slope.hull(Iv::point(0.5));
                }
                let scale = Iv::point(-4.0 / PI).padded();
                let k = Iv::point(*k);
                let step = k.mul(Iv::point(*half)).mul(scale);
                let bend = Iv::ONE.sub(w.mul(Iv::point(2.0)));
                Gain::plain(
                    Civ { re: re.mul(k), im: im.padded().mul(scale).mul(k) },
                    Civ { re: slope.padded().mul(Iv::point(2.0)).mul(step), im: bend.mul(step) },
                )
            }
            Form::Quantizer(q) => {
                let far = 2.0 * q / PI * t.top();
                let rough = Iv::around(1.0, far).padded();
                if t.lo * q * MAX_JUMPS < 1.0 {
                    return Gain::plain(real(rough), real(Iv::WHOLE));
                }
                let (mut p, mut d) = (Iv::ZERO, Iv::ZERO);
                let k = Iv::point(4.0 * q / PI).padded();
                let mut n = 0.5;
                while n * q * t.lo < 1.0 {
                    let (e, de) = jump_on(n * q, t);
                    (p, d) = (p.add(e), d.add(de));
                    n += 1.0;
                }
                let p = p.mul(k);
                Gain::plain(real(p.meet(rough)), real(d.mul(k)))
            }
            Form::Flat { gain, .. } => Gain::plain(real(rounded(*gain)), Civ::ZERO),
            Form::Low([a1, c3, c5]) => {
                let (a1, c3, c5) =
                    (Iv::point(*a1), Iv::point(*c3).padded(), Iv::point(*c5).padded());
                let p = a1.add(t.mul(c3.add(t.mul(c5))));
                Gain::plain(real(p), real(c3.add(t.mul(c5).mul(Iv::point(2.0)))))
            }
            Form::Pole { jump, slope } => {
                let l = rounded(*slope);
                let p = Iv::point(*jump).padded().add(t.mul(l));
                Gain { p: real(p), r: t, dp: real(l), dr: Iv::ONE }
            }
            Form::High([a1, c3, c5]) => {
                let two = Iv::point(2.0);
                let (k1, k3) = (Iv::point(*a1), Iv::point(*c3).padded());
                if *c5 == 0.0 {
                    let p = k3.add(t.mul(k1));
                    return Gain { p: real(p), r: t, dp: real(k1), dr: Iv::ONE };
                }
                let p = Iv::point(*c5).padded().add(t.mul(k3.add(t.mul(k1))));
                let (low, high) = moduli(t);
                Gain {
                    p: real(p),
                    r: Iv::new(low * low, high * high).padded(),
                    dp: real(k3.add(t.mul(k1).mul(two))),
                    dr: t.mul(two),
                }
            }
        }
    }

    /// Амплитуда принадлежит куску.
    fn covers(&self, a: f64) -> bool {
        match self.form {
            Form::Flat { top, .. } => a <= top,
            Form::Low(_) => a * a <= self.hi,
            Form::High(_) => a * a >= 1.0 / self.hi,
            Form::Pole { .. } => a <= self.hi,
            _ => a * self.hi > 1.0 && a * self.lo <= 1.0,
        }
    }

    /// N(a) внутри куска.
    fn at(&self, a: f64) -> Complex {
        let sine = |v: f64| ((a - v) * (a + v)).max(0.0).sqrt() / a;
        match &self.form {
            Form::Sum { inner, outer, ramps, jumps, square, .. } => {
                let (mut near, mut far) = (0.0, 0.0);
                let (mut near_size, mut far_size) = (0.0, 0.0);
                for &(k, v) in ramps {
                    let (r, s) = (sine(v), v / a);
                    let (e, g) = if v < a {
                        (ramp(r, s), 2.0 / PI * (atan2(s, r) + s * r))
                    } else {
                        (0.0, 1.0)
                    };
                    (near, near_size) = (near + k * e, near_size + k.abs() * e);
                    (far, far_size) = (far + k * g, far_size + k.abs() * g);
                }
                // запись, где складываются меньшие числа
                let bend = if inner.abs() + near_size <= outer.abs() + far_size {
                    inner + near
                } else {
                    outer - far
                };
                let jump = |&(k, v): &(f64, f64)| k * sine(v) / a;
                Complex::new(bend + jumps.iter().map(jump).sum::<f64>(), square / a / a)
            }
            Form::Backlash { k, half } => {
                let w = half / a;
                let rest = (a - half) / a;
                Complex::new(k * follow(w, rest), -4.0 / PI * k * w * rest)
            }
            Form::Quantizer(q) => {
                let count = (a / q + 0.5).floor().min(1e6);
                // с малых слагаемых к большим
                let mut n = count - 0.5;
                let mut s = 0.0;
                while n > 0.0 {
                    s += sine(n * q);
                    n -= 1.0;
                }
                Complex::new(4.0 * q / PI * s / a, 0.0)
            }
            Form::Flat { gain, .. } => Complex::new(*gain, 0.0),
            Form::Pole { jump, slope } => Complex::new(jump / a + slope, 0.0),
            Form::Low([a1, c3, c5]) | Form::High([a1, c3, c5]) => {
                let s = a * a;
                Complex::new(a1 + s * (c3 + s * c5), 0.0)
            }
        }
    }
}

/// Коэффициент гармонической линеаризации N(a) одной характеристики.
/// М-K-040, М-K-041.
#[derive(Clone, Debug, PartialEq)]
pub struct Describing {
    law: Nonlinearity,
    pieces: Vec<Piece>,
}

impl Describing {
    /// Формулы N(a) для характеристики. `None` — коэффициент не определён ни
    /// при какой амплитуде: тип 1 или закон без первой гармоники (чётный,
    /// нулевой). М-K-040, шаг 5.
    #[must_use]
    pub fn new(law: &Nonlinearity) -> Option<Self> {
        Self::with_band(law, RELAY_BAND)
    }

    /// То же по классическим формулам, без полосы реле: δ = 0 точно, и у реле с
    /// равными порогами N вещественный. Так считают вручную (ДЗ-2); процесс идёт
    /// с полосой 10⁻⁴, поэтому числа расходятся с ним в четвёртом–пятом знаке.
    /// М-K-041.
    #[must_use]
    pub fn classical(law: &Nonlinearity) -> Option<Self> {
        Self::with_band(law, 0.0)
    }

    fn with_band(law: &Nonlinearity, band: f64) -> Option<Self> {
        let pieces = pieces(law, band);
        (!pieces.is_empty()).then_some(Self { law: *law, pieces })
    }

    /// Характеристика.
    #[must_use]
    pub fn law(&self) -> &Nonlinearity {
        &self.law
    }

    /// Амплитуда, с которой N(a) определён: ниже неё или на ней выход
    /// постоянен. Ноль — определён при любой. М-K-041.
    #[must_use]
    pub fn threshold(&self) -> f64 {
        let edge = |p: &Piece| match p.form {
            Form::Flat { .. } | Form::Low(_) | Form::Pole { .. } => 0.0,
            Form::High(_) => f64::INFINITY,
            _ => 1.0 / p.hi,
        };
        self.pieces.iter().map(edge).fold(f64::INFINITY, f64::min)
    }

    /// N(a) вещественен при любой амплитуде: у закона нет памяти.
    #[must_use]
    pub fn is_real(&self) -> bool {
        self.pieces.iter().all(Piece::is_real)
    }

    /// Закон нечётный: у выхода на синус нет постоянной составляющей. Иначе среднее
    /// на входе сдвигается, а первая гармоника берётся вокруг нуля, и метод к
    /// такому закону неприменим ([`super::Doubt::ShiftedMean`]). Несимметричными
    /// бывают только полином (тип 7) и ломаная (тип 12). М-K-043.
    #[must_use]
    pub fn is_odd(&self) -> bool {
        let p = self.law.params();
        match self.law.kind() {
            7 => p[1] == 0.0 && p[3] == 0.0,
            12 => {
                let memory = self.law.initial_memory();
                let at = |x: f64| self.law.output(x, &memory);
                // сумма y(x) + y(−x) — ломаная с изломами в тех же точках
                let sum = |x: f64| (at(x) + at(-x), at(x).abs().max(at(-x).abs()));
                p.chunks(2).map(|c| sum(c[0])).all(|(s, size)| s.abs() <= 1e-13 * size)
            }
            _ => true,
        }
    }

    /// N(a) = (b₁ + j·a₁)/a. `None` — не определён: амплитуда не больше порога
    /// срабатывания или первая гармоника меньше 10⁻⁹ наибольшего выхода.
    /// М-K-040, М-K-041.
    #[must_use]
    pub fn at(&self, a: f64) -> Option<Complex> {
        if !(a > 0.0 && a.is_finite()) {
            return None;
        }
        let n = self.pieces.iter().find(|p| p.covers(a))?.at(a);
        (n.is_finite() && n.abs() * a >= 1e-9 * self.peak(a) && n != Complex::ZERO).then_some(n)
    }

    /// dN/da. `None` — не определён или бесконечен.
    pub(super) fn slope(&self, a: f64) -> Option<Complex> {
        self.at(a)?;
        let piece = self.pieces.iter().find(|p| p.covers(a))?;
        let (t, dt) = match piece.form {
            Form::Flat { .. } => return Some(Complex::ZERO),
            Form::Low(_) => (a * a, 2.0 * a),
            Form::High(_) => (1.0 / (a * a), -2.0 / (a * a * a)),
            Form::Pole { .. } => (a, 1.0),
            _ => (1.0 / a, -1.0 / (a * a)),
        };
        let g = piece.enclose(Iv::point(t));
        let (r, dr) = (g.r.middle(), g.dr.middle());
        let d = (g.dp.middle() * r - g.p.middle() * dr) * (dt / (r * r));
        d.is_finite().then_some(d)
    }

    /// Верхняя оценка |y| у законов, чья первая гармоника может исчезнуть.
    fn peak(&self, a: f64) -> f64 {
        let p = self.law.params();
        match self.law.kind() {
            7 => p[..5].iter().rev().fold(0.0, |s, k| (s + k.abs()) * a),
            12 => {
                let memory = self.law.initial_memory();
                let ends = [-a, a].map(|x| self.law.output(x, &memory).abs());
                let inner = p.chunks(2).filter(|c| c[0].abs() <= a).map(|c| c[1].abs());
                inner.chain(ends).fold(0.0, f64::max)
            }
            _ => 0.0,
        }
    }

    /// −1/N(a) — кривая, с которой пересекается годограф. М-K-042.
    #[must_use]
    pub fn minus_inverse(&self, a: f64) -> Option<Complex> {
        let z = -(Complex::ONE / self.at(a)?);
        z.is_finite().then_some(z)
    }

    pub(super) fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// Граница |N| сверху; у полинома степени выше первой и у идеального реле —
    /// бесконечность.
    pub(super) fn largest(&self) -> f64 {
        let top = |p: &Piece| match p.form {
            Form::High(_) | Form::Pole { .. } => f64::INFINITY,
            _ => p.enclose(Iv::new(p.lo, p.hi)).p.top(),
        };
        self.pieces.iter().map(top).fold(0.0, f64::max)
    }
}

/// Куски оси амплитуд с формулами. Пусто — N(a) не определён нигде.
fn pieces(law: &Nonlinearity, band: f64) -> Vec<Piece> {
    let [p1, p2, p3, _, p5, ..] = *law.params();
    let part = |[inner, outer]: [f64; 2],
                ramps: &[(f64, f64)],
                jumps: &[(f64, f64)],
                square: f64,
                [lo, hi]: [f64; 2]| {
        let keep = |r: &[(f64, f64)]| r.iter().copied().filter(|r| r.0 != 0.0).collect::<Vec<_>>();
        // наклон зоны с насыщением — частное, наклон типа 2 — тангенс
        let (ramps, jumps, fuzz) = (keep(ramps), keep(jumps), 4.0 * f64::EPSILON);
        Piece::new(Form::Sum { inner, outer, ramps, jumps, square, fuzz }, lo, hi)
    };
    let sum = |jumps: &[(f64, f64)], square: f64, lo: f64, hi: f64| {
        part([0.0; 2], &[], jumps, square, [lo, hi])
    };
    let flat = |gain: f64, top: f64| Piece::new(Form::Flat { gain, top }, 0.0, 1.0);
    let whole = 4.0 * p1.abs() / PI;
    let half = 0.5 * whole;
    // пороги реле: включение b + δ (у типов 2–4 a + δ), выключение a − δ
    let on = if matches!(law.kind(), 5 | 6) { p3 } else { p2 } + band;
    let inner = p2 - band;
    // При a ≤ δ внутренней области нет: реле не выключается. Если a > η, выход
    // берёт знак входа, и это идеальное реле; при a ≤ η полоса держит прежний
    // выход
    let kept = p2 > ETA;
    let (off, zone) = (inner, kept && inner > 0.0);
    let pole = |slope: f64, to: f64| Piece::new(Form::Pole { jump: whole, slope }, 0.0, to);
    // идеальное реле с наклоном l; куски сходятся там, где N = 1 + l
    let ideal =
        |l: f64| vec![part([l, l], &[], &[(whole, 0.0)], 0.0, [0.0, 1.0 / whole]), pole(l, whole)];
    let two_position = || {
        if on > 0.0 { vec![sum(&[(whole, on)], -whole * on, 0.0, 1.0 / on)] } else { ideal(0.0) }
    };
    match law.kind() {
        2 if law.is_relay() => {
            let l = law.slope();
            // наклон отсчитан от a, поэтому на пороге он уже даёт скачок
            let step = l * (on - p2);
            let extra = 4.0 * step / PI;
            let far = [0.0, 1.0 / on];
            if zone {
                let jumps = [(half + extra, on), (half, off)];
                vec![part([0.0, l], &[(l, on)], &jumps, -half * (on - off), far)]
            } else if kept {
                let jumps = [(whole, 0.0), (extra, on)];
                vec![part([0.0, l], &[(l, on)], &jumps, 0.0, far), pole(0.0, on)]
            } else if on > 0.0 {
                let all = whole + extra;
                vec![part([0.0, l], &[(l, on)], &[(all, on)], -all * on, far)]
            } else {
                ideal(l)
            }
        }
        2 => {
            let (l, k) = (law.slope(), p1.abs() / (p3 - p2));
            if p2 > 0.0 {
                vec![part([0.0, l], &[(k, p2), (l - k, p3)], &[], 0.0, [0.0, 1.0 / p2])]
            } else {
                vec![part([k, l], &[(l - k, p3)], &[], 0.0, [0.0, 1.0 / p3]), flat(k, p3)]
            }
        }
        // опережение: выход меняет знак на пути к нулю
        4 if inner > 0.0 => vec![sum(&[(whole, off)], whole * off, 0.0, 1.0 / on)],
        5 if zone => {
            vec![sum(&[(half, on), (half, off)], -half * (on - off), 0.0, 1.0 / on)]
        }
        5 if kept => ideal(0.0),
        6 if zone => {
            let mut out = vec![sum(&[(half, on), (half, off)], half * (on - off), 0.0, 1.0 / on)];
            if off < on {
                // верхнего порога вход не достигает: включение и выключение на a − δ
                out.push(sum(&[(whole, off)], 0.0, 1.0 / on, 1.0 / off));
            }
            out
        }
        6 if on > 0.0 => {
            // включение только на b + δ, там же и выключение; ниже — знак входа
            let mut out = vec![sum(&[(whole, on)], 0.0, 0.0, 1.0 / on)];
            if kept {
                out.push(pole(0.0, on));
            }
            out
        }
        3..=6 => two_position(),
        7 => polynomial([p1, 0.75 * p3, 0.625 * p5]),
        8 if p1 != 0.0 => {
            let v = p2 / p1.abs();
            vec![part([p1, 0.0], &[(-p1, v)], &[], 0.0, [0.0, 1.0 / v]), flat(p1, v)]
        }
        9 if p1 != 0.0 && p2 > 0.0 => {
            vec![part([0.0, p1], &[(p1, p2)], &[], 0.0, [0.0, 1.0 / p2])]
        }
        11 if p2 > 0.0 => {
            vec![Piece::new(Form::Backlash { k: p1, half: p2 }, 0.0, 1.0 / p2)]
        }
        9 | 11 if p1 != 0.0 => vec![flat(p1, f64::INFINITY)],
        10 => vec![Piece::new(Form::Quantizer(p1), 0.0, 2.0 / p1)],
        12 => table(law.params()),
        _ => Vec::new(),
    }
}

/// Тип 7: N = a₁ + ¾a₃a² + ⅝a₅a⁴, коэффициенты — `c`.
fn polynomial(c: [f64; 3]) -> Vec<Piece> {
    let [a1, c3, c5] = c;
    if c3 == 0.0 && c5 == 0.0 {
        let flat = Form::Flat { gain: a1, top: f64::INFINITY };
        return if a1 == 0.0 { Vec::new() } else { vec![Piece::new(flat, 0.0, 1.0)] };
    }
    // граница кусков — где члены сравнимы; ответ от неё не зависит
    let near = [
        (c5 != 0.0).then(|| (c3 / c5).abs()),
        (c5 != 0.0).then(|| (a1 / c5).abs().sqrt()),
        (c5 == 0.0).then(|| (a1 / c3).abs()),
    ];
    let edge = near.into_iter().flatten().fold(0.0, f64::max);
    let edge = if edge > 0.0 && edge.is_finite() { edge } else { 1.0 };
    vec![Piece::new(Form::Low(c), 0.0, edge), Piece::new(Form::High(c), 0.0, 1.0 / edge)]
}

/// Тип 12: ломаная. Излом Δk в точке x даёт Δk·(1 − G(x/a))/2, G нечётна.
fn table(p: &[f64; 20]) -> Vec<Piece> {
    let n = 1 + (1..p.len() / 2).take_while(|i| p[2 * i] > p[2 * i - 2]).count();
    let slope = |i: usize| {
        if i == 0 || i == n {
            0.0
        } else {
            (p[2 * i + 1] - p[2 * i - 1]) / (p[2 * i] - p[2 * i - 2])
        }
    };
    let mut inner = 0.0;
    let mut ramps: Vec<(f64, f64)> = Vec::new();
    for i in 0..n {
        let (x, bend) = (p[2 * i], slope(i + 1) - slope(i));
        if x == 0.0 {
            // у самого нуля — среднее двух наклонов
            inner = 0.5 * (slope(i + 1) + slope(i));
            continue;
        }
        if x < 0.0 {
            inner = slope(i + 1);
        }
        let k = if x < 0.0 { -0.5 * bend } else { 0.5 * bend };
        match ramps.iter_mut().find(|r| r.1 == x.abs()) {
            Some(r) => r.0 += k,
            None => ramps.push((k, x.abs())),
        }
    }
    let first = (0..n).map(|i| p[2 * i].abs()).filter(|&x| x > 0.0).fold(f64::INFINITY, f64::min);
    // чётный закон первой гармоники не даёт: остаток — округление
    let size = (1..n).map(|i| slope(i).abs()).fold(0.0, f64::max);
    let tiny = |x: f64| x.abs() <= 1e-13 * size;
    ramps.retain(|r| !tiny(r.0));
    if tiny(inner) {
        inner = 0.0;
    }
    let mut out = Vec::new();
    if !ramps.is_empty() {
        // излом — разность наклонов, у которых своя ошибка
        let least = ramps.iter().map(|r| r.0.abs()).fold(f64::INFINITY, f64::min);
        let fuzz = 8.0 * f64::EPSILON * size / least;
        let form = Form::Sum { inner, outer: 0.0, ramps, jumps: vec![], square: 0.0, fuzz };
        out.push(Piece::new(form, 0.0, 1.0 / first));
    }
    if inner != 0.0 {
        out.push(Piece::new(Form::Flat { gain: inner, top: first }, 0.0, 1.0));
    }
    out
}
