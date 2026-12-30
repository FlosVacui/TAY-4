//! Вывод: рисунок и точки кривых (ADR-0004, раздел 6). Система не нужна: счёт
//! уже был.

use std::sync::atomic::AtomicBool;

use tay4_api::diagram::{
    Axis, Curve, CurveRole, Diagram, DiagramKind, Frame, Join, Jump, JumpNode, MarkKind, Param,
    PointRun, Range, Scale, TickRule, Viewport, Zoom,
};
use tay4_api::figure::{
    FigureCurve, FigureFormat, FigureGuide, FigureGuideKind, FigureLabel, FigureLayout, FigureMark,
    FigureRequest, FigureSample, FigureStyle, FigureTick,
};
use tay4_api::labels::{FieldPoint, LabelPart, LabelStyle};
use tay4_api::number::Unit;

use super::*;

fn answer(study: Study, columns: Vec<Vec<f64>>, cancel: &dyn Cancel) -> Outcome {
    let meta = request(system(&[], "", ""), study).meta;
    run(&Envelope { meta, columns, blobs: Vec::new() }, &mut Log::default(), cancel)
}

fn files(study: Study, columns: Vec<Vec<f64>>) -> Vec<Vec<u8>> {
    match answer(study, columns, &()) {
        Outcome::Done(done) => done.blobs,
        other => panic!("{other:?}"),
    }
}

fn refusal(study: Study, columns: Vec<Vec<f64>>) -> Problem {
    match answer(study, columns, &()) {
        Outcome::Failed(problem, None) => problem,
        other => panic!("{other:?}"),
    }
}

fn curve(id: &str, y: u32, param: Option<u32>) -> Curve {
    Curve {
        id: id.into(),
        role: CurveRole::Main,
        axis: 0,
        x: 0,
        y,
        param: param.map(|col| Param { quantity: Quantity::Omega, col }),
        join: Join::Line,
        runs: Vec::new(),
        jumps: Vec::new(),
        subject: Vec::new(),
    }
}

fn diagram(curves: Vec<Curve>) -> Diagram {
    let axis = Axis {
        quantity: Quantity::Time,
        unit: Unit::S,
        scale: Scale::Linear,
        ticks: TickRule::Nice125,
    };
    let range = Range { from: 0.0, to: 1.0 };
    Diagram {
        kind: DiagramKind::Process,
        frame: Frame::Plain,
        x: axis,
        y: vec![axis],
        curves,
        marks: Vec::new(),
        guides: Vec::new(),
        home: Viewport { x: range, y: vec![range] },
        zoom: Zoom::Free,
    }
}

fn csv(diagrams: Vec<Diagram>, names: &[&[&str]], decimal: DecimalSign) -> Study {
    let own = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let header = own(&["серия", "кривая", "параметр", "x", "y", "код"]);
    let series = own(&["текущая", "A = 1"][..names.len()]);
    let names = names.iter().map(|n| own(n)).collect();
    Study::CurvesCsv { diagrams, series, names, header, decimal }
}

/// FR-OUT-020: строка на точку, у скачка — две, пустая точка — с причиной.
#[test]
fn curves_go_to_csv() {
    let mut y = curve("y", 1, None);
    y.jumps = vec![Jump { at: 1, node: JumpNode::Left }];
    y.runs = vec![
        PointRun { from: 3, to: 3, code: PointCode::Overflow, empty: true },
        PointRun { from: 4, to: 4, code: PointCode::PhaseUnreliable, empty: false },
    ];
    let columns = vec![
        vec![0.0, 0.1, 0.1, 0.3, 1e-7],
        vec![1.0, 0.1 + 0.2, -2.5, f64::NAN, 1e300],
        vec![1.0, 2.0, 3.0, 4.0, 5.0],
    ];
    let all = vec![diagram(vec![y, curve("z", 2, Some(2))]), diagram(vec![curve("y", 0, None)])];
    let names: &[&[&str]] = &[&["y; A = 0,5", "=z"], &["y"]];
    let text = |sign| {
        let done = files(csv(all.clone(), names, sign), columns.clone());
        assert_eq!(done.len(), 1);
        String::from_utf8(done[0].clone()).unwrap()
    };
    let comma = text(DecimalSign::Comma);
    let lines: Vec<_> = comma.lines().collect();
    assert_eq!(
        lines[..9],
        [
            "\u{feff}серия;кривая;параметр;x;y;код",
            "текущая;\"y; A = 0,5\";;0;1;",
            "текущая;\"y; A = 0,5\";;0,1;0,30000000000000004;",
            "текущая;\"y; A = 0,5\";;0,1;-2,5;",
            "текущая;\"y; A = 0,5\";;0,3;;overflow",
            "текущая;\"y; A = 0,5\";;1e-7;1e300;phaseUnreliable",
            "текущая;'=z;1;0;1;",
            "текущая;'=z;2;0,1;2;",
            "текущая;'=z;3;0,1;3;",
        ]
    );
    assert_eq!(lines.len(), 1 + 3 * 5);
    assert_eq!(lines[11], "A = 1;y;;0;0;");
    let dot = text(DecimalSign::Dot);
    assert_eq!(dot.lines().nth(2), Some("текущая,\"y; A = 0,5\",,0.1,0.30000000000000004,"));

    // Имён не столько, сколько кривых, и столбца нет
    let one = || vec![diagram(vec![curve("y", 1, None)])];
    let bad = Some(ReasonCode::BadRequest);
    assert_eq!(refusal(csv(one(), &[&[]], DecimalSign::Dot), columns.clone()).reason, bad);
    assert_eq!(refusal(csv(one(), &[], DecimalSign::Dot), columns.clone()).reason, bad);
    assert_eq!(refusal(csv(one(), &[&["y"]], DecimalSign::Dot), vec![vec![]]).reason, bad);
    let lost = csv(vec![diagram(vec![curve("y", 1, Some(9))])], &[&["y"]], DecimalSign::Dot);
    assert_eq!(refusal(lost, columns.clone()).reason, bad);
    let stopped = answer(csv(one(), &[&["y"]], DecimalSign::Dot), columns, &AtomicBool::new(true));
    assert_eq!(stopped, Outcome::Cancelled(None));
}

fn sheet(width_mm: f64, height_mm: f64) -> Result<FigureLayout, Problem> {
    let legend = vec![vec![LabelPart { text: "L".into(), style: LabelStyle::Italic }]];
    let y_labels = vec![vec!["0,5".into()]];
    match quick(SyncRequest::FigureLayout { width_mm, height_mm, y_labels, legend })? {
        SyncReply::FigureLayout { layout } => Ok(layout),
        other => panic!("{other:?}"),
    }
}

fn picture(change: impl FnOnce(&mut FigureRequest)) -> Study {
    let style = FigureStyle { index: 0, held: false, second: false };
    let mut figure = FigureRequest {
        formats: vec![FigureFormat::Png, FigureFormat::Svg, FigureFormat::Pdf],
        width_mm: 165.0,
        height_mm: 100.0,
        layout: sheet(165.0, 100.0).unwrap(),
        grid: true,
        x_ticks: Vec::new(),
        y_ticks: Vec::new(),
        axis_names: Vec::new(),
        curves: vec![FigureCurve { style, quiet: false, line: 0, markers: 1 }],
        guides: Vec::new(),
        marks: Vec::new(),
        labels: Vec::new(),
        legend: vec![FigureSample { style, line: true, mark: None }],
    };
    change(&mut figure);
    Study::Figure(Box::new(figure))
}

#[test]
fn a_figure_is_a_file_per_format() {
    let line =
        || vec![vec![0.0, 0.0, 50.0, 40.0, f64::NAN, f64::NAN, 60.0, 40.0, 90.0, 9.0], vec![]];
    let done = files(picture(|_| ()), line());
    let heads: Vec<_> = done.iter().map(|file| &file[..4]).collect();
    assert_eq!(heads, [b"\x89PNG", b"<svg", b"%PDF"]);
    assert_eq!(answer(picture(|_| ()), line(), &AtomicBool::new(true)), Outcome::Cancelled(None));

    // Размеры: 3.4, раздел 10; FR-OUT-009
    for (width, height) in [(39.0, 60.0), (165.0, 10.0), (600.0, 100.0)] {
        assert_eq!(sheet(width, height).unwrap_err().msg, Some(MsgCode::M023), "{width}");
        let study = picture(|f| (f.width_mm, f.height_mm) = (width, height));
        assert_eq!(refusal(study, line()).msg, Some(MsgCode::M023), "{width}");
    }
    let bad = Problem::bad_request();
    assert_eq!(refusal(picture(|f| f.curves[0].markers = 7), line()), bad);
    assert_eq!(refusal(picture(|f| f.curves[0].style.index = 9), line()), bad);
    assert_eq!(refusal(picture(|f| f.legend[0].style.index = 9), line()), bad);
    assert_eq!(refusal(picture(|_| ()), vec![vec![0.0, f64::INFINITY], vec![]]), bad);
    assert_eq!(refusal(picture(|_| ()), vec![vec![0.0, 1.0, 2.0], vec![]]), bad);

    // Весь запрос: числа конечные и недалеко, места — без пустых точек, подписи короткие
    let at = |x| FieldPoint { x, y: 1.0 };
    let text = |n: usize| vec![LabelPart { text: "я".repeat(n), style: LabelStyle::Normal }];
    for (points, spots) in [
        (vec![0.0, 1e9], vec![]),
        (vec![], vec![f64::NAN, f64::NAN]),
        (vec![], vec![1.0, 1.0, f64::INFINITY, 1.0]),
    ] {
        assert_eq!(refusal(picture(|_| ()), vec![points, spots]), bad);
    }
    let guide = |kind| FigureGuide { kind, line: 0, closed: false };
    let empty = || vec![vec![f64::NAN, f64::NAN], vec![]];
    let critical = picture(|f| f.guides.push(guide(FigureGuideKind::CriticalPoint)));
    assert_eq!(refusal(critical, empty()), bad);
    assert_eq!(files(picture(|f| f.guides.push(guide(FigureGuideKind::Level))), empty()).len(), 3);
    for v in [f64::NAN, f64::INFINITY, -1e9] {
        let tick = || FigureTick { at: v, label: String::new() };
        let mark = |x, index| FigureMark { kind: MarkKind::Root, index, at: at(x) };
        let changes: [&dyn Fn(&mut FigureRequest); 9] = [
            &|f| f.layout.font = v,
            &|f| f.layout.field.x = v,
            &|f| f.layout.field.height = v,
            &|f| f.layout.legend[0].at = at(v),
            &|f| f.x_ticks.push(tick()),
            &|f| f.y_ticks.push(vec![tick()]),
            &|f| f.marks.push(mark(v, 0)),
            &|f| f.marks.push(mark(1.0, 9)),
            &|f| f.labels.push(FigureLabel { at: at(v), text: text(1) }),
        ];
        for (i, change) in changes.iter().enumerate() {
            assert_eq!(refusal(picture(|f| change(f)), line()), bad, "{i}: {v}");
        }
    }
    let long: [&dyn Fn(&mut FigureRequest); 5] = [
        &|f| f.formats.push(FigureFormat::Svg),
        &|f| f.labels.push(FigureLabel { at: at(1.0), text: text(501) }),
        &|f| f.axis_names.push(text(501)),
        &|f| f.x_ticks.push(FigureTick { at: 1.0, label: "1".repeat(501) }),
        &|f| f.labels = vec![FigureLabel { at: at(1.0), text: text(500) }; 101],
    ];
    for (i, change) in long.iter().enumerate() {
        assert_eq!(refusal(picture(|f| change(f)), line()), bad, "{i}");
    }
    assert_eq!(files(picture(|f| f.axis_names.push(text(500))), line()).len(), 3);
    let layout = |legend, number: usize| {
        let y_labels = vec![vec!["1".repeat(number)]];
        quick(SyncRequest::FigureLayout { width_mm: 165.0, height_mm: 400.0, y_labels, legend })
    };
    assert_eq!(layout(vec![text(501)], 1).unwrap_err(), bad);
    assert_eq!(layout(vec![], 501).unwrap_err(), bad);
    assert!(layout(vec![text(500)], 1).is_ok());
}
