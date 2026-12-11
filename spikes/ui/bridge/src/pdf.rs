//! PDF из SVG ядра (п. 3 ADR, 2.4).
//!
//! Детерминизм (R-2.4-1). `svg2pdf` 0.13 со своим выводом текста недетерминирован:
//! шрифты лежат в `HashMap` со случайным `RandomState`, а метка подмножества
//! шрифта — SipHash, в который входит `usize` (4 байта в wasm32, 8 в x86_64).
//! Поэтому текст переводится в контуры заранее:
//! 1. `usvg` разбирает SVG со встроенными шрифтами и раскладывает текст в контуры;
//! 2. дерево пишется обратно в SVG (`preserve_text = false` — только контуры);
//! 3. `svg2pdf` без признака `text` переводит в PDF одни контуры: шрифтов,
//!    подмножеств и словарей с случайным порядком в файле нет.
//!
//! Цена: текст в PDF нельзя выделить и найти поиском. Для рисунков диаграмм
//! это приемлемо; для отчётов с текстом нужен свой вывод шрифтов (этап 5).
//!
//! Шрифты — KaTeX_Main и KaTeX_Math из пакета `katex`. Лицензия шрифтов —
//! **SIL OFL 1.1** (таблица `name`, записи 13–14), не MIT: MIT пакета относится
//! к коду. Системные шрифты не загружаются. Нужен `npm ci` в `spikes/ui`.

use std::sync::Arc;

const MAIN: &[u8] = include_bytes!("../../node_modules/katex/dist/fonts/KaTeX_Main-Regular.ttf");
const MATH: &[u8] = include_bytes!("../../node_modules/katex/dist/fonts/KaTeX_Math-Italic.ttf");

/// SVG с текстом → SVG, где текст заменён контурами.
pub fn outline_text(svg: &str) -> Result<String, String> {
    let mut db = usvg::fontdb::Database::new();
    db.load_font_data(MAIN.to_vec());
    db.load_font_data(MATH.to_vec());
    let opt = usvg::Options {
        fontdb: Arc::new(db),
        font_family: "KaTeX_Main".into(),
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_str(svg, &opt).map_err(|e| e.to_string())?;
    let w = usvg::WriteOptions { preserve_text: false, ..usvg::WriteOptions::default() };
    Ok(tree.to_string(&w))
}

/// SVG → PDF (только контуры). Ошибка — текстом.
pub fn from_svg(svg: &str) -> Result<Vec<u8>, String> {
    let paths = outline_text(svg)?;
    let tree = usvg::Tree::from_str(&paths, &usvg::Options::default()).map_err(|e| e.to_string())?;
    svg2pdf::to_pdf(&tree, svg2pdf::ConversionOptions::default(), svg2pdf::PageOptions::default())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{System, default_blocks, svg};

    #[test]
    fn pdf_is_deterministic() {
        // R-2.4-1: два вызова дают одинаковые байты; текста как шрифта в файле нет
        let s = System::new(&default_blocks()).unwrap();
        let text = svg::bode(&s, 500, 0.01, 100.0);
        let a = from_svg(&text).unwrap();
        let b = from_svg(&text).unwrap();
        assert_eq!(a, b);
        let has = |pat: &[u8]| a.windows(pat.len()).any(|w| w == pat);
        assert!(!has(b"/FontFile"), "в PDF не должно быть встроенных шрифтов");
        assert!(a.len() > 1000);
    }
}
