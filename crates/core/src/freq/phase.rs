//! Развёрнутая фаза: по корням (М-E-005) и продолжением с проверкой диском
//! (М-E-006). Скачки на нулях и полюсах мнимой оси — `e_freq.md`, §8.

use super::model::{Channel, Local, MAX_MULTIPLICITY, Side, multiplicity};
use super::search::AxisZero;
use super::series::{EXP_TERMS, Field, TWO_PI, turn, unit_phase};
use super::{AxisPoint, Cause, Gap, PhaseValue, Point, PointCode};
use crate::EPS_ZERO;
use crate::cancel::Cancel;
use crate::complex::{Complex, ComplexDd};
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::math::{atan2, exponent, ldexp};
use crate::poly::Bounded;
use crate::roots::{self, Roots, Status};
use crate::tf::Trust;

/// Бюджет продолжения фазы одной стороны и одного поиска: 50 000 подшагов.
/// М-E-006.
pub const MAX_STEPS: usize = 50_000;

/// 180/π в double-double.
const DEGREES: Dd = Dd::raw(57.295_779_513_082_32, -1.987_849_567_057_628_3e-15);
const PI: f64 = core::f64::consts::PI;
const TAU: f64 = core::f64::consts::TAU;

/// Участок, где направление вектора Z однозначно: образ не охватывает начало.
#[derive(Clone, Debug)]
struct Block {
    from: f64,
    anchor: Complex,
    /// Угол в начале участка — arg(anchor) + 2π·turns.
    turns: i64,
    /// Нуль на оси внутри участка и его кратность.
    zero: Option<(f64, usize)>,
}

/// Непрерывный угол числителя или знаменателя от ω = 0⁺.
#[derive(Clone, Debug)]
struct Track {
    order: usize,
    blocks: Vec<Block>,
    zeros: Vec<(Dd, usize)>,
    /// Продолжение дошло до этой частоты.
    end: f64,
    /// Дальше пройти нельзя: бюджет или неразрешимое место.
    stuck: bool,
}

fn full_len(side: &Side) -> usize {
    side.degree() + if side.groups.len() > 1 { EXP_TERMS } else { 1 }
}

/// Ряд с центром c для участка радиуса r: (ряд, ρ). `None` — r = 0.
pub(super) fn around<T: Field>(side: &Side, c: Dd, r: f64) -> Option<(Local<T>, f64)> {
    let s = exponent(r)? + 1;
    // концы участка округлены: радиус чуть больше
    Some((side.local(c, s, full_len(side)), ldexp(r, -s) * (1.0 + 1e-12)))
}

/// Отношение радиуса круга, в котором лежит весь образ участка, к расстоянию
/// от его центра до начала координат: меньше единицы — начала в круге нет.
/// М-E-006. Из ряда вынесены k корней в центре.
fn disc<T: Field>(mut r: Local<T>, k: usize, rho: f64) -> f64 {
    // границу слагаемого на корень не разделить
    if k > 0 && r.loose.value > 0.0 {
        return TURNED;
    }
    r.deflate(k);
    let q = (r.rest(0, rho) + r.loose.value) / r.sure(0);
    if q.is_nan() { TURNED } else { q }
}

/// То же для участка с центром c и радиусом r. Сначала ряд в f64 с его
/// границей ошибки; double-double — если f64 не различает значение и шум.
fn image(side: &Side, c: Dd, r: f64, k: usize) -> f64 {
    let Some((x, rho)) = around::<f64>(side, c, r) else { return TURNED };
    // вынос корня из ряда f64 оставил бы его ошибку в младшем члене
    if k == 0 && x.sure(0) > 63.0 * x.noise[0] {
        return disc(x, 0, rho);
    }
    around::<Dd>(side, c, r).map_or(TURNED, |(x, rho)| disc(x, k, rho))
}

/// Ответ [`image`], если участок слишком длинен для задержек.
const TURNED: f64 = 2.0;

/// Шаг вдоль оси частот. Он зависит только от уже пройденного.
#[derive(Clone, Copy, Debug)]
pub(super) struct Stride {
    /// Длина следующего участка.
    pub(super) width: f64,
    /// Длиннее этого участки недавно не проходили.
    limit: f64,
}

impl Stride {
    pub(super) fn new(width: f64) -> Self {
        Self { width, limit: f64::INFINITY }
    }

    /// Участок пройден с запасом q < 1: следующий — около 0,8 предела, но не
    /// длиннее недавно отвергнутого. Без этого шаг рос бы до отказа каждый раз.
    pub(super) fn passed(&mut self, q: f64) {
        self.width = (self.width * (0.8 / q).clamp(0.5, 4.0)).min(self.limit);
        self.limit *= 1.25;
    }

    /// Участок не пройден.
    pub(super) fn failed(&mut self, q: f64) {
        self.limit = 0.9 * self.width;
        self.width *= (0.7 / q).clamp(0.15, 0.7);
    }
}

/// Нуль стороны на оси около [a; b]: Ньютон по производной порядка m − 1
/// сходится к центру группы из m корней; кратность подтверждает [`multiplicity`]
/// с точностью double-double. Нуль левее или правее оси дальше шума сюда не
/// попадает.
fn seek_zero(side: &Side, a: f64, b: f64) -> Option<(Dd, usize)> {
    let w = b - a;
    let s = exponent(w)?;
    if side.max_rel() * ldexp(1.0, s) > 1.0 {
        return None;
    }
    let top = MAX_MULTIPLICITY.min(side.degree().max((side.groups.len() - 1) * 12));
    for m in 1..=top {
        let mut c = Dd::from_sum(a, b) * 0.5;
        for _ in 0..14 {
            let r: Local = side.local(c, s, m + 1);
            if r.z.abs(m) <= r.noise[m] {
                break;
            }
            let h = -(r.z.c[m - 1] / r.z.c[m]).re.ldexp(s) / Dd::from(m as f64);
            c = c + h;
            let x = c.to_f64();
            // простой корень вне участка: группы на оси здесь нет
            if !(x > a - w && x < b + w) {
                return None;
            }
            if h.to_f64().abs() < ldexp(x, -101) {
                break;
            }
        }
        let omega = c.to_f64();
        if omega <= a {
            continue;
        }
        let len = full_len(side).min(MAX_MULTIPLICITY + 1);
        let r: Local = side.local(c, s, len);
        if let Some(m) = multiplicity(&r, ldexp(omega, -98 - s), ldexp(omega, -s)) {
            return Some((c, m));
        }
    }
    None
}

/// Нули многочлена на положительной мнимой полуоси, по возрастанию.
pub(super) fn axis_zeros(f: &Bounded) -> Result<Vec<Dd>> {
    let side = Side::single(f);
    let c = f.poly().coeffs();
    let Some(k0) = exponent(c[0].hi()) else { return Ok(Vec::new()) };
    // граница Фудзивары: |z| ≤ 2·max|a_k/a₀|^(1/k)
    let bound = (1..c.len())
        .filter_map(|k| exponent(c[k].hi()).map(|e| (e + 1 - k0).div_euclid(k as i32) + 1))
        .max()
        .unwrap_or(0);
    let up_to = ldexp(1.0, (bound + 1).clamp(-1000, 1000));
    let track = Track::new(&side, up_to, &())?;
    Ok(track.zeros.into_iter().map(|z| z.0).collect())
}

impl Track {
    /// Продолжение от нуля до `up_to` или до неразрешимого места.
    ///
    /// Шаги зависят только от функции: ни конец пути, ни порядок запросов не
    /// выбирают номер оборота.
    fn new(side: &Side, up_to: f64, cancel: &dyn Cancel) -> Result<Self> {
        let q = side.order;
        let mut t = Self { order: q, blocks: Vec::new(), zeros: Vec::new(), end: 0.0, stuck: true };
        // участок у нуля: Z = (jω)^q·(c + …), М-E-006
        let mut s = 10.min(-exponent(side.max_rel()).unwrap_or(-2000) - 1);
        loop {
            if disc(side.local::<Dd>(Dd::ZERO, s, full_len(side)), q, 1.0) < 1.0 {
                break;
            }
            if s < -1000 {
                return Ok(t);
            }
            s -= 1;
        }
        let negative = side.lead.mantissa().re < Dd::ZERO;
        let anchor = Complex::new(if negative { -1.0 } else { 1.0 }, 0.0);
        let to = ldexp(1.0, s);
        t.blocks.push(Block { from: 0.0, anchor, turns: 0, zero: None });
        let (mut a, mut step) = (to, Stride::new(to));
        let mut budget = MAX_STEPS;
        let mut known: Option<(Dd, usize)> = None;
        // обычный шаг: доля частоты или поворот задержки на радиан. Нуль на оси
        // ищется, только когда шаг стал много короче
        let turn = 1.0 / side.max_rel();
        while a < up_to {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if budget == 0 {
                break;
            }
            budget -= 1;
            if let Some((zero, m)) = known {
                let r = (zero - Dd::from(a)).to_f64();
                let patch = image(side, zero, r, m) < 1.0;
                let b = (zero * 2.0 - Dd::from(a)).to_f64();
                if patch && b > a {
                    t.push(side, a, Some((zero.to_f64(), m)));
                    t.zeros.push((zero, m));
                    known = None;
                    (a, step) = (b, Stride::new(b - zero.to_f64()));
                    continue;
                }
                step.width = step.width.min(r / 2.0);
            }
            let w = step.width;
            let b = a + w;
            let q = image(side, Dd::from_sum(a, b) * 0.5, (b - a) * 0.5, 0);
            if q < 1.0 {
                t.push(side, a, None);
                a = b;
                step.passed(q);
                step.width = step.width.min(b);
                continue;
            }
            // найденный раньше нуль может лежать за другим, более близким
            if w < a.min(turn) / 256.0 && known.is_none_or(|(z, _)| z.to_f64() > b) {
                let near = seek_zero(side, a, b);
                known = match (known, near) {
                    (Some(k), Some(n)) if k.0 <= n.0 => known,
                    _ => near.or(known),
                };
            }
            step.failed(q);
            if step.width < ldexp(a, -46) {
                break;
            }
        }
        t.end = a;
        t.stuck = a < up_to;
        Ok(t)
    }

    fn push(&mut self, side: &Side, from: f64, zero: Option<(f64, usize)>) {
        let anchor = side.value(from.into()).z.dir(0);
        let turns = nearest_turn(self.angle(from, anchor, false), anchor.arg());
        self.blocks.push(Block { from, anchor, turns, zero });
    }

    /// Непрерывный угол в точке ω, где направление стороны — `dir`. `left` —
    /// предел слева, если в самой точке нуль.
    fn angle(&self, omega: f64, dir: Complex, left: bool) -> f64 {
        let i = self.blocks.partition_point(|b| b.from < omega).max(1) - 1;
        let Some(b) = self.blocks.get(i) else { return 0.0 };
        let base = b.anchor.arg() + TAU * b.turns as f64;
        if i == 0 {
            // Z/(j^q·c) > 0 в самом нуле
            let q = self.order;
            let turned = match q % 4 {
                0 => dir,
                1 => Complex::new(dir.im, -dir.re),
                2 => -dir,
                _ => Complex::new(-dir.im, dir.re),
            };
            return base + q as f64 * PI / 2.0 + (turned * b.anchor.conj()).arg();
        }
        let after = b.zero.filter(|z| !left && omega > z.0);
        let turned = dir * b.anchor.conj();
        match after {
            // нуль кратности m обходится справа: + m·π
            Some((_, m)) => {
                let turned = if m % 2 == 1 { -turned } else { turned };
                base + turned.arg() + m as f64 * PI
            }
            None => base + turned.arg(),
        }
    }
}

/// Аргумент в double-double: после поворота на ближайший угол f64 остаток мал,
/// и арктангенс равен отношению частей. Ошибка в f64 здесь сложилась бы из
/// округления частей и самой функции и вышла бы за 4u (ПД-10).
fn argument(z: ComplexDd) -> Dd {
    let angle = Dd::from(z.arg());
    let rest = z * unit_phase(angle);
    // |rest.im/rest.re| < 2⁻⁵¹: куб ниже double-double
    angle + rest.im / rest.re
}

/// Номер оборота k, при котором principal + 2πk ближе всего к углу.
fn nearest_turn(angle: f64, principal: f64) -> i64 {
    ((angle - principal) / TAU).round_ties_even() as i64
}

/// Непрерывное приращение аргумента множителя jω − r от 0 до ω. М-E-005.
fn root_turn(r: &roots::Group, omega: f64) -> f64 {
    let (a, b) = (r.center.re, r.center.im);
    let one = if a != 0.0 {
        atan2(-a * omega, a * a + b * (b - omega))
    } else if b > 0.0 && omega > b {
        // корень на оси обходится справа, §8
        PI
    } else {
        0.0
    };
    one * r.multiplicity as f64
}

/// Насколько корни в круге группы отклоняют сумму углов от угла центра, если
/// центр на расстоянии `d` от точки: μ·asin(r/d).
fn root_blur(r: &roots::Group, d: f64) -> f64 {
    if r.radius == 0.0 {
        return 0.0;
    }
    let x = r.radius / d;
    r.multiplicity as f64 * atan2(x, (1.0 - x * x).max(0.0).sqrt())
}

/// Откуда берётся номер оборота.
#[derive(Clone, Debug)]
enum Source {
    Tracks { num: Track, den: Track },
    Roots { num: Vec<roots::Group>, den: Vec<roots::Group> },
}

/// Развёрнутая фаза канала. М-E-005, М-E-006.
///
/// Угол берётся из самого значения канала, а продолжение или корни дают только
/// номер оборота: ошибка корня не портит фазу. Опора — предел при ω → 0⁺,
/// приведённый к [−180°; 180°).
#[derive(Clone, Debug)]
pub struct Phase<'a> {
    channel: &'a Channel,
    source: Source,
    /// Поправка опоры, рад: кратна 2π.
    shift: f64,
    /// Предел фазы при ω → 0⁺ в четвертях оборота: ЛФЧХ и панель.
    start: (i32, i32),
}

impl<'a> Phase<'a> {
    fn new(channel: &'a Channel, source: Source) -> Self {
        let minus = |s: &Side| i32::from(s.lead.mantissa().re < Dd::ZERO);
        let q = channel.order_at_zero();
        let raw = 2 * (minus(&channel.num) - minus(&channel.den)) + q;
        let start = (raw + 2).rem_euclid(4) - 2;
        let negative = minus(&channel.num) != minus(&channel.den);
        let panel = q - if negative { 2 } else { 0 };
        let shift = f64::from((start - raw) / 4) * TAU;
        Self { channel, source, shift, start: (start, panel) }
    }

    /// Фаза продолжением от ω = 0⁺ до `up_to`. М-E-006.
    ///
    /// Каждый участок пути подтверждён диском, исключающим начало координат.
    /// Если бюджета [`MAX_STEPS`] не хватило, дальше [`Phase::gap`] фаза —
    /// число с пометкой.
    ///
    /// # Errors
    /// [`Error::Cancelled`]; [`Error::NotFinite`].
    pub fn track(channel: &'a Channel, up_to: f64, cancel: &dyn Cancel) -> Result<Self> {
        if !up_to.is_finite() {
            return Err(Error::NotFinite);
        }
        // бюджет у каждой стороны свой: иначе трудный числитель не оставил бы
        // знаменателю ни одного шага
        let side = |s: &Side| Track::new(s, up_to.min(s.trusted_modulus()), cancel);
        let num = side(&channel.num)?;
        let den = side(&channel.den)?;
        Ok(Self::new(channel, Source::Tracks { num, den }))
    }

    /// Фаза по корням числителя и знаменателя. М-E-005.
    ///
    /// Корни — от [`roots::find`] для многочленов самого канала, см.
    /// [`Channel::ratio`]. `None` — по корням номер оборота не определён, нужен
    /// [`Phase::track`]: у канала разные запаздывания, корни не разделены или их
    /// не столько, или круг ошибки корня задевает мнимую ось. То же, если
    /// круги вместе могут сдвинуть сумму углов на пол-оборота: таковы группы
    /// высокой кратности. Корень точно на
    /// оси годится, только если его радиус — ноль: таков корень p = 0.
    #[must_use]
    pub fn from_roots(channel: &'a Channel, num: &Roots, den: &Roots) -> Option<Self> {
        let ready = num.status() == Status::Ready && den.status() == Status::Ready;
        ready.then(|| Self::from_groups(channel, num.groups(), den.groups()))?
    }

    pub(super) fn from_groups(
        channel: &'a Channel,
        num: &[roots::Group],
        den: &[roots::Group],
    ) -> Option<Self> {
        let count = |r: &[roots::Group]| r.iter().map(|r| r.multiplicity).sum::<usize>() as i64;
        let degree = channel.num.degree() as i64 - channel.den.degree() as i64;
        let sided = |r: &roots::Group| {
            let exact = r.center.re == 0.0 && r.radius == 0.0;
            r.center.is_finite() && (r.side() != roots::Side::Axis || exact)
        };
        // круг ближе всего к точке оси напротив центра
        let blur = |r: &roots::Group| root_blur(r, r.center.re.abs());
        let usable = channel.is_rational()
            && count(num) - count(den) == degree
            && num.iter().chain(den).all(sided)
            && num.iter().chain(den).map(blur).sum::<f64>() < 3.0;
        usable.then(|| Self::new(channel, Source::Roots { num: num.to_vec(), den: den.to_vec() }))
    }

    /// Предел фазы при ω → 0⁺, градусы, в [−180; 180). М-E-005.
    #[must_use]
    pub fn start(&self) -> f64 {
        f64::from(self.start.0) * 90.0
    }

    /// Поправка к фазе ЛФЧХ, которая даёт ветвь панели запасов: 90°q при c > 0
    /// и 90°q − 180° при c < 0. Кратна 360°. М-E-011.
    #[must_use]
    pub fn panel_shift(&self) -> f64 {
        f64::from(self.start.1 - self.start.0) * 90.0
    }

    /// Участок, где номер оборота неизвестен: от последней подтверждённой
    /// частоты. `None` — путь пройден. М-E-006.
    #[must_use]
    pub fn gap(&self, up_to: f64) -> Option<Gap> {
        let end = self.reach();
        (end < up_to).then(|| {
            let cause = if end >= self.channel.trusted_modulus() {
                Cause::Untrusted
            } else {
                Cause::Unresolved
            };
            Gap { from: end, to: up_to, cause }
        })
    }

    pub(super) fn channel(&self) -> &'a Channel {
        self.channel
    }

    /// Та же фаза, если это продолжение не короче `up_to`; иначе — новое
    /// продолжение: поиску нужны нули на оси с точностью double-double.
    pub(super) fn tracked(&self, up_to: f64, cancel: &dyn Cancel) -> Result<Self> {
        if let Source::Tracks { num, den } = &self.source {
            let wanted = up_to.min(self.channel.trusted_modulus());
            let done = |t: &Track| t.end >= wanted || t.stuck;
            if done(num) && done(den) {
                return Ok(self.clone());
            }
        }
        Self::track(self.channel, up_to, cancel)
    }

    /// Нули сторон на оси, по возрастанию; совпавшие объединены.
    pub(super) fn axis_zeros(&self) -> Vec<AxisZero> {
        let mut r: Vec<AxisZero> = Vec::new();
        if let Source::Tracks { num, den } = &self.source {
            r.extend(num.zeros.iter().map(|&(omega, m)| AxisZero { omega, num: m, den: 0 }));
            for &(omega, m) in &den.zeros {
                let near = |z: &&mut AxisZero| {
                    (z.omega - omega).abs().to_f64() <= omega.to_f64() * EPS_ZERO
                };
                match r.iter_mut().find(near) {
                    Some(z) => z.den = m,
                    None => r.push(AxisZero { omega, num: 0, den: m }),
                }
            }
        }
        r.sort_by(|a, b| a.omega.to_f64().total_cmp(&b.omega.to_f64()));
        r
    }

    /// На участке [a; b] фаза заведомо не достигает ни одного нужного уровня
    /// 180° + 360°k. Проверяется, только если участок делит вынесенная
    /// задержка: её вклад в фазу известен точно.
    pub(super) fn misses(&self, a: f64, b: f64, wanted: &dyn Fn(f64) -> bool) -> bool {
        let tau = self.channel.tau.to_f64();
        if (tau * (b - a)).abs() <= 0.5 {
            return false;
        }
        let mut spread = (tau * (b - a) * 0.5).abs();
        for side in [&self.channel.num, &self.channel.den] {
            let turn = image(side, Dd::from_sum(a, b) * 0.5, (b - a) * 0.5, 0);
            if turn >= 1.0 {
                return false;
            }
            // центр круга — не само значение: слагаемое, известное лишь
            // границей, в центр не входит. Два вектора из круга расходятся не
            // больше чем на его двойной угол
            let whole = if side.groups.len() > 1 { 2.0 } else { 1.0 };
            spread += whole * atan2(turn, (1.0 - turn * turn).sqrt());
        }
        let Ok(p) = self.channel.at(0.5 * (a + b)) else { return false };
        let PhaseValue { degrees: Ok(phi), .. } = self.at(&p) else { return false };
        let spread = spread * (180.0 / PI) + 1.0;
        // уровней на участке слишком много: проще разделить его
        if spread >= 1e6 {
            return false;
        }
        let mut level = 360.0 * ((phi - spread - 180.0) / 360.0).ceil() + 180.0;
        while level <= phi + spread {
            if wanted(level) {
                return false;
            }
            level += 360.0;
        }
        true
    }

    /// Последняя частота, где номер оборота подтверждён.
    pub(super) fn reach(&self) -> f64 {
        match &self.source {
            Source::Tracks { num, den } => num.end.min(den.end),
            Source::Roots { .. } => f64::INFINITY,
        }
    }

    /// Нули и полюсы канала на мнимой оси, найденные на пути: в них фаза
    /// скачет на mπ. §8.
    #[must_use]
    pub fn axis_points(&self) -> Vec<AxisPoint> {
        let mut r: Vec<AxisPoint> = Vec::new();
        let mut add = |omega: f64, zeros: usize, poles: usize| {
            let near = |p: &&mut AxisPoint| (p.omega - omega).abs() <= omega * 1e-14;
            if let Some(p) = r.iter_mut().find(near) {
                p.zeros += zeros;
                p.poles += poles;
            } else {
                r.push(AxisPoint { omega, zeros, poles });
            }
        };
        match &self.source {
            Source::Tracks { num, den } => {
                num.zeros.iter().for_each(|z| add(z.0.to_f64(), z.1, 0));
                den.zeros.iter().for_each(|z| add(z.0.to_f64(), 0, z.1));
            }
            Source::Roots { num, den } => {
                let axis = |z: &&roots::Group| z.center.re == 0.0 && z.center.im > 0.0;
                num.iter().filter(axis).for_each(|z| add(z.center.im, z.multiplicity, 0));
                den.iter().filter(axis).for_each(|z| add(z.center.im, 0, z.multiplicity));
            }
        }
        r.retain(|p| p.zeros != p.poles);
        r.sort_by(|a, b| a.omega.total_cmp(&b.omega));
        r
    }

    /// Развёрнутая фаза в точке, посчитанной тем же каналом. М-E-005,
    /// М-E-006.
    ///
    /// Дальше конца пути номер оборота не подтверждён: ответ — число с
    /// пометкой.
    #[must_use]
    pub fn at(&self, point: &Point) -> PhaseValue {
        let trust = point.phase_trust();
        if let Some(code) = point.no_phase() {
            return PhaseValue { degrees: Err(code), trust };
        }
        let omega = point.omega();
        if omega == 0.0 {
            return PhaseValue { degrees: Ok(self.start()), trust };
        }
        let (principal, turns, doubt) = self.turns(point);
        let trust = if doubt { trust.max(Trust::Unreliable) } else { trust };
        let delay = turn(self.channel.tau, omega.into());
        let radians = TWO_PI * turns + principal - delay;
        let degrees = (radians * DEGREES).to_f64();
        if degrees.is_finite() {
            PhaseValue { degrees: Ok(degrees), trust }
        } else {
            PhaseValue { degrees: Err(PointCode::DelayOverflow), trust: Trust::Undefined }
        }
    }

    /// Главный угол F, номер оборота и сомнение в нём.
    fn turns(&self, point: &Point) -> (Dd, f64, bool) {
        let omega = point.omega();
        let sides = &point.sides;
        let principal = argument(sides.value);
        let (angle, slack, known) = match &self.source {
            Source::Tracks { num, den } => {
                let known = omega <= num.end.min(den.end);
                let a = num.angle(omega, sides.num, sides.common_zero)
                    - den.angle(omega, sides.den, sides.common_zero);
                (a, 1e-6, known)
            }
            Source::Roots { num, den } => {
                let sum = |r: &[roots::Group]| r.iter().map(|r| root_turn(r, omega)).sum::<f64>();
                let blur = |r: &roots::Group| {
                    root_blur(r, Complex::new(r.center.re, r.center.im - omega).abs())
                };
                let slack = num.iter().chain(den).map(blur).sum::<f64>();
                let start = f64::from(self.start.0) * PI / 2.0 - self.shift;
                (start + sum(num) - sum(den), 1e-6 + slack, true)
            }
        };
        let turns = (angle + self.shift - principal.to_f64()) / TAU;
        let whole = turns.round_ties_even();
        // сумма углов обязана совпасть с углом самого значения
        (principal, whole, !known || (turns - whole).abs() * TAU > slack)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Poly;
    use crate::freq::Term;

    /// Слагаемое, известное лишь границей, на корень не делится: обход нуля на
    /// таком участке ничего не доказывает.
    #[test]
    fn detour_needs_every_term_in_the_series() {
        let poly = |c: &[f64]| Bounded::from(&Poly::new(c.to_vec()).unwrap());
        let term = |tau: f64| Term::new(vec![poly(&[1.0, 0.0, 1.0])], tau.into()).unwrap();
        let one = Term::new(vec![poly(&[1.0])], Dd::ZERO).unwrap();
        let ch = Channel::new(&[term(0.0), term(5.0)], &[one]).unwrap();
        assert_eq!(image(&ch.num, Dd::ONE, 0.4, 1), TURNED);
        assert!(image(&ch.num, Dd::ONE, 0.01, 1) < 1.0);
    }
}
