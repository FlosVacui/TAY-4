//! Точки кривых в CSV (FR-OUT-020): строка на точку, числа — без потери цифр.

use tay4_control::tables::{Csv, CsvFormat};
use tay4_core::cancel::Cancel;

use crate::Envelope;
use crate::diagram::{Diagram, PointCode};
use crate::problem::Problem;
use crate::reply::StudyResult;
use crate::request::DecimalSign;
use crate::run::Outcome;

/// Знак порядка байтов: по нему Excel узнаёт UTF-8.
const BOM: &str = "\u{feff}";
/// Через столько строк спрашивают об отмене.
const PART: usize = 4096;

/// Код точки, как в контракте: `phaseUnreliable`.
const fn code(code: PointCode) -> &'static str {
    match code {
        PointCode::Overflow => "overflow",
        PointCode::Pole => "pole",
        PointCode::ZeroModulus => "zeroModulus",
        PointCode::NotAssembled => "notAssembled",
        PointCode::NoConvergence => "noConvergence",
        PointCode::PhaseUnreliable => "phaseUnreliable",
        PointCode::ModulusUnreliable => "modulusUnreliable",
        PointCode::NoRoots => "noRoots",
        PointCode::Undetermined => "undetermined",
        PointCode::Unavailable => "unavailable",
        PointCode::Gap => "gap",
    }
}

/// Файл CSV. В точке скачка строк две: левый и правый предел (в столбце они
/// стоят рядом). У пустой точки чисел нет, есть код. Первая колонка — серия.
pub(super) fn curves(
    diagrams: &[Diagram],
    series: &[String],
    names: &[Vec<String>],
    header: &[String],
    decimal: DecimalSign,
    columns: &[Vec<f64>],
    cancel: &dyn Cancel,
) -> Outcome {
    let format = match decimal {
        DecimalSign::Comma => CsvFormat::COMMA,
        DecimalSign::Dot => CsvFormat::DOT,
    };
    let refused = || Outcome::Failed(Problem::bad_request(), None);
    let same = diagrams.len() == names.len()
        && diagrams.len() == series.len()
        && diagrams.iter().zip(names).all(|(d, names)| d.curves.len() == names.len());
    if !same || header.len() != 6 {
        return refused();
    }
    let header: Vec<_> = header.iter().map(String::as_str).collect();
    let mut csv = Csv::new(format, &header);
    let named = diagrams.iter().zip(series).zip(names).flat_map(|((d, series), names)| {
        d.curves.iter().zip(names).map(move |(curve, name)| (series, curve, name))
    });
    for (series, curve, name) in named {
        let column = |i: u32| columns.get(i as usize);
        let (Some(x), Some(y)) = (column(curve.x), column(curve.y)) else { return refused() };
        let param = match curve.param.map(|p| column(p.col)) {
            Some(None) => return refused(),
            Some(Some(param)) => param.as_slice(),
            None => &[],
        };
        let mut runs = curve.runs.iter().peekable();
        for (i, (x, y)) in x.iter().zip(y).enumerate() {
            if i % PART == 0 && cancel.is_cancelled() {
                return Outcome::Cancelled(None);
            }
            while runs.next_if(|run| (run.to as usize) < i).is_some() {}
            let run = runs.peek().filter(|run| run.from as usize <= i);
            csv.text(series);
            csv.text(name);
            csv.numbers([param.get(i).copied(), Some(*x), Some(*y)]);
            csv.text(run.map_or("", |run| code(run.code)));
            csv.end_row();
        }
    }
    let text = [BOM, &csv.finish()].concat();
    let meta = StudyResult { complete: true, ..StudyResult::default() };
    Outcome::Done(Envelope { meta, columns: Vec::new(), blobs: vec![text.into_bytes()] })
}
