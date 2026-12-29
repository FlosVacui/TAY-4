//! SVG: одна единица — миллиметр. Текст — контурами, сами слова — в `aria-label`.

use std::fmt::Write;

use crate::ink::{Gray, Item, Sheet, Step, number};

fn path(steps: &[Step]) -> String {
    let mut d = String::with_capacity(steps.len() * 16);
    let mut put = |letter: char, points: &[crate::shape::Point]| {
        d.push(letter);
        for (i, p) in points.iter().enumerate() {
            let gap = if i > 0 { " " } else { "" };
            let _ = write!(d, "{gap}{} {}", number(p.x), number(p.y));
        }
    };
    for step in steps {
        match *step {
            Step::Move(p) => put('M', &[p]),
            Step::Line(p) => put('L', &[p]),
            Step::Quad(c, p) => put('Q', &[c, p]),
            Step::Close => put('Z', &[]),
        }
    }
    d
}

fn color(gray: Gray) -> String {
    format!("#{gray:02x}{gray:02x}{gray:02x}")
}

fn escaped(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            // Управляющих знаков XML не допускает
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn item(out: &mut String, Item { class, text, steps, fill, pen, clip }: &Item) {
    let fill = fill.map_or("none".to_owned(), color);
    let _ = write!(out, r#"<path class="{class}" fill="{fill}""#);
    if let Some(pen) = pen {
        let _ =
            write!(out, r#" stroke="{}" stroke-width="{}""#, color(pen.gray), number(pen.width));
        if !pen.dash.is_empty() {
            let dash: Vec<_> = pen.dash.iter().copied().map(number).collect();
            let _ = write!(out, r#" stroke-dasharray="{}""#, dash.join(" "));
        }
    }
    if *clip {
        out.push_str(r#" clip-path="url(#field)""#);
    }
    if !text.is_empty() {
        let _ = write!(out, r#" aria-label="{}""#, escaped(text));
    }
    let _ = writeln!(out, r#" d="{}"/>"#, path(steps));
}

pub(crate) fn write(sheet: &Sheet) -> Vec<u8> {
    let [w, h, x, y, fw, fh] = [
        sheet.width,
        sheet.height,
        sheet.field.x,
        sheet.field.y,
        sheet.field.width,
        sheet.field.height,
    ]
    .map(number);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\" stroke-linejoin=\"round\">\n\
         <clipPath id=\"field\"><rect x=\"{x}\" y=\"{y}\" width=\"{fw}\" height=\"{fh}\"/></clipPath>\n\
         <rect width=\"{w}\" height=\"{h}\" fill=\"#ffffff\"/>\n"
    );
    for one in &sheet.items {
        item(&mut out, one);
    }
    out.push_str("</svg>\n");
    out.into_bytes()
}
