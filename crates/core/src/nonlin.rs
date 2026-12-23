//! Статические и релейные характеристики N(x), типы 1–12 (М-F-008, М-F-009;
//! допустимость параметров — М-B-031).
//!
//! Модуль не знает ни о схеме, ни о буквах: на входе номер типа и числа. Здесь
//! — законы: значение по входу и памяти, пороги переключения, память. Поиск
//! моментов переключения и шаг интегрирования — дело процесса (М-F-015,
//! М-F-016).

use crate::ETA;
use crate::dd::Dd;
use crate::math::{exponent, ldexp, tan};

/// Полуширина полосы реле δ = 10⁻⁴, в единицах входа (`f_process.md`, раздел 2).
pub const RELAY_BAND: f64 = 1e-4;
/// Наибольший наклон α типа 2, градусы. М-B-031.
pub const MAX_ALPHA: f64 = 89.999_999_999_9;
/// Наибольшее число параметров типа.
pub const MAX_PARAMS: usize = 20;
/// Дальше этого отношения |x|/q квант меньше шага f64 у x: 2⁵³.
const MAX_QUANTA: f64 = 9_007_199_254_740_992.0;

/// Память характеристики: предыдущие выход и вход. М-F-003, М-F-008.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Memory {
    /// Предыдущий выход P.
    pub output: f64,
    /// Модуль предыдущего входа J.
    pub input: f64,
    /// Последней была внешняя область |x| > a + δ (тип 4, основной режим).
    pub outside: bool,
}

/// Характеристика с проверенными параметрами. FR-SCH-022, FR-SCH-023.
///
/// Параметры по порядку ввода: 1 — нет; 2 — c, a, b, α (градусы); 3, 4 — c, a;
/// 5, 6 — c, a, b; 7 — a₁…a₅; 8 — k, c; 9 — k, a; 10 — q; 11 — k, a, y₀;
/// 12 — x₁, y₁, …, x₁₀, y₁₀.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nonlinearity {
    kind: u8,
    p: [f64; MAX_PARAMS],
    /// Число точек таблицы типа 12.
    points: usize,
}

/// Параметры характеристики недопустимы. М-B-031.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InvalidParams {
    /// Номер параметра, который надо исправить, с нуля; `None` — нет такого
    /// типа.
    pub param: Option<usize>,
}

/// Знак с порогом: 0 при |x| < η. М-F-008.
fn sign(x: f64) -> f64 {
    if x.abs() < ETA { 0.0 } else { x.signum() }
}

/// Число точек таблицы типа 12: первая пара берётся всегда, затем пары до
/// первой, у которой x не больше предыдущего. М-F-009.
fn table_points(p: &[f64; MAX_PARAMS]) -> usize {
    1 + (1..MAX_PARAMS / 2).take_while(|i| p[2 * i] > p[2 * i - 2]).count()
}

impl Nonlinearity {
    /// Характеристика типа `kind`; недостающие параметры — нули. М-B-031.
    ///
    /// # Errors
    /// [`InvalidParams`] с номером первого нарушенного параметра; порядок
    /// проверок — как в таблице М-B-031.
    pub fn new(kind: u8, params: [f64; MAX_PARAMS]) -> Result<Self, InvalidParams> {
        let p = params;
        let [p1, p2, p3, p4, ..] = p;
        let points = table_points(&p);
        // Первое верное условие называет параметр (М-B-031)
        let broken = |checks: &[(bool, usize)]| checks.iter().find(|c| c.0).map(|c| c.1);
        let bad = p.iter().position(|x| !x.is_finite()).or(match kind {
            1 | 7 => None,
            // c, a, b, α
            2..=6 => broken(&[
                (kind == 2 && !(0.0..=MAX_ALPHA).contains(&p4), 3),
                (p1.abs() < ETA, 0),
                (p2 < 0.0, 1),
                (matches!(kind, 2 | 5 | 6) && p2 > p3 + ETA, 2),
            ]),
            8 => broken(&[(p2 <= 0.0, 1)]),
            9 => broken(&[(p2 < 0.0, 1)]),
            10 => broken(&[(p1 <= 0.0, 0)]),
            11 => broken(&[(p1.abs() < ETA, 0), (p2 < 0.0, 1)]),
            12 => broken(&[(points < 2, 2)]),
            _ => return Err(InvalidParams { param: None }),
        });
        if bad.is_some() {
            return Err(InvalidParams { param: bad });
        }
        Ok(Self { kind, p, points })
    }

    /// Номер типа.
    #[must_use]
    pub fn kind(&self) -> u8 {
        self.kind
    }

    /// Параметры по порядку ввода.
    #[must_use]
    pub fn params(&self) -> &[f64; MAX_PARAMS] {
        &self.p
    }

    /// Тип 1, N(x) = x.
    #[must_use]
    pub fn is_linear(&self) -> bool {
        self.kind == 1
    }

    /// Реле: типы 3–6 и тип 2 при b ≤ a + η. М-B-031, М-F-008.
    #[must_use]
    pub fn is_relay(&self) -> bool {
        matches!(self.kind, 3..=6) || (self.kind == 2 && self.p[2] <= self.p[1] + ETA)
    }

    /// Выход зависит от памяти: реле и люфт. М-F-003.
    #[must_use]
    pub fn has_memory(&self) -> bool {
        self.is_relay() || self.kind == 11
    }

    /// Память перед первым шагом: вход — ноль, выход реле — c со своим знаком,
    /// выход люфта — y₀. М-F-003.
    #[must_use]
    pub fn initial_memory(&self) -> Memory {
        let output = if self.is_relay() {
            self.p[0]
        } else if self.kind == 11 {
            self.p[2]
        } else {
            0.0
        };
        Memory { output, input: 0.0, outside: false }
    }

    /// Выход при входе `x` в основном режиме. Память не меняется: её обновляет
    /// [`Nonlinearity::remember`] после принятого шага. М-F-008, М-F-009.
    #[must_use]
    pub fn output(&self, x: f64, memory: &Memory) -> f64 {
        self.law(x, memory, memory.outside)
    }

    /// То же по выборке 1.1: «после внешней области» у типа 4 решает вход
    /// предыдущего полного шага. М-F-008.
    #[must_use]
    pub fn output_sampled(&self, x: f64, memory: &Memory) -> f64 {
        self.law(x, memory, memory.input > self.p[1] + RELAY_BAND)
    }

    /// Память после принятого шага со входом `x` и выходом `y`. Полоса
    /// [a − δ; a + δ] признак внешней области сохраняет, внутренняя область его
    /// потребляет. М-F-008.
    #[must_use]
    pub fn remember(&self, x: f64, y: f64, memory: &Memory) -> Memory {
        let (r, a) = (x.abs(), self.p[1]);
        let outside = r > a + RELAY_BAND || (memory.outside && r >= a - RELAY_BAND);
        Memory { output: y, input: r, outside }
    }

    /// Ближайшие к входу `x` пороги строго ниже и строго выше него: там может
    /// смениться ветвь закона. `None` — порогов с этой стороны нет.
    /// М-F-008, М-F-009, столбец «Где меняется ветвь».
    ///
    /// У реле пороги — края полос ±(a ± δ), ±(b + δ); у люфта — границы зоны
    /// удержания P/k ± a при текущей памяти.
    #[must_use]
    pub fn thresholds(&self, x: f64, memory: &Memory) -> [Option<f64>; 2] {
        let [p1, p2, p3, ..] = self.p;
        let mut near = [None::<f64>; 2];
        let mut put = |t: f64| {
            let [below, above] = &mut near;
            if t < x && below.is_none_or(|b| t > b) {
                *below = Some(t);
            } else if t > x && above.is_none_or(|a| t < a) {
                *above = Some(t);
            }
        };
        let mut both = |t: f64| {
            if t.is_finite() {
                put(t);
                put(-t);
            }
        };
        let inner = p2 - RELAY_BAND;
        match self.kind {
            2 if !self.is_relay() => {
                both(p2);
                both(p3);
            }
            2..=6 => {
                both(if matches!(self.kind, 5 | 6) { p3 } else { p2 } + RELAY_BAND);
                if self.kind != 3 && inner > 0.0 {
                    both(inner);
                }
                // Полоса вокруг нуля: в ней знак выхода меняется вместе со входом
                if !matches!(self.kind, 3 | 4) && inner <= 0.0 && p2 > ETA {
                    both(ETA);
                }
            }
            8 => both(p2 / p1),
            9 => both(p2),
            10 => {
                let n = (x.abs() / p1).floor();
                if n < MAX_QUANTA {
                    [-0.5, 0.5, 1.5].into_iter().for_each(|k| both((n + k) * p1));
                }
            }
            11 => {
                let z = memory.output / p1;
                put(z - p2);
                put(z + p2);
            }
            12 => (0..self.points).for_each(|i| put(self.p[2 * i])),
            _ => {}
        }
        near
    }

    fn law(&self, x: f64, m: &Memory, was_outside: bool) -> f64 {
        let [p1, p2, p3, p4, p5, ..] = self.p;
        match self.kind {
            2..=6 => self.relay_law(x, m, was_outside),
            7 => x * (p1 + x * (p2 + x * (p3 + x * (p4 + x * p5)))),
            8 if p1 * x > p2 => p2,
            8 if p1 * x < -p2 => -p2,
            8 => p1 * x,
            9 if x > p2 => p1 * (x - p2),
            9 if x < -p2 => p1 * (x + p2),
            9 => 0.0,
            10 => quantize(x, p1),
            11 => backlash(x, m.output, p1, p2),
            12 => self.table(x),
            _ => x,
        }
    }

    /// Типы 2–6. Обозначения — М-F-008.
    fn relay_law(&self, x: f64, m: &Memory, was_outside: bool) -> f64 {
        let [c, a, b, alpha, ..] = self.p;
        let (r, s, level) = (x.abs(), sign(x), c.abs());
        let inner = r < a - RELAY_BAND;
        let beyond = |edge: f64| r > edge + RELAY_BAND;
        // H: в полосе установленная память даёт |c|·sign x
        let held = || if m.output.abs() > ETA && a > ETA { level * s } else { m.output };
        // Наклон за b; при πα/180 < η — ноль
        let slope = || {
            let angle = core::f64::consts::PI * alpha / 180.0;
            if angle < ETA { 0.0 } else { tan(angle) }
        };
        match self.kind {
            2 if !self.is_relay() => {
                if r < a {
                    0.0
                } else if r <= b {
                    level * (x - a * s) / (b - a)
                } else {
                    s * (level + (r - b) * slope())
                }
            }
            2 if beyond(a) => s * (level + (r - a) * slope()),
            3 | 4 if beyond(a) => level * s,
            3 => m.output,
            4 if inner && was_outside => -m.output,
            4 => m.output,
            5 | 6 if beyond(b) => level * s,
            _ if inner => 0.0,
            6 if m.input < a - RELAY_BAND => level * s,
            6 if m.input > b + RELAY_BAND => 0.0,
            _ => held(),
        }
    }

    /// Тип 12: ломаная, снаружи — крайняя ордината. М-F-009.
    fn table(&self, x: f64) -> f64 {
        let point = |i: usize| (self.p[2 * i], self.p[2 * i + 1]);
        let (first, last) = (point(0), point(self.points - 1));
        if x <= first.0 {
            return first.1;
        }
        if x >= last.0 {
            return last.1;
        }
        // первый узел правее x: он есть, потому что x меньше последнего
        let i = (1..self.points).find(|&i| x < point(i).0).unwrap_or(self.points - 1);
        let ((x0, y0), (x1, y1)) = (point(i - 1), point(i));
        y0 + (y1 - y0) * (x - x0) / (x1 - x0)
    }
}

/// Тип 10: q·sign(x)·⌊|x|/q + 1/2⌋, половина — от нуля. М-F-009.
///
/// Частное и сумма с 1/2 в f64 ошибаются у середины кванта. Поэтому номер
/// уточняется по точному остатку |x| − nq (`f_process.md`, раздел 7, п. 2).
fn quantize(x: f64, q: f64) -> f64 {
    let ratio = x.abs() / q;
    if ratio >= MAX_QUANTA {
        return x;
    }
    let mut n = ratio.floor();
    // масштаб к q ∈ [1; 2): остаток точен на любых порядках
    let k = -exponent(q).unwrap_or(0);
    let (r, unit) = (ldexp(x.abs(), k), ldexp(q, k));
    let rest = Dd::from(r) - Dd::from_prod(n, unit);
    // Частное могло округлиться вверх до целого: тогда остаток чуть меньше
    // нуля, а номер уже верен.
    if rest + rest >= unit.into() {
        n += 1.0;
    }
    if x < 0.0 { -(n * q) } else { n * q }
}

/// Тип 11, люфт: внутри зоны выход удерживается. М-F-009.
fn backlash(x: f64, previous: f64, k: f64, a: f64) -> f64 {
    let z = previous / k;
    if z > x + a {
        k * (x + a)
    } else if z < x - a {
        k * (x - a)
    } else {
        previous
    }
}

#[cfg(test)]
mod tests;
