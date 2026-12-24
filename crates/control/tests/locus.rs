//! Годограф и сетка Рауса от варианта до ответа: `CharacteristicFamily`,
//! `core::grid`, `core::roots` и `core::routh` вместе.
#![allow(clippy::unwrap_used, missing_docs)]

use tay4_control::{
    BuildError, CharacteristicFamily, LetterValues, LinearModel, Position, Scalar, Value, Variant,
};
use tay4_core::grid::{Grid, GridNumber, LOCUS_LAST, ROUTH_LAST};
use tay4_core::pade::PadeOrder;
use tay4_core::roots::locus::locus;
use tay4_core::roots::{Side, axis_groups, find};
use tay4_core::routh::{NodePoly, routh_table};

fn variant(cells: &[(Position, u8, &[&str])]) -> Variant {
    let mut v = Variant::default();
    v.set_param(Position::R, 1, 0, Value::parse("1").unwrap()).unwrap();
    for &(p, kind, texts) in cells {
        v.select(p, kind).unwrap();
        for (i, t) in texts.iter().enumerate() {
            v.set_param(p, kind, i, Value::parse(t).unwrap()).unwrap();
        }
    }
    v
}

fn at(a: f64) -> LetterValues {
    LetterValues { a: Scalar::try_from(a).unwrap(), ..LetterValues::default() }
}

fn steps(from: &str, to: &str, step: &str, last: usize) -> Grid {
    let n = |t: &str| t.parse::<GridNumber>().unwrap();
    Grid::by_step(&n(from), &n(to), &n(step), last)
}

/// UC-03, схема А: W = A/((0,73p + 1)(0,37p + 1)), R = 1/(1,17p + 1).
fn uc_03() -> Variant {
    variant(&[(Position::W, 5, &["A", "0", "0.73", "0.37"]), (Position::R, 3, &["1", "1.17"])])
}

#[test]
fn uc_03_locus() {
    let v = uc_03();
    let family = CharacteristicFamily::new(&v, PadeOrder::P4);
    let system = |a: f64| family.at(&at(a));
    let nodes = steps("1", "12", "1", LOCUS_LAST).nodes().unwrap();
    // тип ошибки годографа — отказ сборки: он приходит вместе с номером MSG
    let l = locus::<Failure>(&nodes, |a| Ok(system(a)?), find, &()).unwrap();
    assert_eq!((l.values().len(), l.points().count()), (12, 36));
    let near = |k: usize, i: usize, re: f64, im: f64| {
        let z = l.roots()[k].as_slice()[i].z;
        assert!((z.re - re).abs() < 1e-11 && (z.im - im).abs() < 1e-11, "{z:?}");
    };
    near(0, 0, -0.790803986262, 1.125285124111);
    near(0, 2, -3.345658598578, 0.0);
    near(11, 0, 0.086511542713, 2.838686575515);
    // граница K = 3218600/316017, дальше неустойчива
    let c = l.crossings::<Failure>(|a| Ok(system(a)?), find, &()).unwrap();
    assert_eq!((c.events.len(), c.unresolved.len()), (2, 0));
    for e in &c.events {
        assert!((e.value - 3_218_600.0 / 316_017.0).abs() < 1e-12, "{e:?}");
        assert!((e.root.z.im.abs() - 2.68014138957).abs() < 1e-10);
        assert!((e.before.right, e.after.right) == (0, 2) && !e.stabilizes());
    }
    // отказ сборки прекращает счёт
    let bad = variant(&[(Position::W, 3, &["1", "A"])]);
    let family = CharacteristicFamily::new(&bad, PadeOrder::P4);
    let l = locus::<Failure>(&[1.0, 0.0], |a| Ok(family.at(&at(a))?), find, &());
    assert!(matches!(l, Err(Failure::Build(e)) if e.message() == "MSG-007"));
}

#[derive(Debug)]
enum Failure {
    Build(BuildError),
    // поле видно в сообщении `unwrap`
    Core(#[allow(dead_code)] tay4_core::Error),
}

impl From<BuildError> for Failure {
    fn from(e: BuildError) -> Self {
        Self::Build(e)
    }
}

impl From<tay4_core::Error> for Failure {
    fn from(e: tay4_core::Error) -> Self {
        Self::Core(e)
    }
}

#[test]
fn uc_03_routh_row_with_stars() {
    let v = uc_03();
    let family = CharacteristicFamily::new(&v, PadeOrder::P4);
    let one = Grid::single(&"0".parse().unwrap());
    let t = routh_table::<Failure>(
        &steps("0", "12", "1", ROUTH_LAST),
        &one,
        |a, _| Ok(NodePoly::Poly(family.at(&at(a))?)),
        |d, level| axis_groups(d, level, &()),
        &(),
    )
    .unwrap();
    let cells: String = t.rows[0].iter().map(|x| x.cell().to_string()).collect();
    assert_eq!(cells, " 0 ".repeat(11) + " 2 " + " 2 ");
}

/// М-B-036: правые корни D при трёх порядках Паде. Отчёт 5.2 оставил их 5.4.
#[test]
fn uc_04_right_roots() {
    let table = [
        ("0.1755", [(-0.16793460, 1.8227101), (-0.16793123, 1.8227093), (-0.16793123, 1.8227093)]),
        (
            "0.3510",
            [(-0.0081108936, 1.6807400), (-0.0080678302, 1.6806928), (-0.0080678300, 1.6806928)],
        ),
        ("0.5265", [(0.094533306, 1.5392931), (0.094613443, 1.5390298), (0.094613443, 1.5390298)]),
    ];
    for (tau, row) in table {
        let v = variant(&[
            (Position::W, 5, &["1", tau, "0.73", "0.37"]),
            (Position::R, 3, &["4.0739580465608", "1.17"]),
        ]);
        for (pade, (re, im)) in [PadeOrder::P2, PadeOrder::P4, PadeOrder::P10].into_iter().zip(row)
        {
            let m = LinearModel::build(&v, &LetterValues::default(), pade).unwrap();
            let r = find(m.characteristic(), &()).unwrap();
            let z = r.as_slice()[0].z;
            assert!((z.re - re).abs() < 6e-9 && (z.im - im).abs() < 6e-8, "{tau} {pade:?}: {z:?}");
            assert_eq!(r.count(Side::Right), if re > 0.0 { 2 } else { 0 });
        }
    }
}
