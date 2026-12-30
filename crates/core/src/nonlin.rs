//! Статические и релейные характеристики N(x), типы 1–12 (М-F-008, М-F-009;
//! допустимость параметров — М-B-031).
//!
//! Модуль не знает ни о схеме, ни о буквах: на входе номер типа и числа. Здесь
//! — законы: значение по входу и памяти, пороги переключения, память. Поиск
//! моментов переключения и шаг интегрирования — дело процесса (М-F-015,
//! М-F-016).

use crate::ETA;
use crate::math::{exponent, ldexp, tan};

/// Полуширина полосы реле δ = 10⁻⁴, в единицах входа (`f_process.md`, раздел 2).
pub const RELAY_BAND: f64 = 1e-4;
/// Наибольший наклон α типа 2, градусы. М-B-031.
pub const MAX_ALPHA: f64 = 89.999_999_999_9;
/// Наибольшее число параметров типа.
pub const MAX_PARAMS: usize = 20;
/// Дальше этого отношения |x|/q полкванта меньше шага f64 у x: 2⁵². Соседние пороги
/// сливаются со входом, и ступеней уже не различить.
const MAX_QUANTA: f64 = 4_503_599_627_370_496.0;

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

/// Прямолинейный кусок закона: y = value + slope·(x − at).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// Опорный вход.
    pub at: f64,
    /// Выход в опорной точке.
    pub value: f64,
    /// Наклон dN/dx; ноль — выход постоянен.
    pub slope: f64,
}

impl Line {
    /// Выход при входе `x`, в том числе за краем ветви.
    #[must_use]
    pub fn output(&self, x: f64) -> f64 {
        // при нуле наклона — ровно значение
        if self.slope == 0.0 { self.value } else { self.value + self.slope * (x - self.at) }
    }
}

/// Ветвь закона: промежуток входа, на котором выход — одна гладкая формула.
/// М-F-008, М-F-009, М-F-015.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Branch {
    /// Нижний край, −∞ — его нет.
    pub low: f64,
    /// Верхний край, +∞ — его нет.
    pub high: f64,
    /// Кусок закона; `None` — многочлен типа 7: его выход — [`Nonlinearity::output`]
    /// при любом входе.
    pub line: Option<Line>,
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

/// Знак входа в полосе, основной режим: память хранит модуль, а знак меняется
/// ровно в нуле. В самом нуле остаётся прежний `kept`. Порог η здесь погасил бы
/// реле: непрерывный вход проходит |x| < η всегда. М-F-008.
fn sign_kept(x: f64, kept: f64) -> f64 {
    if x == 0.0 { kept.signum() } else { x.signum() }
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

    /// Тип 7 с членом выше первой степени: наклон закона растёт вместе со входом и
    /// ничем не ограничен.
    #[must_use]
    pub fn is_curved(&self) -> bool {
        self.kind == 7 && self.p[1..5].iter().any(|p| *p != 0.0)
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
        self.law(x, memory, memory.outside, sign_kept)
    }

    /// Выход в начале опыта и после скачка входа. Вход встал в |x| < η — знака у
    /// него нет, и реле с полосой вокруг нуля выключено, как и при выборке 1.1:
    /// модуль хранит только непрерывный проход через ноль. М-F-008.
    #[must_use]
    pub fn output_landed(&self, x: f64, memory: &Memory) -> f64 {
        self.law(x, memory, memory.outside, |x, _| sign(x))
    }

    /// То же по выборке 1.1: «после внешней области» у типа 4 решает вход
    /// предыдущего полного шага. М-F-008.
    #[must_use]
    pub fn output_sampled(&self, x: f64, memory: &Memory) -> f64 {
        self.law(x, memory, memory.input > self.p[1] + RELAY_BAND, |x, _| sign(x))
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
                // Полоса накрывает ноль: знак выхода меняется в нём вместе со входом
                if !matches!(self.kind, 3 | 4) && inner <= 0.0 && p2 > ETA {
                    put(0.0);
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

    /// Ветвь закона, которой принадлежит вход `x` при памяти `memory`: края —
    /// уровни поверхностей событий, внутри — готовая формула. М-F-008, М-F-009,
    /// М-F-015.
    ///
    /// Внутри шага выход считается по [`Line`], а не по [`Nonlinearity::output`]:
    /// проба, заступившая за край, продолжает прежнюю ветвь. Вход ровно на пороге
    /// относится к той ветви, где закон даёт такой же выход. После пересечения
    /// порога ветвь берут по входу сразу за ним: `f64::next_up` или `next_down`
    /// уровня.
    ///
    /// Люфт. Без контакта ветвь — зона удержания при памяти `memory`. На ходу
    /// (вход за зоной) выход следует за входом, пока тот не развернётся, поэтому
    /// кончается ветвь не на краю, а в нуле скорости входа.
    #[must_use]
    pub fn branch(&self, x: f64, memory: &Memory) -> Branch {
        let ends = |x: f64| {
            let [low, high] = self.thresholds(x, memory);
            // Квант меньше шага f64: порогов нет, выход — сам вход
            let edge = MAX_QUANTA * self.p[0];
            if self.kind == 10 && x.abs() / self.p[0] >= MAX_QUANTA {
                return if x > 0.0 { (edge, f64::INFINITY) } else { (f64::NEG_INFINITY, -edge) };
            }
            (low.unwrap_or(f64::NEG_INFINITY), high.unwrap_or(f64::INFINITY))
        };
        let part = |(low, high): (f64, f64)| Branch {
            low,
            high,
            line: self.line(interior(low, high), memory),
        };
        let (low, high) = ends(x);
        if ends(x.next_up()).0 != x {
            return part((low, high));
        }
        // x — сам порог: решает выход в нём
        let (below, above) = (part((low, x)), part((x, high)));
        let y = self.output(x, memory);
        let miss = |b: &Branch| b.line.map_or(0.0, |l| (l.output(x) - y).abs());
        if miss(&below) < miss(&above) { below } else { above }
    }

    /// Вход `x`, известный с точностью `noise`: порог, на котором закон меняет выход
    /// скачком, если вход от него неотличим, иначе сам `x`. М-F-009.
    ///
    /// Числа вводят десятичными. В f64 они записаны с ошибкой, и вход 0,15 у ступени
    /// 0,1 оказался бы чуть ниже своей половины, а 0,45 — ровно на ней. Без этого
    /// правила ответ зависел бы от двоичной записи. Годится для входа, который
    /// встал; непрерывный проход через порог ищут по самому порогу.
    #[must_use]
    pub fn at_threshold(&self, x: f64, noise: f64, memory: &Memory) -> f64 {
        let stepped = self.is_relay() || self.kind == 10;
        // Ступени тоньше погрешности входа не различить: пусть решает сам вход
        if !stepped || (self.kind == 10 && noise >= 0.25 * self.p[0]) {
            return x;
        }
        let near = self.thresholds(x, memory).into_iter().flatten();
        let near = near.filter(|t| (t - x).abs() <= noise);
        near.fold(x, |best, t| if best == x || (t - x).abs() < (best - x).abs() { t } else { best })
    }

    /// Кусок закона вокруг `p` — внутренней точки ветви.
    fn line(&self, p: f64, memory: &Memory) -> Option<Line> {
        let [p1, p2, p3, ..] = self.p;
        let (r, s) = (p.abs(), if p < 0.0 { -1.0 } else { 1.0 });
        let through = |at: f64, value: f64, slope: f64| Line { at, value, slope };
        let level = self.p[0].abs();
        Some(match self.kind {
            2 if self.is_relay() && r > p2 + RELAY_BAND => through(s * p2, s * level, self.slope()),
            2 if !self.is_relay() && r > p3 => through(s * p3, s * level, self.slope()),
            2 if !self.is_relay() && r > p2 => through(s * p2, 0.0, level / (p3 - p2)),
            7 => return None,
            8 if r <= p2 / p1.abs() => through(0.0, 0.0, p1),
            9 if r > p2 => through(s * p2, 0.0, p1),
            10 if r / p1 >= MAX_QUANTA => through(0.0, 0.0, 1.0),
            11 => {
                let z = memory.output / p1;
                if p > z + p2 {
                    through(p2, 0.0, p1)
                } else if p < z - p2 {
                    through(-p2, 0.0, p1)
                } else {
                    through(p, memory.output, 0.0)
                }
            }
            12 => {
                let point = |i: usize| (self.p[2 * i], self.p[2 * i + 1]);
                match (1..self.points).find(|&i| p < point(i).0) {
                    Some(i) if p > point(0).0 => {
                        let ((x0, y0), (x1, y1)) = (point(i - 1), point(i));
                        through(x0, y0, (y1 - y0) / (x1 - x0))
                    }
                    _ => through(p, self.output(p, memory), 0.0),
                }
            }
            2..=6 | 8..=10 => through(p, self.output(p, memory), 0.0),
            _ => through(0.0, 0.0, 1.0),
        })
    }

    /// Наклон типа 2 за b; при πα/180 < η — ноль. М-F-008.
    pub(crate) fn slope(&self) -> f64 {
        let angle = core::f64::consts::PI * self.p[3] / 180.0;
        if angle < ETA { 0.0 } else { tan(angle) }
    }

    /// Наибольший наклон закона |dN/dx|; у реле — наклон за порогом, у многочлена
    /// — при |x| ≤ 1. По нему допуск выхода переносится на вход (М-F-013).
    #[must_use]
    pub fn steepness(&self) -> f64 {
        let [p1, p2, p3, ..] = self.p;
        match self.kind {
            2 if self.is_relay() => self.slope(),
            2 => (p1.abs() / (p3 - p2)).max(self.slope()),
            3..=6 => 0.0,
            7 => (1..=5).zip(self.p).fold(0.0, |a, (i, p)| a + f64::from(i) * p.abs()),
            8 | 9 | 11 => p1.abs(),
            12 => {
                let part = |i: usize| {
                    let [x0, y0, x1, y1] = [0, 1, 2, 3].map(|j| self.p[2 * i + j]);
                    ((y1 - y0) / (x1 - x0)).abs()
                };
                (0..self.points - 1).map(part).fold(0.0, f64::max)
            }
            _ => 1.0,
        }
    }

    /// `sign_of(x, P)` — знак входа в полосе: он у двух режимов разный.
    fn law(&self, x: f64, m: &Memory, was_outside: bool, sign_of: fn(f64, f64) -> f64) -> f64 {
        let [p1, p2, p3, p4, p5, ..] = self.p;
        match self.kind {
            2..=6 => self.relay_law(x, m, was_outside, sign_of),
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
    fn relay_law(
        &self,
        x: f64,
        m: &Memory,
        was_outside: bool,
        sign_of: fn(f64, f64) -> f64,
    ) -> f64 {
        let [c, a, b, ..] = self.p;
        let (r, s, level) = (x.abs(), sign(x), c.abs());
        let inner = r < a - RELAY_BAND;
        let beyond = |edge: f64| r > edge + RELAY_BAND;
        // H: в полосе установленная память даёт |c|·sign x
        let set = m.output.abs() > ETA && a > ETA;
        let held = || if set { level * sign_of(x, m.output) } else { m.output };
        match self.kind {
            2 if !self.is_relay() => {
                if r < a {
                    0.0
                } else if r <= b {
                    level * (x - a * s) / (b - a)
                } else {
                    s * (level + (r - b) * self.slope())
                }
            }
            2 if beyond(a) => s * (level + (r - a) * self.slope()),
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

/// Точка строго внутри промежутка, у бесконечного — рядом с конечным краем.
fn interior(low: f64, high: f64) -> f64 {
    match (low.is_finite(), high.is_finite()) {
        (true, true) => 0.5 * low + 0.5 * high,
        (true, false) => low + low.abs() + 1.0,
        (false, true) => high - high.abs() - 1.0,
        _ => 0.0,
    }
}

/// Тип 10: q·sign(x)·⌊|x|/q + 1/2⌋, половина — от нуля. М-F-009.
///
/// Частное и сумма с 1/2 в f64 ошибаются у середины кванта. Поэтому номер
/// уточняется сравнением с самим порогом (n + 1/2)q. Порог — тот же, что у
/// [`Nonlinearity::thresholds`]: у входа, который стоит на нём, половина кванта
/// достигнута (`f_process.md`, раздел 7, п. 2).
fn quantize(x: f64, q: f64) -> f64 {
    let ratio = x.abs() / q;
    if ratio >= MAX_QUANTA {
        return x;
    }
    let mut n = ratio.floor();
    // масштаб к q ∈ [1; 2): порог округляется одинаково на любых порядках
    let k = -exponent(q).unwrap_or(0);
    // Частное могло округлиться вверх до целого: тогда вход чуть ниже nq, а номер
    // уже верен.
    if ldexp(x.abs(), k) >= (n + 0.5) * ldexp(q, k) {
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
