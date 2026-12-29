//! PDF 1.4: одна страница, одни контуры. Шрифтов, дат и случайных меток в файле
//! нет, поэтому байты одинаковы всегда (отчёт 2.4, раздел 4).

use std::fmt::Write;

use miniz_oxide::deflate::compress_to_vec_zlib;

use crate::ink::{Gray, Item, Sheet, Step, number};
use crate::shape::Point;

/// Точек PDF в миллиметре.
const PT: f64 = 72.0 / 25.4;

fn path(out: &mut String, steps: &[Step]) {
    let mut at = Point { x: 0.0, y: 0.0 };
    let mut put = |points: &[Point], operator: &str| {
        for p in points {
            let _ = write!(out, "{} {} ", number(p.x), number(p.y));
        }
        let _ = writeln!(out, "{operator}");
    };
    for step in steps {
        match *step {
            Step::Move(p) => put(&[p], "m"),
            Step::Line(p) => put(&[p], "l"),
            // Квадратичных кривых в PDF нет: та же кривая третьей степени
            Step::Quad(c, p) => {
                let toward = |from: Point| Point {
                    x: from.x + (c.x - from.x) * 2.0 / 3.0,
                    y: from.y + (c.y - from.y) * 2.0 / 3.0,
                };
                put(&[toward(at), toward(p), p], "c");
            }
            Step::Close => put(&[], "h"),
        }
        if let Step::Move(p) | Step::Line(p) | Step::Quad(_, p) = *step {
            at = p;
        }
    }
}

fn shade(gray: Gray) -> String {
    number(f64::from(gray) / 255.0)
}

fn item(out: &mut String, sheet: &Sheet, Item { steps, fill, pen, clip, .. }: &Item) {
    out.push_str("q\n");
    if *clip {
        let f = &sheet.field;
        let [x, y, w, h] = [f.x, f.y, f.width, f.height].map(number);
        let _ = writeln!(out, "{x} {y} {w} {h} re W n");
    }
    if let Some(gray) = fill {
        let _ = writeln!(out, "{} g", shade(*gray));
    }
    if let Some(pen) = pen {
        let dash: Vec<_> = pen.dash.iter().copied().map(number).collect();
        let (gray, width) = (shade(pen.gray), number(pen.width));
        let _ = writeln!(out, "{gray} G {width} w 1 j [{}] 0 d", dash.join(" "));
    }
    path(out, steps);
    out.push_str(match (fill, pen) {
        (Some(_), Some(_)) => "B\nQ\n",
        (Some(_), None) => "f\nQ\n",
        (None, Some(_)) => "S\nQ\n",
        (None, None) => "n\nQ\n",
    });
}

/// Содержимое страницы: ось y вниз, единица — миллиметр, как в SVG.
pub(crate) fn content(sheet: &Sheet) -> String {
    let mut out = format!("{PT:.6} 0 0 -{PT:.6} 0 {} cm\n", number(sheet.height * PT));
    for one in &sheet.items {
        item(&mut out, sheet, one);
    }
    out
}

pub(crate) fn write(sheet: &Sheet) -> Vec<u8> {
    let (w, h) = (number(sheet.width * PT), number(sheet.height * PT));
    let stream = compress_to_vec_zlib(content(sheet).as_bytes(), 6);
    let length = stream.len();
    let objects = [
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 {w} {h}]/Resources<<>>/Contents 4 0 R>>")
            .into_bytes(),
        [
            format!("<</Length {length}/Filter/FlateDecode>>stream\n").as_bytes(),
            &stream,
            b"\nendstream",
        ]
        .concat(),
    ];
    // Вторая строка — знак двоичного файла
    let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (i, body) in objects.iter().enumerate() {
        let _ = writeln!(table, "{:010} 00000 n ", out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let start = out.len();
    let size = objects.len() + 1;
    let tail = format!("{table}trailer\n<</Size {size}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n");
    out.extend_from_slice(tail.as_bytes());
    out
}
