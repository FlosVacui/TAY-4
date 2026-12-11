//! Эталонные случаи ЭС-1…ЭС-3 (SRS, раздел 5) в виде, пригодном для
//! наброска. `fixtures/` (1.4) ещё нет, поэтому системы заданы здесь.

use crate::cplx::C;
use crate::dd::DD;
use crate::freq::{FreqPoint, Rational};
use crate::poly::{self, lag, product};
use crate::process::{Link, Nl, Trajectory, simulate};
use crate::roots;

// ---------------------------------------------------------------- ЭС-1

/// ЭС-1: W = 2·Q4(−0,5p) / [(p+1)(0,5p+1)(0,25p+1)(0,125p+1)(2p+1)(0,75p+1)·Q4(0,5p)],
/// 6-й порядок, запаздывание 0,5 с через Паде 4 → порядок 10.
pub fn es1_plant() -> (Vec<DD>, Vec<DD>) {
    let tau = 0.5;
    let den = product(&[
        lag(1.0),
        lag(0.5),
        lag(0.25),
        lag(0.125),
        lag(2.0),
        lag(0.75),
        poly::pade_poly(4, tau, 1.0).unwrap(),
    ])
    .unwrap();
    let num = poly::mul_dd(&[DD::new(2.0)], &poly::pade_poly(4, tau, -1.0).unwrap()).unwrap();
    (num, den)
}

pub const ES1_T: f64 = 50.0;
pub const ES1_N: usize = 10_000;
pub const ES1_RELAY: Nl = Nl::Relay5 { c: 1.0, a: 0.05, b: 0.1 };

pub fn es1_link() -> Link {
    let (n, d) = es1_plant();
    Link::new(&poly::to_f64(&n), &poly::to_f64(&d))
}

/// ЭС-1: реле, 10 000 шагов РК4.
pub fn es1(link: &Link) -> Trajectory {
    simulate(link, ES1_RELAY, ES1_T, ES1_N)
}

/// Процесс без реле (тот же объект) — для сверки с оракулом.
pub fn es1_linear(link: &Link, t_end: f64, n: usize) -> Trajectory {
    simulate(link, Nl::Linear, t_end, n)
}

// ---------------------------------------------------------------- ЭС-2

/// ЭС-2: W = 10(2p+1)(0,5p+1)(0,1p+1) /
/// [p(5p+1)(p+1)(0,25p+1)(0,125p+1)(0,0625p+1)(p²+0,4p+1)(0,01p²+0,02p+1)].
pub fn es2_tf() -> (Vec<DD>, Vec<DD>) {
    let num = product(&[vec![DD::new(10.0)], lag(2.0), lag(0.5), lag(0.1)]).unwrap();
    let den = product(&[
        vec![DD::ONE, DD::ZERO],
        lag(5.0),
        lag(1.0),
        lag(0.25),
        lag(0.125),
        lag(0.0625),
        vec![DD::ONE, DD::new(0.4), DD::ONE],
        vec![DD::new(0.01), DD::new(0.02), DD::ONE],
    ])
    .unwrap();
    (num, den)
}

pub const ES2_N: usize = 1000;

/// ω_i = 10^x_i, x_i = −2 + 5i/999 (дробь округляется один раз).
pub fn es2_omega(i: usize) -> f64 {
    let x = ((-2 * 999 + 5 * i as i64) as f64) / 999.0;
    libm::pow(10.0, x)
}

pub fn es2_prepare() -> Rational {
    let (n, d) = es2_tf();
    Rational::new(&n, &d)
}

/// ЭС-2: ЛАЧХ, ЛФЧХ, U, V на 1000 частотах.
pub fn es2(r: &Rational) -> Vec<FreqPoint> {
    (0..ES2_N).map(|i| r.point(es2_omega(i))).collect()
}

// ---------------------------------------------------------------- ЭС-3

/// ЭС-3: D(K) = d(p) + K·n(p), порядок 10.
pub fn es3_polys() -> (Vec<DD>, Vec<DD>) {
    let d = product(&[
        vec![DD::ONE, DD::ZERO],
        lag(0.5),
        lag(0.2),
        vec![DD::ONE, DD::new(0.6), DD::new(4.0)],
        lag(0.1),
        vec![DD::ONE, DD::new(2.0), DD::new(5.0)],
        lag(0.05),
        lag(0.3),
    ])
    .unwrap();
    let n = product(&[vec![DD::ONE, DD::new(0.5)], vec![DD::ONE, DD::new(3.0)], lag(0.4)]).unwrap();
    (d, n)
}

pub const ES3_N: usize = 10_000;

/// K_k = k/200 (шаг 0,005; точная дробь, одно округление).
pub fn es3_k(k: usize) -> f64 {
    (k as f64) / 200.0
}

/// D(K) в double-double: d_i + K·n_i.
pub fn es3_poly(d: &[DD], n: &[DD], kk: f64) -> Vec<DD> {
    let off = d.len() - n.len();
    let mut a = d.to_vec();
    for (i, &ni) in n.iter().enumerate() {
        a[off + i] = a[off + i].add(ni.mul_f64(kk));
    }
    a
}

/// Корни одной точки годографа (γ — множитель ошибки сборки).
pub fn es3_point(d: &[DD], n: &[DD], k: usize) -> roots::Roots {
    roots::roots(&es3_poly(d, n, es3_k(k)), roots::gamma_assembly(d.len() - 1))
}

/// ЭС-3 в `threads` потоках; порядок сборки фиксирован (по k).
pub fn es3(d: &[DD], n: &[DD], threads: usize) -> Vec<roots::Roots> {
    es3_first(d, n, ES3_N, threads)
}

/// Первые `count` точек ЭС-3 в `threads` потоках (куски склеиваются по k).
pub fn es3_first(d: &[DD], n: &[DD], count: usize, threads: usize) -> Vec<roots::Roots> {
    let threads = threads.max(1);
    if threads == 1 {
        return (0..count).map(|k| es3_point(d, n, k)).collect();
    }
    let chunk = count.div_ceil(threads);
    std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads)
            .map(|t| {
                let lo = (t * chunk).min(count);
                let hi = ((t + 1) * chunk).min(count);
                s.spawn(move || (lo..hi).map(|k| es3_point(d, n, k)).collect::<Vec<_>>())
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

/// Число потоков по умолчанию: в WASM — 1.
pub fn default_threads() -> usize {
    if cfg!(target_family = "wasm") {
        1
    } else {
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
    }
}

// --------------------------------------------- система порядка 60 (М-B-040)

/// D системы порядка 60 из М-B-040 при Паде 10 (сборка в double-double).
/// W = e^(−0,8p)/(0,5p+1)⁹, H = e^(−0,3p)/(0,2p+1)⁹,
/// G = 0,3·e^(−0,1p)/(0,1p+1)³, R = 5(0,3p+1)⁹/(0,05p+1)⁹.
pub fn sys60_d() -> Vec<DD> {
    let pw = |t: f64, k: usize| -> Vec<DD> { product(&vec![lag(t); k]).unwrap() };
    let q = |tau: f64, s: f64| poly::pade_poly(10, tau, s).unwrap();
    let m = |a: &[DD], b: &[DD]| poly::mul_dd(a, b).unwrap();
    let n_w = q(0.8, -1.0);
    let d_w = m(&pw(0.5, 9), &q(0.8, 1.0));
    let n_h = q(0.3, -1.0);
    let d_h = m(&pw(0.2, 9), &q(0.3, 1.0));
    let n_g = m(&[DD::new(0.3)], &q(0.1, -1.0));
    let d_g = m(&pw(0.1, 3), &q(0.1, 1.0));
    let n_r = m(&[DD::new(5.0)], &pw(0.3, 9));
    let d_r = pw(0.05, 9);
    let t1 = m(&m(&d_r, &d_w), &m(&d_h, &d_g));
    let t2 = m(&m(&n_r, &n_g), &m(&d_w, &d_h));
    let t3 = m(&m(&n_r, &n_w), &m(&n_h, &d_g));
    poly::add_dd(&poly::add_dd(&t1, &t2), &t3)
}

// ---------------------------------------------------------- для хешей

pub fn roots_bytes(out: &mut Vec<u8>, z: &[C]) {
    for w in z {
        out.extend_from_slice(&w.re.to_le_bytes());
        out.extend_from_slice(&w.im.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sys60_extremes() {
        // М-B-040: D₀ = 1,238·10⁻⁴⁰, D₆₀ = 2,260·10³⁶
        let d = sys60_d();
        assert_eq!(d.len(), 61);
        assert!((d[0].hi / 1.238e-40 - 1.0).abs() < 1e-3, "{}", d[0].hi);
        assert!((d[60].hi / 2.260e36 - 1.0).abs() < 1e-3, "{}", d[60].hi);
    }

    #[test]
    fn es3_parallel_equals_serial() {
        let (d, n) = es3_polys();
        // укороченный прогон: первые 400 точек в 1, 4 и 7 потоках
        let z = |t| es3_first(&d, &n, 400, t).into_iter().map(|r| r.z).collect::<Vec<_>>();
        let one = z(1);
        assert_eq!(one.len(), 400);
        assert_eq!(one, z(4));
        assert_eq!(one, z(7));
    }
}
