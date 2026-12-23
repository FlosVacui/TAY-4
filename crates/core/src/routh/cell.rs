//! Близость корней к мнимой оси и содержимое клетки (М-D-009, М-D-010).

use core::fmt;

use super::RootCount;
use crate::complex::Complex;

/// Группа неразличимых корней: выход поиска корней (М-C-017…019).
///
/// Простой корень — группа из одного. Нулевые корни входят тоже: c = r = s = 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RootGroup {
    /// Центр c (М-C-018).
    pub center: Complex,
    /// Кратность μ.
    pub multiplicity: usize,
    /// r — оценка ошибки самого центра, а не радиус покрытия группы.
    ///
    /// У простого корня это r из М-C-017. У группы радиус покрытия М-C-018,
    /// шаг 5, не годится: у (p + 1)²⁵ он 55 при верном центре, и близость к оси
    /// осталась бы нерешённой.
    pub radius: f64,
    /// s — сдвиг корня от шума ввода ρ = 2⁻⁵³ (М-C-019).
    pub noise: f64,
}

/// Близость к мнимой оси. М-D-009.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AxisProximity {
    /// Есть точные корни на оси: R₀ > 0.
    Exact,
    /// Точных нет, но подтверждена группа в полосе шума ввода.
    Noise,
    /// Все корни вне полосы.
    Away,
    /// «Близость к оси не определена»: точности корней не хватило.
    Unresolved,
}

/// Близость и число корней в полосе. М-D-009.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Proximity {
    /// Вывод и его основание — для подсказки клетки.
    pub state: AxisProximity,
    /// Корни подтверждённых групп в полосе, с кратностями. На R₊ и R₀ не влияет.
    pub roots: usize,
}

impl Proximity {
    /// Ставить ли звёздочку. М-D-009, М-D-010.
    #[must_use]
    pub const fn is_near(self) -> bool {
        matches!(self.state, AxisProximity::Exact | AxisProximity::Noise)
    }
}

/// Проверка корней на близость к мнимой оси. М-D-009.
///
/// `groups(0)` — группы обычного счёта, `groups(1)`, `groups(2)`, … — всё более
/// точного по тому же входу; `None` — точнее нельзя или корни не найдены.
/// Уточнение запрашивается, только пока какой-то круг задевает край полосы.
pub fn axis_proximity(
    count: RootCount,
    mut groups: impl FnMut(u32) -> Option<Vec<RootGroup>>,
) -> Proximity {
    let mut roots = 0;
    let mut resolved = false;
    for level in 0.. {
        let Some(found) = groups(level) else { break };
        let re = |g: &RootGroup| g.center.re.abs();
        let inside = |g: &&RootGroup| re(g) + g.radius <= g.noise;
        let outside = |g: &RootGroup| re(g) - g.radius > g.noise;
        roots = found.iter().filter(inside).map(|g| g.multiplicity).sum();
        // NaN не попадает ни туда, ни сюда и остаётся неразрешённым.
        resolved = found.iter().all(|g| inside(&g) || outside(g));
        if resolved {
            break;
        }
    }
    let state = if count.axis > 0 {
        AxisProximity::Exact
    } else if roots > 0 {
        AxisProximity::Noise
    } else if resolved {
        AxisProximity::Away
    } else {
        AxisProximity::Unresolved
    };
    Proximity { state, roots }
}

/// Содержимое клетки таблицы, три знака. М-D-010.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cell {
    /// Число правых корней и признак близости к оси.
    Count {
        /// R₊.
        right: usize,
        /// Близость к оси подтверждена.
        near_axis: bool,
    },
    /// Вырождение узла (в CONTROL — MSG-011).
    Degenerate,
    /// Численный отказ Рауса.
    Failed,
}

impl fmt::Display for Cell {
    /// Ровно три знака; при R₊ ≥ 10 звёздочке места нет.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Count { right, near_axis } if right < 10 => {
                write!(f, " {right}{}", if near_axis { '*' } else { ' ' })
            }
            Self::Count { right, .. } => write!(f, "{right:>3}"),
            Self::Degenerate => f.write_str(" В "),
            Self::Failed => f.write_str(" - "),
        }
    }
}
