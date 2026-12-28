//! Рисунок ТАУ-4: то, что у окна и файла обязано быть одинаковым.
//!
//! Пока здесь места подписей ([`place`]) и размеры текста ([`Font`]). SVG, PDF,
//! PNG, таблицы и формулы добавит подэтап 4.6 (ADR-0002).
//!
//! Все размеры — логические точки, начало — левый верхний угол поля, ось y вниз.
//! Слов здесь нет: текст приходит готовым, наружу идёт ссылка на него.

mod font;
mod labels;
mod scene;
mod shape;

pub use font::{Font, Part, Size, Style};
pub use labels::{
    Entry, Gaps, Label, Missed, Placed, Placement, Reason, Request, Side, Strip, StripPlace, place,
};
pub use scene::{Line, LineKind, Marker};
pub use shape::{Point, Rect};
