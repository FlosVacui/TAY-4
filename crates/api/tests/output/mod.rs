//! Вывод: рисунок и точки кривых (ADR-0004, раздел 6). Система не нужна: счёт
//! уже был.

use std::sync::atomic::AtomicBool;

use tay4_api::diagram::{
    Axis, Curve, CurveRole, Diagram, DiagramKind, Frame, Join, Jump, JumpNode, Param, PointRun,
    Range, Scale, TickRule, Viewport, Zoom,
};
use tay4_api::figure::{
    FigureCurve, FigureFormat, FigureLayout, FigureRequest, FigureSample, FigureStyle,
};
use tay4_api::labels::{LabelPart, LabelStyle};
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
    let header = own(&["кривая", "параметр", "x", "y", "код"]);
    Study::CurvesCsv { diagrams, names: names.iter().map(|n| own(n)).collect(), header, decimal }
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
            "\u{feff}кривая;параметр;x;y;код",
            "\"y; A = 0,5\";;0;1;",
            "\"y; A = 0,5\";;0,1;0,30000000000000004;",
            "\"y; A = 0,5\";;0,1;-2,5;",
            "\"y; A = 0,5\";;0,3;;overflow",
            "\"y; A = 0,5\";;1e-7;1e300;phaseUnreliable",
            "'=z;1;0;1;",
            "'=z;2;0,1;2;",
            "'=z;3;0,1;3;",
        ]
    );
    assert_eq!(lines.len(), 1 + 3 * 5);
    let dot = text(DecimalSign::Dot);
    assert_eq!(dot.lines().nth(2), Some("\"y; A = 0,5\",,0.1,0.30000000000000004,"));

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
}
