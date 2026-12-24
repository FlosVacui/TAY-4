//! Линейные звенья W, R, H, G: типы 1–21, проверки, петля R–G
//! (М-B-010…М-B-015, М-B-020, М-B-030, М-B-032…М-B-034).

use tay4_core::pade::PadeOrder;
use tay4_core::poly::{RBig, is_negligible};
use tay4_core::{Dd, ETA, Error, Poly, Tf};

use crate::MAX_ORDER;
use crate::error::{BadElement, BuildError, Result};
use crate::formula::{Formula, FormulaError, FormulaReason};
use crate::scheme::{FORMULA_TYPE, Position};
use crate::value::{Letter, Scalar, Value};
use crate::variant::{LetterValues, Record, Variant};

/// Параметр после подстановки буквы. Пометка «буква» остаётся: её читает
/// тип 2 (М-B-011, М-B-014).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Param {
    pub(crate) number: Scalar,
    is_letter: bool,
}

/// Какие буквы подставляет сборка. М-B-014.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Substitution {
    /// Сборка «многочлены»: только A и B; C и D дают ноль (ОВ-А-8).
    Linear,
    /// Сборка «звенья»: A, B, C, D.
    Process,
}

/// Параметры записи после подстановки букв. М-B-014.
pub(crate) fn params(record: &Record, letters: &LetterValues, mode: Substitution) -> [Param; 20] {
    let mut out = [Param { number: Scalar::ZERO, is_letter: false }; 20];
    for (p, v) in out.iter_mut().zip(record.params()) {
        *p = match v {
            Value::Number(n) => Param { number: n.number(), is_letter: false },
            Value::Letter(l) => {
                let known = mode == Substitution::Process || matches!(l, Letter::A | Letter::B);
                let number = if known { letters.get(*l) } else { Scalar::ZERO };
                Param { number, is_letter: true }
            }
        };
    }
    out
}

/// Звенья W, R, H, G до выдачи накопленного MSG-007. М-B-030.
pub(crate) struct Links {
    built: [Option<Tf>; 4],
    bad: Vec<BadElement>,
}

impl Links {
    /// Построение по порядку W, R, H, G. `pade` — порядок дроби, если она будет
    /// подставлена: сборка «многочлены». М-B-030.
    ///
    /// # Errors
    /// MSG-008, MSG-012 и MSG-042 прерывают сборку сразу; остальное копится.
    pub(crate) fn build(
        variant: &Variant,
        letters: &LetterValues,
        mode: Substitution,
        pade: Option<PadeOrder>,
    ) -> Result<Self> {
        let mut out = Self { built: [const { None }; 4], bad: Vec::new() };
        for (i, position) in Position::LINKS.into_iter().enumerate() {
            let record = variant.selected(position);
            match build(record, letters, mode, pade) {
                Ok(tf) => out.built[i] = Some(tf),
                Err(Failure::Invalid(param)) => out.reject(record, param),
                Err(e) => return Err(e.into_error(record)),
            }
        }
        Ok(out)
    }

    /// Ещё одно неверное звено: N или воздействие. М-B-031.
    pub(crate) fn reject(&mut self, record: &Record, param: Option<usize>) {
        self.bad.push(element(record, param));
    }

    /// Накопленный отказ MSG-007.
    pub(crate) fn refusal(self) -> BuildError {
        BuildError::BadElements(self.bad)
    }

    /// Готовые звенья или накопленный MSG-007.
    pub(crate) fn finish(self) -> Result<[Tf; 4]> {
        match self.built {
            [Some(w), Some(r), Some(h), Some(g)] => Ok([w, r, h, g]),
            _ => Err(BuildError::BadElements(self.bad)),
        }
    }
}

/// Порядок системы N_c и его предел. М-B-032.
pub(crate) fn system_order(orders: [usize; 4]) -> Result<()> {
    match orders.iter().sum() {
        0 => Err(BuildError::ZeroOrder),
        order if order > MAX_ORDER => Err(BuildError::OrderTooHigh { order }),
        _ => Ok(()),
    }
}

/// Прямые коэффициенты звеньев и K = K∞_R·K∞_G. Считаются после проверки всех
/// звеньев: их отказ моложе MSG-007 (`b_scheme.md`, раздел 4). М-B-033, М-B-034.
pub(crate) fn direct_loop(variant: &Variant, links: [&Tf; 4]) -> Result<([Dd; 4], Dd)> {
    let mut direct = [Dd::ZERO; 4];
    for ((k, tf), position) in direct.iter_mut().zip(links).zip(Position::LINKS) {
        let place = || element(variant.selected(position), None);
        *k = tf.direct().map_err(|e| BuildError::link(place(), e))?;
    }
    let k = match direct[1].checked_mul(direct[3]) {
        // K далеко ниже η: в 1 + K и в сравнениях это ноль
        Err(Error::RangeLow) => Dd::ZERO,
        k => k.map_err(BuildError::assembly)?,
    };
    Ok((direct, k))
}

/// 1 + K неотличимо от нуля: |1 + K| < η. М-B-034.
pub(crate) fn is_degenerate(k: Dd) -> bool {
    (k + Dd::ONE).abs() < ETA.into()
}

/// Место отказа: позиция, тип и параметр.
fn element(record: &Record, param: Option<usize>) -> BadElement {
    BadElement { position: record.position(), kind: record.kind(), param }
}

/// Отказ при построении звена.
#[derive(Debug)]
enum Failure {
    /// Звено неверно: копится в список MSG-007. Внутри — параметр, который надо
    /// исправить, если его можно назвать.
    Invalid(Option<usize>),
    /// MSG-042 в коэффициентах звена.
    Range(Error),
    /// Прочий отказ, который прерывает сборку сразу.
    Fatal(BuildError),
}

impl Failure {
    fn formula(record: &Record, error: FormulaError) -> Self {
        Self::Fatal(BuildError::Formula { link: record.position(), error })
    }

    fn into_error(self, record: &Record) -> BuildError {
        match self {
            Self::Invalid(param) => BuildError::BadElements(vec![element(record, param)]),
            Self::Range(e) => BuildError::link(element(record, None), e),
            Self::Fatal(e) => e,
        }
    }
}

impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        Self::Range(e)
    }
}

type Built<T> = core::result::Result<T, Failure>;

/// Приведённый вид одного звена и ответ, годится ли оно своей позиции.
/// FR-SCH-026, FR-INP-026.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkView {
    /// Передаточная функция без Паде.
    pub tf: Tf,
    /// Почему звено не годится позиции: степени (MSG-007) или запаздывание в R
    /// (MSG-008). Такое звено показать можно, а систему с ним собрать нельзя.
    pub refusal: Option<BuildError>,
}

/// Приведённый вид выбранного звена W, R, H или G при данных A и B. Остальные
/// звенья не строятся. М-B-010…М-B-015, М-B-030.
///
/// `None` — позиция не линейное звено.
///
/// # Errors
/// Как у [`view_record`].
pub fn view(
    variant: &Variant,
    position: Position,
    letters: &LetterValues,
) -> Result<Option<LinkView>> {
    view_record(variant.selected(position), letters)
}

/// Приведённый вид отдельной записи: варианта для него не нужно.
///
/// `None` — запись не линейного звена.
///
/// # Errors
/// Передаточной функции нет: MSG-007 (нулевой знаменатель, τ < 0, N ≤ 0 у ПИД),
/// MSG-012, MSG-042.
pub fn view_record(record: &Record, letters: &LetterValues) -> Result<Option<LinkView>> {
    if !record.position().is_link() {
        return Ok(None);
    }
    let mode = Substitution::Linear;
    let tf = transfer(record, letters, mode, None).map_err(|e| e.into_error(record))?;
    let refusal = check(&tf, record, letters, mode, None).map_err(|e| e.into_error(record)).err();
    Ok(Some(LinkView { tf, refusal }))
}

/// Числитель, знаменатель и τ звена до проверок.
struct Raw {
    num: Vec<Dd>,
    den: Vec<Dd>,
    tau: f64,
}

impl Raw {
    /// Степени подходят: q > m (`strict`, позиция W) или q ≥ m. М-B-030.
    fn is_proper(&self, strict: bool) -> bool {
        let degree = |c: &[Dd]| {
            let zeros = c.iter().take_while(|x| x.is_zero()).count();
            (zeros < c.len()).then(|| c.len() - 1 - zeros)
        };
        let m = degree(&self.num).unwrap_or(0);
        degree(&self.den).is_some_and(|q| if strict { m < q } else { m <= q })
    }
}

/// Готовое звено с уже разобранной формулой или `None`, если оно не годится:
/// причину называет [`Links::build`]. М-B-030.
pub(crate) fn linear_link(
    record: &Record,
    letters: &LetterValues,
    mode: Substitution,
    pade: PadeOrder,
    formula: Option<&Formula>,
) -> Option<Tf> {
    let tf = transfer(record, letters, mode, formula).ok()?;
    check(&tf, record, letters, mode, Some(pade)).ok()?;
    Some(tf)
}

/// Построение звена и его проверка. М-B-010…М-B-015, М-B-020, М-B-030.
fn build(
    record: &Record,
    letters: &LetterValues,
    mode: Substitution,
    pade: Option<PadeOrder>,
) -> Built<Tf> {
    let tf = transfer(record, letters, mode, None)?;
    check(&tf, record, letters, mode, pade)?;
    Ok(tf)
}

/// Передаточная функция звена без проверки его степеней. М-B-010…М-B-015,
/// М-B-020. `parsed` — формула типа 21, если её уже разобрали.
fn transfer(
    record: &Record,
    letters: &LetterValues,
    mode: Substitution,
    parsed: Option<&Formula>,
) -> Built<Tf> {
    let raw = if record.kind() == FORMULA_TYPE {
        let value = match parsed {
            Some(f) => f.eval(letters.a, letters.b),
            None => Formula::parse(record.formula()).and_then(|f| f.eval(letters.a, letters.b)),
        };
        let v = value.map_err(|e| match e.reason {
            // низ диапазона — отказ MSG-042, как у прочих звеньев
            FormulaReason::NumberTooSmall => Failure::Range(Error::RangeLow),
            _ => Failure::formula(record, e),
        })?;
        Raw { num: v.num.coeffs().to_vec(), den: v.den.coeffs().to_vec(), tau: v.tau }
    } else {
        typed(record.kind(), &params(record, letters, mode))?
    };
    match Tf::new(&Poly::new(raw.num)?, &Poly::new(raw.den)?, raw.tau) {
        Err(Error::Delay) => Err(Failure::Invalid(delay_param(record.kind()))),
        // знаменатель тождественно нулевой
        Err(Error::DivisionByZero) => Err(Failure::Invalid(degree_param(record, letters, mode))),
        tf => Ok(tf?),
    }
}

/// Годится ли звено своей позиции. М-B-020, М-B-030.
fn check(
    tf: &Tf,
    record: &Record,
    letters: &LetterValues,
    mode: Substitution,
    pade: Option<PadeOrder>,
) -> Built<()> {
    let position = record.position();
    if position == Position::R && tf.delay() > 0.0 {
        let tau = delay_param(record.kind());
        return Err(Failure::Fatal(BuildError::DelayInR(element(record, tau))));
    }
    let proper = if position == Position::W { tf.is_strictly_proper() } else { tf.is_proper() };
    if !proper {
        return Err(Failure::Invalid(degree_param(record, letters, mode)));
    }
    // Степень вместе с Паде — только если дробь действительно подставится.
    // Превысить предел может лишь формула: у прочих типов q ≤ 4 (М-B-022).
    let added = pade.filter(|_| tf.delay() > 0.0).map_or(0, |o| o.order() as usize);
    if tf.order() + added > MAX_ORDER {
        let error = FormulaError::whole(FormulaReason::PadeDegreeTooHigh);
        return Err(Failure::formula(record, error));
    }
    Ok(())
}

/// Запаздывание готового звена `tf` точно: по десятичной записи параметра, буквы
/// или формулы. Ноль — если его нет или оно меньше η (М-B-020). М-F-012.
pub(crate) fn exact_delay(
    record: &Record,
    letters: &LetterValues,
    mode: Substitution,
    tf: &Tf,
) -> RBig {
    if tf.delay() == 0.0 {
        return RBig::ZERO;
    }
    let exact = if record.kind() == FORMULA_TYPE {
        let formula = Formula::parse(record.formula()).ok();
        formula.and_then(|f| f.exact_delay(letters.a, letters.b))
    } else {
        delay_param(record.kind()).map(|i| params(record, letters, mode)[i].number.exact())
    };
    // Формула, у которой точного значения нет: ближайшее f64.
    exact.unwrap_or_else(|| RBig::try_from(tf.delay()).unwrap_or(RBig::ZERO))
}

/// Номер параметра τ. М-B-010.
fn delay_param(kind: u8) -> Option<usize> {
    match kind {
        4 | 8 => Some(4),
        5 | 9 | 20 => Some(1),
        _ => None,
    }
}

/// Параметр, из-за нуля в котором степень знаменателя мала. М-B-030.
///
/// Проба: нулевой параметр, от которого зависит степень знаменателя,
/// заменяется единицей. Если звено стало верным, назван он. Если нужны все
/// такие параметры сразу, назван первый. Если не помогают и они, тип не
/// подходит позиции, и назвать нечего.
fn degree_param(record: &Record, letters: &LetterValues, mode: Substitution) -> Option<usize> {
    let candidates: &[usize] = match record.kind() {
        2 => &[3],
        3 | 7 | 14..=17 | 19 => &[1],
        4 | 5 => &[2, 3],
        9 => &[4, 5],
        10 | 11 => &[0],
        // от свободного члена: правка с наименьшей степенью
        12 => &[19, 18, 17, 16, 15, 14, 13, 12, 11, 10],
        18 => &[2],
        _ => &[],
    };
    let p = params(record, letters, mode);
    let strict = record.position() == Position::W;
    let helps = |indices: &[usize]| {
        let mut p = p;
        indices.iter().for_each(|&i| p[i].number = Scalar::finite(1.0));
        typed(record.kind(), &p).is_ok_and(|raw| raw.is_proper(strict))
    };
    let mut zeros = candidates.to_vec();
    zeros.retain(|&i| p[i].number.value() == 0.0);
    let one = zeros.iter().copied().find(|&i| helps(&[i]));
    one.or_else(|| zeros.first().copied().filter(|_| helps(&zeros)))
}

/// Сумма двух слагаемых с правилом нуля. М-B-003, М-B-011.
fn sum_or_zero(x: Dd, y: Dd) -> tay4_core::Result<Dd> {
    let s = x.checked_add(y)?;
    let majorant = x.abs().to_f64() + y.abs().to_f64();
    Ok(if is_negligible(s, majorant) { Dd::ZERO } else { s })
}

/// Звенья типов 1–20. М-B-010, М-B-011, М-B-012.
fn typed(kind: u8, p: &[Param; 20]) -> Built<Raw> {
    let v: [Dd; 20] = p.map(|x| x.number.value().into());
    let mul = |a: Dd, b: Dd| a.checked_mul(b);
    let add = |a: Dd, b: Dd| a.checked_add(b);
    let (zero, one) = (Dd::ZERO, Dd::ONE);
    let k = v[0];
    // (xp + 1)(yp + 1) = [xy, x + y, 1]
    let lags = |x: Dd, y: Dd| Ok::<_, Error>((mul(x, y)?, add(x, y)?));
    // (T²p² + 2λTp + 1)(xp + 1) = [T²x, T² + 2λTx, x + 2λT, 1]
    let oscillator = |x: Dd, t: Dd, damping: Dd| {
        let square = mul(t, t)?;
        let twice = mul(mul(damping, t)?, 2.0.into())?;
        Ok::<_, Error>([mul(square, x)?, add(square, mul(twice, x)?)?, add(x, twice)?])
    };
    let raw = |num: Vec<Dd>, den: Vec<Dd>, tau: Dd| Raw { num, den, tau: tau.to_f64() };
    Ok(match kind {
        1 => raw(vec![k], vec![one], zero),
        2 => {
            let (num, den) = real_pid(p, &v)?;
            raw(num, den, zero)
        }
        3 => raw(vec![k], vec![v[1], one], zero),
        4 => {
            let (a, b) = lags(v[2], v[3])?;
            raw(vec![mul(k, v[1])?, k], vec![a, b, one, zero], v[4])
        }
        5 => {
            let (a, b) = lags(v[2], v[3])?;
            raw(vec![k], vec![a, b, one], v[1])
        }
        6 => raw(vec![mul(k, v[1])?, k], vec![one, zero], zero),
        7 => {
            let (a, b) = lags(v[2], v[3])?;
            raw(vec![mul(k, a)?, mul(k, b)?, k], vec![v[1], one, zero], zero)
        }
        8 => {
            let [a, b, c] = oscillator(v[1], v[2], v[3])?;
            raw(vec![k], vec![a, b, c, one, zero], v[4])
        }
        9 => {
            let (a, b) = lags(v[2], v[3])?;
            let num = vec![mul(k, a)?, mul(k, b)?, k];
            let [a, b, c] = oscillator(v[4], v[5], v[6])?;
            raw(num, vec![a, b, c, one], v[1])
        }
        10 => raw(vec![one], vec![k, one], zero),
        11 => raw(vec![one, zero], vec![k, one], zero),
        12 => {
            let num = v[1..10].iter().map(|&b| mul(k, b)).collect::<tay4_core::Result<_>>()?;
            raw(num, v[10..].to_vec(), zero)
        }
        13 => raw(vec![k], vec![one, zero, zero], zero),
        14 => raw(vec![k, zero], vec![v[1], one], zero),
        15 => {
            let twice = mul(mul(v[2], v[1])?, 2.0.into())?;
            raw(vec![k], vec![mul(v[1], v[1])?, twice, one], zero)
        }
        16 => raw(vec![k], vec![mul(v[1], v[1])?, zero, one], zero),
        17 => raw(vec![-mul(k, v[1])?, k], vec![v[1], one], zero),
        18 => raw(vec![mul(k, v[1])?, k], vec![v[2], one], zero),
        19 => {
            let (num, den) = filtered_pid(&v)?;
            raw(num, den, zero)
        }
        20 => raw(vec![k], vec![one], v[1]),
        // Номер типа проверен в `Record`; сюда попасть нельзя.
        _ => return Err(Failure::Invalid(None)),
    })
}

type Fraction = (Vec<Dd>, Vec<Dd>);

/// Тип 2, реальный ПИД: K₁ + K₂/p + K₃p/(Tp + 1). М-B-011.
fn real_pid(p: &[Param; 20], v: &[Dd; 20]) -> tay4_core::Result<Fraction> {
    let [k1, k2, k3, t, ..] = *v;
    let kept = |i: usize| p[i].is_letter || p[i].number.value().abs() >= ETA;
    let (mut num, mut den) = if kept(2) {
        let n0 = sum_or_zero(k1.checked_mul(t)?, k3)?;
        let n1 = sum_or_zero(k1, k2.checked_mul(t)?)?;
        (vec![n0, n1, k2], vec![t, Dd::ONE, Dd::ZERO])
    } else {
        (vec![k1, k2], vec![Dd::ONE, Dd::ZERO])
    };
    if !kept(1) {
        num.pop();
        den.pop();
    }
    Ok((num, den))
}

/// Тип 19, ПИД с фильтром: Kp(1 + 1/(Ti·p) + Td·p/(1 + Td·p/N)). М-B-012.
fn filtered_pid(v: &[Dd; 20]) -> Built<Fraction> {
    let [kp, ti, td, n, ..] = *v;
    let mul = |a: Dd, b: Dd| a.checked_mul(b);
    if td.is_zero() {
        return Ok((vec![mul(kp, ti)?, kp], vec![ti, Dd::ZERO]));
    }
    if n <= Dd::ZERO {
        return Err(Failure::Invalid(Some(3)));
    }
    let filter = td.checked_div(n)?;
    let gain = Dd::ONE.checked_add(Dd::ONE.checked_div(n)?)?;
    let num = vec![mul(mul(mul(kp, ti)?, td)?, gain)?, mul(kp, ti.checked_add(filter)?)?, kp];
    Ok((num, vec![mul(ti, filter)?, ti, Dd::ZERO]))
}

#[cfg(test)]
mod tests;
