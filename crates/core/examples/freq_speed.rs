//! Скорость частотных расчётов: ЭС-2 (NFR-PRF-001) и порядок 60.
#![allow(clippy::unwrap_used, clippy::print_stdout)]
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::hint::black_box;
use std::time::Instant;

use tay4_core::freq::{
    Channel, Phase, Range, Term, bandwidth, bode, frequency_table, margins, peak,
};
use tay4_core::math::exp10;
use tay4_core::{Bounded, Dd, Poly};

fn p(c: &[f64]) -> Bounded {
    Bounded::from(&Poly::new(c.to_vec()).unwrap())
}

fn term(f: Vec<Bounded>, tau: f64) -> Term {
    Term::new(f, Dd::from(tau)).unwrap()
}

/// Медиана 21 прогона, мс.
fn time(name: &str, mut f: impl FnMut()) {
    let mut t: Vec<f64> = (0..21)
        .map(|_| {
            let start = Instant::now();
            f();
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    t.sort_by(f64::total_cmp);
    println!("{name:<46} {:>9.3} мс", t[10]);
}

fn all(name: &str, build: &dyn Fn() -> Channel) {
    let grid: Vec<f64> = (0..1000).map(|i| exp10(-2.0 + 5.0 * f64::from(i) / 999.0)).collect();
    let ch = build();
    let phase = Phase::track(&ch, 1e4, &()).unwrap();
    println!("{name}");
    time("  сборка канала", || {
        black_box(build());
    });
    time("  путь фазы до 10³", || {
        black_box(Phase::track(&ch, 1e3, &()).unwrap());
    });
    time("  ЛАЧХ и ЛФЧХ, 1000 частот, вместе с путём", || {
        let f = Phase::track(&ch, 1e3, &()).unwrap();
        black_box(bode(&f, &grid, &()).unwrap());
    });
    time("  таблица частот", || {
        black_box(frequency_table(&phase, Range::TABLE, &()).unwrap());
    });
    time("  запасы панели", || {
        black_box(margins(&phase, Range::PANEL, &()).unwrap());
    });
    time("  максимум и полоса", || {
        let _ = black_box(peak(&ch, 1e4, &()));
        let _ = black_box(bandwidth(&ch, 1e4, &()));
    });
}

fn main() {
    // ЭС-2, docs/reports/2.3-core.md
    let num = vec![p(&[10.0]), p(&[2.0, 1.0]), p(&[0.5, 1.0]), p(&[0.1, 1.0])];
    let den = [
        &[1.0, 0.0][..],
        &[5.0, 1.0],
        &[1.0, 1.0],
        &[0.25, 1.0],
        &[0.125, 1.0],
        &[0.0625, 1.0],
        &[1.0, 0.4, 1.0],
        &[0.01, 0.02, 1.0],
    ];
    let den: Vec<Bounded> = den.iter().map(|c| p(c)).collect();
    let whole = |v: &[Bounded]| Bounded::product(&v.iter().collect::<Vec<_>>()).unwrap();
    all("ЭС-2, порядок 10, сомножители", &|| {
        Channel::new(&[term(num.clone(), 0.0)], &[term(den.clone(), 0.0)]).unwrap()
    });
    all("ЭС-2, раскрытые многочлены", &|| {
        Channel::from_ratio(&whole(&num), &whole(&den)).unwrap()
    });
    all("ЭС-2 с местной связью и задержками 0,5 и 0,3", &|| {
        let local = vec![p(&[0.5]), p(&[1.0, 1.0])];
        Channel::new(&[term(num.clone(), 0.5)], &[term(den.clone(), 0.0), term(local, 0.3)])
            .unwrap()
    });
    let sixty = whole(&vec![p(&[1.0, 1.0]); 60]);
    all("1000/(p + 1)⁶⁰", &|| Channel::from_ratio(&p(&[1e3]), &sixty).unwrap());
}
