//! Контрольные величины ядра для сверки с оракулом (п. 6,
//! scripts/oracle_check.py). Печатает JSON в stdout. Числа f64 — в виде
//! кратчайшей записи Rust (`{:?}`), Python читает её точно.

use core_spike::cplx::C;
use core_spike::dd::DD;
use core_spike::{es, poly, roots, routh, suite};

fn f(x: f64) -> String {
    if x.is_finite() { format!("{x:?}") } else { format!("\"{x}\"") }
}

fn dd_list(a: &[DD]) -> String {
    let v: Vec<String> = a.iter().map(|x| format!("[{},{}]", f(x.hi), f(x.lo))).collect();
    format!("[{}]", v.join(","))
}

fn f_list(a: &[f64]) -> String {
    let v: Vec<String> = a.iter().map(|&x| f(x)).collect();
    format!("[{}]", v.join(","))
}

fn c_list(z: &[C]) -> String {
    let v: Vec<String> = z.iter().map(|w| format!("[{},{}]", f(w.re), f(w.im))).collect();
    format!("[{}]", v.join(","))
}

fn main() {
    let mut parts = Vec::new();

    // корни: путь double-double (стадии 1–3) и только f64 (стадия 1)
    let mut rs = Vec::new();
    for (name, p) in suite::control_polys() {
        let r = roots::roots(&p, suite::control_gamma(name, &p));
        let r64 = roots::roots_f64(&poly::to_f64(&p));
        rs.push(format!(
            "{{\"name\":\"{name}\",\"coef\":{},\"dd\":{},\"radius\":{},\"stage\":{},\"ok\":{},\"f64\":{}}}",
            dd_list(&p),
            c_list(&r.z),
            f_list(&r.radius),
            r.stage,
            r.ok,
            c_list(&r64)
        ));
    }
    parts.push(format!("\"roots\":[{}]", rs.join(",")));

    // частотные точки ЭС-2
    let (n, d) = es::es2_tf();
    let r = es::es2_prepare();
    let mut pts = Vec::new();
    for &w in suite::FREQ_OMEGAS {
        let a = r.point(w);
        let b = r.point_f64(w);
        pts.push(format!(
            "{{\"omega\":{},\"dd\":[{},{},{},{}],\"f64\":[{},{},{},{}]}}",
            f(w),
            f(a.l_db),
            f(a.phase_deg),
            f(a.u),
            f(a.v),
            f(b.l_db),
            f(b.phase_deg),
            f(b.u),
            f(b.v)
        ));
    }
    parts.push(format!("\"freq\":{{\"num\":{},\"den\":{},\"points\":[{}]}}", dd_list(&n), dd_list(&d), pts.join(",")));

    // Раус
    let mut rr = Vec::new();
    for (name, p) in suite::routh_polys() {
        let a = routh::routh_exact::<routh::nr::Q>(&p);
        rr.push(format!(
            "{{\"name\":\"{name}\",\"coef\":{},\"right\":{},\"axis\":{},\"sturm\":{}}}",
            f_list(&p),
            a.right,
            a.axis,
            a.sturm
        ));
    }
    parts.push(format!("\"routh\":[{}]", rr.join(",")));

    // процесс без реле: Φ = W/(1+W), шаг h и h/2 (для оценки ошибки метода)
    let link = es::es1_link();
    let tr = es::es1_linear(&link, es::ES1_T, es::ES1_N);
    let tr2 = es::es1_linear(&link, es::ES1_T, 2 * es::ES1_N);
    let ys: Vec<f64> = suite::PROC_TIMES.iter().map(|&k| tr.y[k]).collect();
    let ys2: Vec<f64> = suite::PROC_TIMES.iter().map(|&k| tr2.y[2 * k]).collect();
    let ymax = tr.y.iter().fold(0.0f64, |m, &y| m.max(y.abs()));
    let ks: Vec<String> = suite::PROC_TIMES.iter().map(|k| k.to_string()).collect();
    parts.push(format!(
        "\"process\":{{\"num\":{},\"den\":{},\"T\":{},\"N\":{},\"k\":[{}],\"y\":{},\"y_half\":{},\"ymax\":{}}}",
        f_list(&link.n),
        f_list(&link.d),
        f(es::ES1_T),
        es::ES1_N,
        ks.join(","),
        f_list(&ys),
        f_list(&ys2),
        f(ymax)
    ));
    println!("{{{}}}", parts.join(","));
}
