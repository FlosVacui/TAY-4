//! П. 5: num-rational против dashu на точном Раусе (М-D-008) и сетке
//! (М-D-001). Медиана 20 прогонов, результаты двух библиотек сверяются.

use core_spike::dd::DD;
use core_spike::routh::{BigQ, dz, grid_last_index, nr, routh_exact};
use core_spike::{SplitMix, es, poly};
use std::time::Instant;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

fn bench<R, F: FnMut() -> R>(mut f: F) -> (f64, R) {
    let mut r = f();
    let mut t = vec![];
    for _ in 0..20 {
        let a = Instant::now();
        r = f();
        t.push(a.elapsed().as_secs_f64() * 1e3);
    }
    (median(t), r)
}

fn run<Q: BigQ>(cases: &[(String, Vec<f64>)]) -> Vec<(f64, (usize, usize, bool))> {
    cases
        .iter()
        .map(|(_, c)| {
            let (t, r) = bench(|| routh_exact::<Q>(c));
            (t, (r.right, r.axis, r.sturm))
        })
        .collect()
}

fn main() {
    let lin = |a: f64| vec![DD::ONE, DD::new(a)];
    let mut cases: Vec<(String, Vec<f64>)> = vec![];
    cases.push(("sys60 (порядок 60, М-B-040)".into(), poly::to_f64(&es::sys60_d())));
    let f30: Vec<Vec<DD>> = (0..30).map(|_| lin(1.0)).collect();
    cases.push(("(p+1)^30".into(), poly::to_f64(&poly::product(&f30).unwrap())));
    let (d, n) = es::es3_polys();
    cases.push(("ЭС-3, K = 25 (порядок 10)".into(), poly::to_f64(&es::es3_poly(&d, &n, 25.0))));
    // (p²+1)^8 (p+1)^4: нулевые строки, цепочка Штурма
    let mut f: Vec<Vec<DD>> = (0..8).map(|_| vec![DD::ONE, DD::ZERO, DD::ONE]).collect();
    f.extend((0..4).map(|_| lin(1.0)));
    cases.push(("(p²+1)^8 (p+1)^4 (Штурм)".into(), poly::to_f64(&poly::product(&f).unwrap())));
    cases.push(("D-008 контрпример (Штурм)".into(), vec![1.0, 0.0, 6.0, 20.0, -256.0, 0.0, -1536.0, -5120.0]));
    // случайный порядок 40 с «десятичными» коэффициентами
    let mut g = SplitMix(40);
    let fr: Vec<Vec<DD>> = (0..40).map(|_| lin(g.range(0.01, 3.0))).collect();
    cases.push(("случайный порядок 40".into(), poly::to_f64(&poly::product(&fr).unwrap())));

    let a = run::<nr::Q>(&cases);
    let b = run::<dz::Q>(&cases);
    println!("| Случай | (R₊, R₀) | Штурм | num-rational, мс | dashu, мс |");
    println!("|---|---|---|---|---|");
    for ((name, _), (x, y)) in cases.iter().zip(a.iter().zip(b.iter())) {
        assert_eq!(x.1, y.1, "{name}: библиотеки разошлись");
        println!("| {name} | ({}, {}) | {} | {:.3} | {:.3} |", x.1.0, x.1.1, if x.1.2 { "да" } else { "нет" }, x.0, y.0);
    }

    // сетка: 10 000 троек десятичных строк
    let mut g = SplitMix(7);
    let triples: Vec<(String, String, String)> = (0..10_000)
        .map(|_| {
            let x0 = format!("{:.3}", g.range(-10.0, 10.0));
            let x1 = format!("{:.5}", g.range(-10.0, 30.0));
            let h = format!("{:.4}", g.range(0.01, 3.0));
            (x0, x1, h)
        })
        .collect();
    let (ta, ra) = bench(|| triples.iter().map(|(a, b, c)| grid_last_index::<nr::Q>(a, b, c)).sum::<i64>());
    let (tb, rb) = bench(|| triples.iter().map(|(a, b, c)| grid_last_index::<dz::Q>(a, b, c)).sum::<i64>());
    assert_eq!(ra, rb);
    println!("| Сетка М-D-001, 10 000 троек | сумма индексов {ra} | — | {ta:.3} | {tb:.3} |");
}
