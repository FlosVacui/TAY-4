//! Наборы результатов для хешей (п. 1) и контрольные величины (п. 6).

use crate::cplx::C;
use crate::dd::{DD, two_prod};
use crate::es;
use crate::horner::{PreparedPoly, horner_jw_dd};
use crate::poly::{self, product};
use crate::routh::{self, routh_exact};
use crate::{SplitMix, push_f64, roots};

/// Контрольные многочлены (коэффициенты — double-double).
pub fn control_polys() -> Vec<(&'static str, Vec<DD>)> {
    let lin = |a: f64| vec![DD::ONE, DD::new(a)];
    let w10: Vec<Vec<DD>> = (1..=10).map(|k| lin(-(k as f64))).collect();
    let (d3, n3) = es::es3_polys();
    let (_, d2) = es::es2_tf();
    let (_, d1) = es::es1_plant();
    vec![
        ("W10", product(&w10).unwrap()),
        ("p123", product(&[lin(1.0), lin(2.0), lin(3.0)]).unwrap()),
        ("uc03_A1", vec![DD::new(0.316017), DD::new(1.5571), DD::new(2.27), DD::new(2.0)]),
        ("p3m1", vec![DD::ONE, DD::ZERO, DD::ZERO, DD::new(-1.0)]),
        (
            "rhp5",
            product(&[vec![DD::ONE, DD::ONE, DD::ONE], lin(5.0), lin(-0.5), vec![DD::ONE, DD::new(-0.2), DD::new(9.0)]])
                .unwrap(),
        ),
        ("es1_den", d1),
        ("es2_den", d2),
        ("es3_K1", es::es3_poly(&d3, &n3, es::es3_k(200))),
        ("es3_K25", es::es3_poly(&d3, &n3, es::es3_k(5000))),
        ("sys60", es::sys60_d()),
    ]
}

/// γ для контрольного многочлена: собранные по М-B-040 (ЭС, порядок 60) —
/// 8(n + 1), заданные массивом — 0.
pub fn control_gamma(name: &str, p: &[DD]) -> f64 {
    if name.starts_with("es") || name == "sys60" { roots::gamma_assembly(p.len() - 1) } else { 0.0 }
}

/// Многочлены для Рауса (f64).
pub fn routh_polys() -> Vec<(&'static str, Vec<f64>)> {
    let mut v: Vec<(&'static str, Vec<f64>)> = vec![
        ("p4p1", vec![1.0, 0.0, 0.0, 0.0, 1.0]),
        ("p4m1", vec![1.0, 0.0, 0.0, 0.0, -1.0]),
        ("p6m1", vec![1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0]),
        ("p2p1_p4p1", vec![1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0]),
        ("d008_a", vec![1.0, 0.0, 6.0, 20.0, -256.0, 0.0, -1536.0, -5120.0]),
        ("d008_b", vec![-2.0, -16.0, -30.0, 0.0, 24.0, 192.0, 392.0, 256.0, 480.0]),
        ("d006_1", vec![1.0, 1.0, 1.0, 1.0]),
        ("d006_2", vec![1.0, -1.0, 1.0, -1.0]),
        ("d006_3", vec![1.0, 0.0, 2.0, 0.0, 1.0]),
        ("d006_4", vec![1.0, 0.0, 3.0, 0.0, 3.0, 0.0, 1.0]),
        ("d006_5", vec![1.0, -1.0, 2.0, -2.0, 1.0, -1.0]),
        ("d006_6", vec![1.0, 2.0, 3.0, 6.0, -4.0, -8.0]),
        ("d006_7", vec![1.0, 15.0, 75.0, 1125.0]),
        ("d007_1", vec![1.0, 1.0, 2.0, 2.0, 3.0]),
        ("d007_2", vec![1.0, 1.0, 2.0, 2.0, 3.0, 5.0]),
        ("uc03_A12", vec![0.316017, 1.5571, 2.27, 13.0]),
    ];
    for (name, p) in control_polys() {
        if name != "p3m1" {
            v.push((name, poly::to_f64(&p)));
        }
    }
    let f30: Vec<Vec<DD>> = (0..30).map(|_| vec![DD::ONE, DD::ONE]).collect();
    v.push(("p1_30", poly::to_f64(&product(&f30).unwrap())));
    v
}

/// Десятичные тройки сетки (М-D-001).
pub const GRID_CASES: &[(&str, &str, &str)] = &[
    ("1", "12", "1"),
    ("0", "0.35", "0.1"),
    ("0", "0.15", "0.1"),
    ("0", "0.25", "0.1"),
    ("0", "0.45", "0.1"),
    ("0", "0.34999999999999999", "0.1"),
    ("10000", "10000.349999999999", "0.1"),
    ("1e15", "1000000000000007", "2.75"),
    ("0.3", "0.65", "0.1"),
    ("-1.5", "2.5", "0.25"),
];

/// Частоты контрольных точек ЭС-2.
pub const FREQ_OMEGAS: &[f64] = &[0.01, 0.1, 0.3, 0.5, 1.0, 2.0, 3.0, 5.0, 10.0, 30.0, 100.0, 1000.0];

/// Моменты контрольных точек процесса без реле (шаг 0,005, T = 50).
pub const PROC_TIMES: &[usize] = &[200, 400, 1000, 2000, 4000, 10000];

pub fn bytes_es1() -> Vec<u8> {
    let link = es::es1_link();
    let tr = es::es1(&link);
    let mut out = Vec::new();
    for (y, u) in tr.y.iter().zip(tr.u.iter()) {
        push_f64(&mut out, *y);
        push_f64(&mut out, *u);
    }
    out
}

pub fn bytes_es2() -> Vec<u8> {
    let r = es::es2_prepare();
    let mut out = Vec::new();
    for p in es::es2(&r) {
        for x in [p.l_db, p.phase_deg, p.u, p.v] {
            push_f64(&mut out, x);
        }
    }
    out
}

pub fn bytes_es3(threads: usize) -> (Vec<u8>, [usize; 4]) {
    let (d, n) = es::es3_polys();
    let res = es::es3(&d, &n, threads);
    let mut out = Vec::new();
    // счётчики: стадия 2, стадия 3, неудачи, всего корней
    let mut cnt = [0usize; 4];
    for r in &res {
        es::roots_bytes(&mut out, &r.z);
        if r.stage == 2 {
            cnt[0] += 1;
        } else {
            cnt[1] += 1;
        }
        if !r.ok {
            cnt[2] += 1;
        }
        cnt[3] += r.z.len();
    }
    (out, cnt)
}

pub fn bytes_roots() -> Vec<u8> {
    let mut out = Vec::new();
    for (name, p) in control_polys() {
        let r = roots::roots(&p, control_gamma(name, &p));
        es::roots_bytes(&mut out, &r.z);
        for x in &r.radius {
            push_f64(&mut out, *x);
        }
        out.push(r.stage);
        let f = roots::roots_f64(&poly::to_f64(&p));
        es::roots_bytes(&mut out, &f);
    }
    out
}

pub fn bytes_horner() -> Vec<u8> {
    let f60: Vec<Vec<DD>> = (0..60).map(|_| vec![DD::ONE, DD::ONE]).collect();
    let pp = PreparedPoly::new(&product(&f60).unwrap());
    let mut out = Vec::new();
    for &w in &[1e-3, 0.5, 1.0, 3.0, 10.0, 1e3, 1e6] {
        let z = horner_jw_dd(&pp, w);
        for x in [z.m.re.hi, z.m.re.lo, z.m.im.hi, z.m.im.lo, z.e as f64, z.lg_abs()] {
            push_f64(&mut out, x);
        }
    }
    let r = es::es2_prepare();
    for &w in FREQ_OMEGAS {
        let p = r.point_f64(w);
        for x in [p.l_db, p.phase_deg, p.u, p.v] {
            push_f64(&mut out, x);
        }
    }
    out
}

pub fn bytes_routh() -> Vec<u8> {
    let mut out = Vec::new();
    for (_, p) in routh_polys() {
        let a = routh_exact::<routh::nr::Q>(&p);
        let b = routh_exact::<routh::dz::Q>(&p);
        assert_eq!(a, b, "num-rational и dashu разошлись");
        out.extend_from_slice(&(a.right as u32).to_le_bytes());
        out.extend_from_slice(&(a.axis as u32).to_le_bytes());
        out.push(a.sturm as u8);
    }
    for &(x0, x1, h) in GRID_CASES {
        let a = routh::grid_last_index::<routh::nr::Q>(x0, x1, h);
        let b = routh::grid_last_index::<routh::dz::Q>(x0, x1, h);
        assert_eq!(a, b);
        out.extend_from_slice(&a.to_le_bytes());
    }
    out
}

pub fn bytes_sys60() -> Vec<u8> {
    let mut out = Vec::new();
    for c in es::sys60_d() {
        push_f64(&mut out, c.hi);
        push_f64(&mut out, c.lo);
    }
    out
}

pub fn bytes_process_linear() -> Vec<u8> {
    let link = es::es1_link();
    let tr = es::es1_linear(&link, es::ES1_T, es::ES1_N);
    let mut out = Vec::new();
    for y in &tr.y {
        push_f64(&mut out, *y);
    }
    out
}

/// Значения libm на псевдослучайных аргументах (по 10 000 на функцию).
pub fn bytes_libm() -> Vec<u8> {
    let mut g = SplitMix(0x7A55_2023);
    let mut out = Vec::new();
    for _ in 0..10_000 {
        let x = g.range(-50.0, 50.0);
        let y = g.range(-50.0, 50.0);
        let e = g.range(-700.0, 700.0);
        let l = libm::exp(g.range(-700.0, 700.0));
        for v in [
            libm::sin(x),
            libm::cos(x),
            libm::exp(e),
            libm::log(l),
            libm::atan2(y, x),
            libm::sqrt(l),
            libm::pow(10.0, g.range(-5.0, 5.0)),
            libm::log10(l),
            libm::hypot(x, y),
            libm::tan(x),
        ] {
            push_f64(&mut out, v);
        }
    }
    out
}

pub fn bytes_twoprod() -> Vec<u8> {
    let mut g = SplitMix(0x2_0D0D);
    let mut out = Vec::new();
    for _ in 0..10_000 {
        let a = g.range(-1.0, 1.0) * crate::dd::ldexp(1.0, (g.next_u64() % 200) as i32 - 100);
        let b = g.range(-1.0, 1.0) * crate::dd::ldexp(1.0, (g.next_u64() % 200) as i32 - 100);
        let (p, e) = two_prod(a, b);
        push_f64(&mut out, p);
        push_f64(&mut out, e);
        let q = DD::new(a).div(DD::new(b));
        push_f64(&mut out, q.hi);
        push_f64(&mut out, q.lo);
    }
    out
}

/// Все группы: (имя, байты).
pub fn all_groups(threads: usize) -> Vec<(String, Vec<u8>)> {
    let (es3, _) = bytes_es3(threads);
    vec![
        ("ES-1".into(), bytes_es1()),
        ("ES-2".into(), bytes_es2()),
        ("ES-3".into(), es3),
        ("roots".into(), bytes_roots()),
        ("horner".into(), bytes_horner()),
        ("routh".into(), bytes_routh()),
        ("sys60".into(), bytes_sys60()),
        ("process_linear".into(), bytes_process_linear()),
        ("libm".into(), bytes_libm()),
        ("twoprod".into(), bytes_twoprod()),
    ]
}

/// Удобство для тестов.
pub fn first_roots(name: &str) -> Vec<C> {
    let p = control_polys().into_iter().find(|(n, _)| *n == name).unwrap().1;
    roots::roots(&p, control_gamma(name, &p)).z
}
