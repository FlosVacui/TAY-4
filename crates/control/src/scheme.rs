//! Состав схемы: девять позиций, библиотека типов, порядок блоков R и N
//! (FR-SCH-004, FR-SCH-006; `variant-v3.md`, раздел 4).

use core::fmt;

/// Позиция схемы. Порядок — `WRHGNfgvz`: так звенья идут в файле и в списках
/// сообщений. FR-SCH-006.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Position {
    /// Объект W.
    W,
    /// Регулятор R.
    R,
    /// Главная обратная связь H, вход y + z.
    H,
    /// Местная обратная связь G, вход u.
    G,
    /// Нелинейность N.
    N,
    /// Задание f.
    InF,
    /// Возмущение g, прибавляется к выходу W.
    InG,
    /// Воздействие v между первым и вторым блоком прямой цепи.
    InV,
    /// Помеха z на входе H.
    InZ,
}

impl Position {
    /// Все позиции по порядку `WRHGNfgvz`.
    pub const ALL: [Self; 9] =
        [Self::W, Self::R, Self::H, Self::G, Self::N, Self::InF, Self::InG, Self::InV, Self::InZ];
    /// Линейные звенья в порядке сборки (`b_scheme.md`, раздел 4).
    pub const LINKS: [Self; 4] = [Self::W, Self::R, Self::H, Self::G];
    /// Воздействия в порядке общего потока случайных чисел (М-F-007).
    pub const SIGNALS: [Self; 4] = [Self::InF, Self::InG, Self::InV, Self::InZ];

    /// Буква позиции в файле и сообщениях; регистр значим.
    #[must_use]
    pub const fn letter(self) -> char {
        match self {
            Self::W => 'W',
            Self::R => 'R',
            Self::H => 'H',
            Self::G => 'G',
            Self::N => 'N',
            Self::InF => 'f',
            Self::InG => 'g',
            Self::InV => 'v',
            Self::InZ => 'z',
        }
    }

    /// Позиция по букве.
    #[must_use]
    pub fn from_letter(letter: char) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.letter() == letter)
    }

    /// Линейное звено W, R, H или G?
    #[must_use]
    pub const fn is_link(self) -> bool {
        matches!(self, Self::W | Self::R | Self::H | Self::G)
    }

    /// Наибольший номер типа: 21 у звеньев, 12 у N, 10 у воздействий.
    /// FR-SCH-006.
    #[must_use]
    pub const fn max_type(self) -> u8 {
        match self {
            Self::W | Self::R | Self::H | Self::G => FORMULA_TYPE,
            Self::N => 12,
            Self::InF | Self::InG | Self::InV | Self::InZ => 10,
        }
    }

    /// Число параметров типа; `None`, если типа нет. `variant-v3.md`, раздел 4.
    #[must_use]
    pub fn param_count(self, kind: u8) -> Option<usize> {
        const LINKS: [u8; 21] = [1, 4, 2, 5, 4, 2, 4, 5, 7, 1, 1, 20, 1, 2, 3, 2, 2, 3, 4, 2, 0];
        const NONLINEAR: [u8; 12] = [0, 4, 2, 2, 3, 3, 5, 2, 2, 1, 3, 20];
        const SIGNALS: [u8; 10] = [4, 2, 9, 2, 2, 2, 2, 2, 3, 3];
        let table: &[u8] = match self {
            Self::W | Self::R | Self::H | Self::G => &LINKS,
            Self::N => &NONLINEAR,
            Self::InF | Self::InG | Self::InV | Self::InZ => &SIGNALS,
        };
        table.get(usize::from(kind).checked_sub(1)?).map(|&n| n.into())
    }
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.letter())
    }
}

/// Тип звена-формулы.
pub const FORMULA_TYPE: u8 = 21;

/// Порядок блоков R и N в прямой цепи. На многочлены не влияет: в линейных
/// расчётах N линейна. FR-SCH-004.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BlockOrder {
    /// Схема «R»: сначала R, затем N; точка x — выход R.
    #[default]
    RN,
    /// Схема «N»: сначала N, затем R; точка x — выход N.
    NR,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_the_file_alphabet() {
        let s: String = Position::ALL.iter().map(|p| p.letter()).collect();
        assert_eq!(s, "WRHGNfgvz");
        for p in Position::ALL {
            assert_eq!(Position::from_letter(p.letter()), Some(p));
            assert_eq!(p.to_string(), p.letter().to_string());
            assert_eq!(p.is_link(), Position::LINKS.contains(&p));
        }
        assert_eq!(Position::from_letter('w'), None);
        assert_eq!(BlockOrder::default(), BlockOrder::RN);
    }

    #[test]
    fn library_of_types() {
        for p in Position::ALL {
            let max = if p.is_link() {
                21
            } else if p == Position::N {
                12
            } else {
                10
            };
            assert_eq!(p.max_type(), max);
            assert_eq!(p.param_count(0), None);
            assert_eq!(p.param_count(max + 1), None);
            assert!((1..=max).all(|t| p.param_count(t).is_some_and(|n| n <= 20)));
        }
        // variant-v3.md, раздел 4
        let counts = |p: Position| -> Vec<usize> {
            (1..=p.max_type()).filter_map(|t| p.param_count(t)).collect()
        };
        assert_eq!(
            counts(Position::H),
            [1, 4, 2, 5, 4, 2, 4, 5, 7, 1, 1, 20, 1, 2, 3, 2, 2, 3, 4, 2, 0]
        );
        assert_eq!(counts(Position::N), [0, 4, 2, 2, 3, 3, 5, 2, 2, 1, 3, 20]);
        assert_eq!(counts(Position::InV), [4, 2, 9, 2, 2, 2, 2, 2, 3, 3]);
    }
}
