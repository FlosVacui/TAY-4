//! Замер ЭС-3 (NFR-PRF): 10 000 точек годографа системы порядка 10 вместе со
//! сборкой, а также худший узел и поиск пересечений.
//!
//!     cargo run --release --features parallel --example es3 [потоки…]
//!
//! Система — та же, что в отчёте 2.3: D(K) = p(0,5p+1)(0,2p+1)(p²+0,6p+4)
//! (0,1p+1)(p²+2p+5)(0,05p+1)(0,3p+1) + K(p+0,5)(p+3)(0,4p+1), K = k/200.
//! Медиана 20 прогонов после прогрева, в скобках — наименьшее и наибольшее.
#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::disallowed_types)]

use std::time::Instant;

use tay4_core::pade::{PadeOrder, pade_fraction};
use tay4_core::roots::locus::{Finder, Locus, locus, locus_in_portions};
use tay4_core::roots::{compat, find};
use tay4_core::{Bounded, Error, Poly};

const RUNS: usize = 20;

fn poly(c: &[f64]) -> Bounded {
    (&Poly::new(c.to_vec()).unwrap()).into()
}

fn product(f: &[&[f64]]) -> Bounded {
    let f: Vec<Bounded> = f.iter().map(|c| poly(c)).collect();
    Bounded::product(&f.iter().collect::<Vec<_>>()).unwrap()
}

/// Медиана, наименьшее и наибольшее время, мс.
fn measure(mut run: impl FnMut()) -> [f64; 3] {
    run();
    let mut t: Vec<f64> = (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    t.sort_by(f64::total_cmp);
    [f64::midpoint(t[RUNS / 2 - 1], t[RUNS / 2]), t[0], t[RUNS - 1]]
}

fn show(name: &str, t: [f64; 3]) {
    println!("{name:<44} {:>9.3} мс ({:.3}…{:.3})", t[0], t[1], t[2]);
}

/// D системы порядка 60 из М-B-040, Паде 10; усиление R — `gain`.
fn system_60(gain: f64) -> Bounded {
    let power = |t: f64, k: usize| product(&vec![&[t, 1.0][..]; k]);
    let pade = |tau| pade_fraction(PadeOrder::P10, tau).unwrap();
    let (w, h, g) = (pade(0.8), pade(0.3), pade(0.1));
    let mul = |f: &[&Bounded]| Bounded::product(f).unwrap();
    let (nw, dw) = (w.num.into(), mul(&[&power(0.5, 9), &w.den.into()]));
    let (nh, dh) = (h.num.into(), mul(&[&power(0.2, 9), &h.den.into()]));
    let ng = mul(&[&poly(&[0.3]), &g.num.into()]);
    let dg = mul(&[&power(0.1, 3), &g.den.into()]);
    let (nr, dr) = (mul(&[&poly(&[gain]), &power(0.3, 9)]), power(0.05, 9));
    let d = mul(&[&dr, &dw, &dh, &dg]).add(&mul(&[&nr, &ng, &dw, &dh])).unwrap();
    d.add(&mul(&[&nr, &nw, &nh, &dg])).unwrap()
}

type System<'a> = dyn Fn(f64) -> Result<Bounded, Error> + Sync + 'a;

/// Порядок 60: 256 узлов и наибольшее время между отданными порциями.
fn order_60(threads: usize) {
    let multiple = product(&vec![&[1.0, 1.0, 1.0][..]; 30]);
    let values: Vec<f64> = (0..256).map(|k| 1.0 + f64::from(k) / 64.0).collect();
    let usual = |k: f64| Ok(system_60(k));
    let worst = |_: f64| Ok(multiple.clone());
    let systems: [(&str, &System); 2] = [("М-B-040", &usual), ("(p² + p + 1)³⁰", &worst)];
    for (name, system) in systems {
        let mut longest = 0.0_f64;
        let t = measure(|| {
            let mut last = Instant::now();
            locus_in_portions(&values, system, find, &(), |_, _| {
                longest = longest.max(last.elapsed().as_secs_f64() * 1e3);
                last = Instant::now();
            })
            .unwrap();
        });
        show(&format!("256 узлов {name}, потоков {threads}"), t);
        println!("    наибольшая порция: {longest:.1} мс");
    }
}

fn main() {
    let d = product(&[
        &[1.0, 0.0],
        &[0.5, 1.0],
        &[0.2, 1.0],
        &[1.0, 0.6, 4.0],
        &[0.1, 1.0],
        &[1.0, 2.0, 5.0],
        &[0.05, 1.0],
        &[0.3, 1.0],
    ]);
    let n = product(&[&[1.0, 0.5], &[1.0, 3.0], &[0.4, 1.0]]);
    let system = |k: f64| d.add(&n.mul(&poly(&[k]))?);
    let values: Vec<f64> = (0..10_000).map(|k| f64::from(k) / 200.0).collect();
    let run = |finder: Finder| -> Locus { locus::<Error>(&values, system, finder, &()).unwrap() };

    #[cfg(feature = "parallel")]
    for arg in std::env::args().skip(1) {
        let threads = arg.parse().unwrap();
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        let t = measure(|| assert!(pool.install(|| run(find)).converged()));
        show(&format!("ЭС-3, потоков {threads}"), t);
        let t = measure(|| assert!(pool.install(|| run(compat::find)).converged()));
        show(&format!("ЭС-3, совместимость, потоков {threads}"), t);
        pool.install(|| order_60(threads));
    }
    #[cfg(not(feature = "parallel"))]
    {
        show("ЭС-3, без признака parallel", measure(|| assert!(run(find).converged())));
        show("ЭС-3, совместимость", measure(|| assert!(run(compat::find).converged())));
        order_60(1);
    }
    let assembly = || values.iter().map(|&k| system(k).unwrap().degree()).sum::<usize>();
    show("из них сборка 10 000 систем, 1 поток", measure(|| assert_eq!(assembly(), 100_000)));
    let l = run(find);
    show("ветви 10 000 узлов", measure(|| assert_eq!(l.branches().len(), 10)));
    let b = l.branches();
    let crossings = || l.crossings::<Error>(&b, system, find, &()).unwrap();
    println!("пересечений: {}", crossings().len());
    show("пересечения оси", measure(|| assert!(!crossings().is_empty())));

    // Худший узел: между опросами отмены проходит не больше времени одного узла
    let power = |c: &[f64], k: usize| product(&vec![c; k]);
    for (name, p) in [
        ("узел (p + 1)⁶⁰", power(&[1.0, 1.0], 60)),
        ("узел (p² + p + 1)³⁰", power(&[1.0, 1.0, 1.0], 30)),
        ("узел (p + 1)³⁰(p + 2)³⁰", power(&[1.0, 3.0, 2.0], 30)),
        ("узел М-B-040 порядка 60", system_60(5.0)),
    ] {
        show(name, measure(|| assert!(!find(&p).unwrap().as_slice().is_empty())));
        show(
            &format!("{name}, совместимость"),
            measure(|| assert!(!compat::find(&p).unwrap().as_slice().is_empty())),
        );
    }
}
