//! Разбивка времени ЭС-3 по стадиям (один поток).
use core_spike::{es, poly, roots};
use std::time::Instant;
fn main() {
    let (d, n) = es::es3_polys();
    let ps: Vec<_> = (0..es::ES3_N).map(|k| es::es3_poly(&d, &n, es::es3_k(k))).collect();
    let pf: Vec<Vec<f64>> = ps.iter().map(|p| poly::to_f64(p)).collect();
    for _ in 0..2 {
        let t = Instant::now();
        let s: usize = ps.iter().map(|p| roots::roots(p, 4.0).z.len()).sum();
        let full = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        let s2: usize = pf.iter().map(|p| roots::roots_f64(p).len()).sum();
        let st1 = t.elapsed().as_secs_f64() * 1e3;
        let p1: u32 = ps.iter().map(|p| roots::roots(p, 4.0).passes1).sum();
        println!("всё {full:.1} мс, только стадия 1 {st1:.1} мс, проходов стадии 1 в среднем {:.2} ({s} {s2})", p1 as f64 / ps.len() as f64);
    }
}
