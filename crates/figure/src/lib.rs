//! Рисунок ТАУ-4: то, что у окна и файла обязано быть одинаковым.
//!
//! Здесь места подписей ([`place`]), размеры текста ([`Font`]) и сам рисунок в
//! SVG, PDF и PNG ([`Picture`]). Таблицы и формулы — позже (ADR-0002).
//!
//! Размеры — логические точки, 96 на дюйм, ось y вниз; начало — левый верхний
//! угол поля. Слов здесь нет: текст приходит готовым, наружу идёт ссылка на него.

mod font;
mod ink;
mod labels;
mod pdf;
mod picture;
mod png;
mod raster;
mod scene;
mod shape;
mod svg;

pub use font::{Font, Part, Size, Style};
pub use labels::{
    Entry, Gaps, Label, Missed, Placed, Placement, Reason, Request, Side, Strip, StripPlace, place,
};
pub use picture::{
    Curve, Format, Guide, GuideLook, Layout, Look, MarkLook, Picture, Row, Sample, Spot, Tick,
    WrongSize, layout,
};
pub use scene::{Line, LineKind, Marker};
pub use shape::{Point, Rect};
