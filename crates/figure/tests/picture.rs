//! Рисунок целиком: стиль — из токенов, байты — из одного листа.
#![allow(clippy::disallowed_methods, clippy::disallowed_types, reason = "тест читает токены")]
#![allow(clippy::unwrap_used, reason = "отказ здесь — провал теста")]

use std::path::PathBuf;

use serde_json::Value as Json;
use tay4_figure::{
    Curve, Format, Guide, GuideLook, Look, MarkLook, Part, Picture, Point, Sample, Spot, Style,
    WrongSize, layout,
};

fn part(text: &str) -> Vec<Part> {
    vec![Part { text: text.into(), style: Style::Normal }]
}

/// Рисунок одной кривой в файл.
fn svg(looks: &[Look], quiet: bool) -> String {
    let line = [0.0, 100.0, 100.0, 50.0, f64::NAN, f64::NAN, 120.0, 40.0, 200.0, 80.0];
    let legend: Vec<_> = looks.iter().map(|_| part("A = 1")).collect();
    let place = layout(165.0, 100.0, &[vec!["0".into()]], &legend).unwrap();
    let curves =
        looks.iter().map(|look| Curve { look: *look, quiet, line: &line, markers: &[100.0, 50.0] });
    let guide = |look| Guide { look, line: &[0.0, 60.0, 300.0, 60.0], closed: false };
    let picture = Picture {
        width: 165.0,
        height: 100.0,
        layout: &place,
        grid: true,
        x_ticks: vec![(0.0, "0".into()), (80.0, "1".into())],
        y_ticks: vec![vec![(60.0, "0".into())]],
        names: vec![part("t, с"), part("y")],
        curves: curves.collect(),
        guides: vec![guide(GuideLook::Dashed), guide(GuideLook::Axis), guide(GuideLook::Leader)],
        marks: vec![Spot { look: MarkLook::Series, index: 0, at: Point { x: 10.0, y: 10.0 } }],
        labels: vec![(Point { x: 20.0, y: 30.0 }, part("a<\"b\"&\u{1}"))],
        legend: looks.iter().map(|look| Sample { look: *look, line: !quiet, mark: None }).collect(),
    };
    let files = picture.files(&[Format::Svg, Format::Pdf, Format::Png], &()).unwrap();
    assert!(files[1].starts_with(b"%PDF-1.4") && files[2].starts_with(b"\x89PNG"));
    String::from_utf8(files[0].clone()).unwrap()
}

/// Значения атрибута у всех контуров класса.
fn values<'a>(svg: &'a str, class: &str, name: &str) -> Vec<&'a str> {
    let class = format!("class=\"{class}\"");
    let name = format!(" {name}=\"");
    let own = svg.lines().filter(|line| line.contains(&class));
    own.map(|line| line.split_once(&name).map_or("", |(_, rest)| rest.split('"').next().unwrap()))
        .collect()
}

fn tokens() -> Json {
    let file =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/tokens/tokens.json");
    serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
}

/// У серии две кривые — L и φ: штрих у них разный, и он виден на образце в 10 мм.
#[test]
fn the_second_curve_has_its_own_dash() {
    for index in 0..9 {
        let look = |second| Look { index, held: index > 0, second };
        let svg = svg(&[look(false), look(true)], false);
        let dashes = values(&svg, "sample", "stroke-dasharray");
        // У каждой строки легенды — линия и маркер
        let (first, second) = (dashes[0], dashes[2]);
        assert_ne!(first, second, "{index}");
        let dash = second.split(' ').take(2).map(|v| v.parse::<f64>().unwrap());
        assert!(dash.sum::<f64>() < 8.0, "{index}: {second}");
    }
}

/// Толщины и штрихи — из `print` и `curve-style`: сменится токен — упадёт здесь.
#[test]
fn the_style_is_from_the_tokens() {
    let tokens = tokens();
    let print = |name: &str| tokens["print"][name]["$value"].as_f64().unwrap().to_string();
    let looks: Vec<_> =
        (0..9).map(|index| Look { index, held: index > 0, ..Look::default() }).collect();
    let svg = svg(&looks, false);
    // Нижняя кривая — первой, верхняя — последней
    let mut widths = values(&svg, "curve", "stroke-width");
    let mut dashes = values(&svg, "curve", "stroke-dasharray");
    widths.reverse();
    dashes.reverse();
    for (i, (width, dash)) in widths.iter().zip(&dashes).enumerate() {
        let own = &tokens["curve-style"][i.to_string()]["$extensions"]["org.tay4"];
        assert_eq!(*width, print(&format!("line-{}", own["line"].as_str().unwrap())), "{i}");
        let want: Vec<_> =
            own["print-dash-mm"].as_array().unwrap().iter().map(ToString::to_string).collect();
        assert_eq!(*dash, want.join(" "), "{i}");
    }
    assert_eq!((widths.len(), dashes.len()), (9, 9));
    for (class, name) in [
        ("grid", "line-grid"),
        ("frame", "line-frame"),
        ("axis", "line-axis"),
        ("guide", "line-unit"),
        ("mark", "marker-line"),
    ] {
        assert_eq!(values(&svg, class, "stroke-width"), [print(name)], "{class}");
    }
    assert_eq!(values(&svg, "guide", "stroke-dasharray"), ["2 1"]);
    // Выноска — поверх подложек, но под кривыми
    let place = |class: &str| svg.find(&format!("class=\"{class}\"")).unwrap();
    assert!(place("guide") < place("pad") && place("pad") < place("leader"));
    assert!(place("leader") < place("curve"));
    // Маркеры залиты только у текущей; она верхняя
    let mut fills = values(&svg, "marker", "fill");
    fills.reverse();
    assert_eq!(fills[0], "#000000");
    assert!(fills.len() == 9 && fills[1..].iter().all(|fill| *fill == "#ffffff"), "{fills:?}");
    let hex = |name: &str| tokens["print"][name]["$value"]["hex"].as_str().unwrap().to_lowercase();
    assert_eq!(values(&svg, "grid", "stroke"), [hex("grid-color")]);
    assert_eq!(values(&svg, "frame", "stroke"), [hex("ink")]);
    // Круг отметки: крайние точки — в поперечнике маркера
    let first = |class| {
        values(&svg, class, "d")[0].split(['M', 'Q', ' ']).nth(1).unwrap().parse::<f64>().unwrap()
    };
    let field: f64 =
        svg.split("<rect x=\"").nth(1).unwrap().split('"').next().unwrap().parse().unwrap();
    let radius = first("mark") - field - 10.0 * 25.4 / 96.0;
    assert!((2.0 * radius - tokens["print"]["marker"]["$value"].as_f64().unwrap()).abs() < 2e-3);
}

/// Вторая кривая текущей серии отличается от первой, у снимка штрих свой.
#[test]
fn second_curves_and_background() {
    let own = |held, second| Look { index: usize::from(held), held, second };
    let dash = |look| values(&svg(&[look], false), "curve", "stroke-dasharray")[0].to_owned();
    assert_eq!((dash(own(false, true)), dash(own(true, true))), ("2 1".into(), "1.5 0.75".into()));
    assert_eq!(values(&svg(&[own(true, false)], false), "marker", "d").len(), 1);
    // Фон — тонкой серой, без маркеров
    let quiet = svg(&[own(true, false)], true);
    assert_eq!(values(&quiet, "curve", "stroke"), ["#808080"]);
    assert!(values(&quiet, "marker", "d").is_empty());
    // Кривая из одних точек: в легенде линии нет
    assert_eq!(values(&quiet, "sample", "d").len(), 1);
}

#[test]
fn a_gap_breaks_the_line_and_foreign_text_is_safe() {
    let svg = svg(&[Look::default()], false);
    let d = values(&svg, "curve", "d")[0];
    assert_eq!((d.matches('M').count(), d.matches('L').count()), (2, 2));
    assert_eq!(values(&svg, "label", "aria-label"), ["a&lt;&quot;b&quot;&amp;"]);
}

fn lines(rows: &[tay4_figure::Row]) -> Vec<(usize, bool, String)> {
    let text = |row: &tay4_figure::Row| row.text.iter().map(|p| p.text.as_str()).collect();
    rows.iter().map(|row| (row.item, row.first, text(row))).collect()
}

/// Размеры листа: наименьшие, кегль, место под числа и легенду (3.4, раздел 10).
#[test]
fn the_sheet_is_laid_out() {
    let of = |w, h| layout(w, h, &[], &[]);
    let nan = f64::NAN;
    for (w, h) in
        [(39.9, 60.0), (501.0, 60.0), (80.0, 20.0), (nan, 60.0), (80.0, nan), (80.0, 501.0)]
    {
        assert_eq!(of(w, h), Err(WrongSize), "{w}×{h}");
    }
    let size = |w: f64| of(w, 60.0).unwrap().font * 72.0 / 96.0;
    assert!((size(165.0) - 9.0).abs() < 1e-12 && (size(60.0) - 9.0).abs() < 1e-12);
    assert!((size(57.0) - 8.55).abs() < 1e-12 && (size(40.0) - 8.0).abs() < 1e-12);
    // Длинное число отодвигает поле, а не обрезается
    let long = vec!["\u{2212}1,000002E6".to_owned()];
    let field = |labels: &[Vec<String>]| layout(165.0, 100.0, labels, &[]).unwrap().field;
    let (short, wide) = (field(&[vec!["1".into()]]), field(&[long.clone(), long]));
    assert!(wide.x > short.x + 40.0 && wide.width < short.width - 80.0);

    // Короткие подписи — в столбцы, длинная — в две строки, поле уступает место
    let five: Vec<_> = (0..5).map(|i| part(&format!("A = {i}"))).collect();
    let place = layout(165.0, 100.0, &[], &five).unwrap();
    assert_eq!(place.legend[1].at.y, place.legend[0].at.y);
    assert!(place.field.y + place.field.height + 30.0 < place.legend[0].at.y);
    assert!(place.field.height < short.height);
    let long = part("ЛАЧХ разомкнутой системы — A = 0,1755, K = 4,07396, Окно процесса 0…50 с");
    let place = layout(80.0, 60.0, &[], &[long.clone(), five[0].clone()]).unwrap();
    let rows = lines(&place.legend);
    assert_eq!(
        rows.iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(),
        [(0, true), (0, false), (0, false), (1, true)]
    );
    assert_eq!(rows[..3].iter().map(|r| r.2.as_str()).collect::<String>(), long[0].text);
    assert!(place.legend.windows(2).all(|p| p[0].at.y < p[1].at.y));
    let bottom = 60.0 * 96.0 / 25.4;
    assert!(place.legend.iter().all(|row| row.at.y < bottom));
    // Легенда, которая не оставила полю места, — отказ
    assert_eq!(layout(80.0, 60.0, &[], &vec![long; 9]), Err(WrongSize));
}
