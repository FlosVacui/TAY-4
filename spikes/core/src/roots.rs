//! Корни многочлена: Аберт–Эрлих в три стадии по `c_roots.md`
//! (М-C-010…017, упрощённо: группы М-C-018 и метка М-C-019 не делаются).
//! Стадия 1 — f64, стадия 2 — один проход в double-double с проверкой
//! изоляции кругов, стадия 3 — итерация в double-double.

use crate::cplx::C;
use crate::dd::{CDD, DD, U, UD_EST as UD, ilogb, ldexp};

#[derive(Clone, Debug)]
pub struct Roots {
    /// Корни (с нулевыми), упорядочены по (Re, Im).
    pub z: Vec<C>,
    /// Радиусы М-C-017 (у нулевых корней 0).
    pub radius: Vec<f64>,
    /// Стадия, на которой принят набор: 1 (только f64-путь), 2 или 3.
    pub stage: u8,
    /// false — признак неудачи (М-C-016, п. 3).
    pub ok: bool,
    pub passes1: u32,
    pub passes3: u32,
}

const K_F: u32 = 60;
const K_T: u32 = 500;

/// Нулевые корни и нормировка. Возвращает (a, число нулевых корней).
fn prepare(a: &[DD]) -> (Vec<DD>, usize) {
    let mut s = 0;
    while s + 1 < a.len() && a[s].hi == 0.0 {
        s += 1;
    }
    let mut e = a.len();
    while e > s + 1 && a[e - 1].hi == 0.0 {
        e -= 1;
    }
    let nz = a.len() - e;
    let mut v: Vec<DD> = a[s..e].to_vec();
    // М-C-010: нормировка степенью двойки по наибольшему |a_k|
    let mx = v.iter().map(|x| x.hi.abs()).fold(0.0f64, f64::max);
    if let Some(k) = ilogb(mx) {
        for x in v.iter_mut() {
            *x = DD { hi: ldexp(x.hi, -k), lo: ldexp(x.lo, -k) };
        }
    }
    (v, nz)
}

/// М-C-012: начальные приближения по многоугольнику Ньютона.
pub fn initial(c: &[f64]) -> Vec<C> {
    let n = c.len() - 1;
    // точки (k, ln|a_{n-k}|)
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for k in 0..=n {
        let v = c[n - k];
        if v != 0.0 {
            pts.push((k as f64, libm::log(v.abs())));
        }
    }
    let mut hull: Vec<(f64, f64)> = Vec::new();
    for p in pts {
        while hull.len() >= 2 {
            let o = hull[hull.len() - 2];
            let a = hull[hull.len() - 1];
            let cross = (p.0 - o.0) * (a.1 - o.1) - (p.1 - o.1) * (a.0 - o.0);
            if cross <= 0.0 {
                hull.pop();
            } else {
                break;
            }
        }
        hull.push(p);
    }
    let mut z = Vec::with_capacity(n);
    for w in hull.windows(2) {
        let (k1, l1) = w[0];
        let (k2, l2) = w[1];
        let l = (k2 - k1) as usize;
        let rho = libm::exp((l1 - l2) / (l as f64));
        for t in 0..l {
            let th = 2.0 * core::f64::consts::PI * (t as f64) / (l as f64) + 0.7 + 1.3 * k2;
            z.push(C::new(rho * libm::cos(th), rho * libm::sin(th)));
        }
    }
    z
}

/// М-C-011 в f64: поправка Ньютона N и признак малой невязки.
#[inline]
fn newton_f64(c: &[f64], z: C) -> (C, bool) {
    let n = c.len() - 1;
    let az = z.abs();
    if az <= 1.0 {
        let mut p = C::new(c[0], 0.0);
        let mut d = C::ZERO;
        let mut b = c[0].abs();
        for &ck in &c[1..] {
            d = d.mul(z).add(p);
            p = p.mul(z).add(C::new(ck, 0.0));
            b = b * az + ck.abs();
        }
        let small = p.abs() <= 4.0 * (n as f64) * U * b;
        (p.div(d), small)
    } else {
        let w = z.inv();
        let aw = w.abs();
        let mut q = C::new(c[n], 0.0);
        let mut d = C::ZERO;
        let mut b = c[n].abs();
        for k in (0..n).rev() {
            d = d.mul(w).add(q);
            q = q.mul(w).add(C::new(c[k], 0.0));
            b = b * aw + c[k].abs();
        }
        let small = q.abs() <= 4.0 * (n as f64) * U * b;
        let den = q.scale(n as f64).sub(w.mul(d));
        (z.mul(q).div(den), small)
    }
}

/// Значение «со снятым z^deg» в f64: при |z| ≤ 1 — сам многочлен,
/// при |z| > 1 — a(z)/z^deg. Возвращает (значение, B).
fn eval_hat_f64(c: &[f64], z: C) -> (C, f64) {
    let n = c.len() - 1;
    let az = z.abs();
    if az <= 1.0 {
        let mut p = C::new(c[0], 0.0);
        let mut b = c[0].abs();
        for &ck in &c[1..] {
            p = p.mul(z).add(C::new(ck, 0.0));
            b = b * az + ck.abs();
        }
        (p, b)
    } else {
        let w = z.inv();
        let aw = w.abs();
        let mut q = C::new(c[n], 0.0);
        let mut b = c[n].abs();
        for k in (0..n).rev() {
            q = q.mul(w).add(C::new(c[k], 0.0));
            b = b * aw + c[k].abs();
        }
        (q, b)
    }
}

/// То же в double-double (точка z — f64).
fn eval_hat_dd(a: &[DD], z: C) -> (CDD, f64) {
    let n = a.len() - 1;
    let az = z.abs();
    if az <= 1.0 {
        let zz = CDD::from_f64(z.re, z.im);
        let mut p = CDD::new(a[0], DD::ZERO);
        let mut b = a[0].hi.abs();
        for &ak in &a[1..] {
            p = p.mul(zz).add(CDD::new(ak, DD::ZERO));
            b = b * az + ak.hi.abs();
        }
        (p, b)
    } else {
        let w = CDD::from_f64(1.0, 0.0).div(CDD::from_f64(z.re, z.im));
        let aw = 1.0 / az;
        let mut q = CDD::new(a[n], DD::ZERO);
        let mut b = a[n].hi.abs();
        for k in (0..n).rev() {
            q = q.mul(w).add(CDD::new(a[k], DD::ZERO));
            b = b * aw + a[k].hi.abs();
        }
        (q, b)
    }
}

/// М-C-011 в double-double для стадии 3: (N, |P|, B).
fn newton_dd(a: &[DD], z: CDD) -> (CDD, f64, f64) {
    let n = a.len() - 1;
    let zf = C::new(z.re.hi, z.im.hi);
    let az = zf.abs();
    if az <= 1.0 {
        let mut p = CDD::new(a[0], DD::ZERO);
        let mut d = CDD::ZERO;
        let mut b = a[0].hi.abs();
        for &ak in &a[1..] {
            d = d.mul(z).add(p);
            p = p.mul(z).add(CDD::new(ak, DD::ZERO));
            b = b * az + ak.hi.abs();
        }
        (p.div(d), p.abs_f64(), b)
    } else {
        let w = CDD::from_f64(1.0, 0.0).div(z);
        let aw = 1.0 / az;
        let mut q = CDD::new(a[n], DD::ZERO);
        let mut d = CDD::ZERO;
        let mut b = a[n].hi.abs();
        for k in (0..n).rev() {
            d = d.mul(w).add(q);
            q = q.mul(w).add(CDD::new(a[k], DD::ZERO));
            b = b * aw + a[k].hi.abs();
        }
        let nn = DD::new(n as f64);
        let den = CDD::new(q.re.mul(nn), q.im.mul(nn)).sub(w.mul(d));
        (z.mul(q).div(den), q.abs_f64(), b)
    }
}

/// ln ∏_{j≠i} |z_i − z_j| с отдельным двоичным порядком (без переполнения);
/// None — узлы совпали.
fn ln_prod_dist(z: &[C], i: usize) -> Option<f64> {
    let (mut m, mut e) = (1.0f64, 0i32);
    for j in 0..z.len() {
        if j != i {
            let d = z[i].sub(z[j]).abs();
            if d == 0.0 {
                return None;
            }
            m *= d;
            if !(1e-100..=1e100).contains(&m) {
                let k = ilogb(m).unwrap();
                m = ldexp(m, -k);
                e += k;
            }
        }
    }
    Some(libm::log(m) + (e as f64) * core::f64::consts::LN_2)
}

fn shift(z: C, delta: f64) -> C {
    let s = delta * (z.abs() + 1.0);
    z.add(C::new(s, 0.7 * s))
}

/// Стадия 1 (М-C-014). Возвращает число проходов.
fn stage1(c: &[f64], z: &mut [C]) -> u32 {
    let n = z.len();
    let mut frozen = vec![false; n];
    let mut passes = 0;
    while passes < K_F && frozen.iter().any(|f| !f) {
        passes += 1;
        for i in 0..n {
            if frozen[i] {
                continue;
            }
            let (nn, small) = newton_f64(c, z[i]);
            if small {
                frozen[i] = true;
                continue;
            }
            let mut s = C::ZERO;
            let mut coincide = false;
            for j in 0..n {
                if j != i {
                    let d = z[i].sub(z[j]);
                    if d.re == 0.0 && d.im == 0.0 {
                        coincide = true;
                        break;
                    }
                    s = s.add(d.inv_fast());
                }
            }
            if coincide || !nn.is_finite() {
                z[i] = shift(z[i], 1e-3);
                continue;
            }
            let den = C::ONE.sub(nn.mul(s));
            let step = if den.abs() <= 1e-30 { nn } else { nn.div(den) };
            z[i] = z[i].sub(step);
            if step.abs() <= 4.0 * U * z[i].abs() {
                frozen[i] = true;
            }
        }
    }
    passes
}

/// Радиусы М-C-017 в логарифмах; f64::INFINITY — круг не построен.
fn radii(a: &[DD], z: &[C], gamma: f64) -> Vec<f64> {
    let n = z.len();
    let nf = n as f64;
    let a0 = a[0].hi.abs();
    (0..n)
        .map(|i| {
            let (p, b) = eval_hat_dd(a, z[i]);
            let ed = UD * (4.0 * nf + gamma) * b;
            let az = z[i].abs();
            let mut l = libm::log(nf) + libm::log(p.abs_f64() + ed) - libm::log(a0);
            if az > 1.0 {
                l += nf * libm::log(az);
            }
            match ln_prod_dist(z, i) {
                Some(lp) => l -= lp,
                None => return f64::INFINITY,
            }
            if l > 690.0 { f64::INFINITY } else { libm::exp(l) + U * az }
        })
        .collect()
}

/// Стадия 2 (М-C-015). None — перейти к стадии 3.
fn stage2(a: &[DD], c: &[f64], z: &[C], gamma: f64) -> Option<(Vec<C>, Vec<f64>)> {
    let n = z.len();
    let nf = n as f64;
    let a0 = c[0].abs();
    // коэффициенты производной в f64
    let dc: Vec<f64> = (0..n).map(|k| c[k] * ((n - k) as f64)).collect();
    let mut r0 = vec![0.0; n];
    let mut zt = vec![C::ZERO; n];
    let mut errn = vec![0.0; n];
    for i in 0..n {
        let zi = z[i];
        let az = zi.abs();
        let rev = az > 1.0;
        let (p, ba) = eval_hat_dd(a, zi);
        let (d, bd) = eval_hat_f64(&dc, zi);
        let ed = UD * (4.0 * nf + gamma) * ba;
        let e = 16.0 * (nf + 1.0) * U * bd;
        let l = d.abs() - e;
        if !(l > 0.0) {
            return None;
        }
        let mut lr = libm::log(nf) + libm::log(p.abs_f64() + ed) - libm::log(a0);
        if rev {
            lr += nf * libm::log(az);
        }
        lr -= ln_prod_dist(z, i)?;
        r0[i] = if lr > 690.0 { f64::INFINITY } else { libm::exp(lr) };
        let zd = CDD::from_f64(zi.re, zi.im);
        let num = if rev { zd.mul(p) } else { p };
        let nn = num.div(CDD::from_f64(d.re, d.im));
        let (re, im) = zd.sub(nn).to_c64();
        zt[i] = C::new(re, im);
        let zeta = if rev { az } else { 1.0 };
        errn[i] = (zeta * ed + nn.abs_f64() * e) / l;
    }
    let mut r = vec![0.0; n];
    for i in 0..n {
        let mut h = 0.0;
        for j in 0..n {
            if j != i {
                let g = z[i].sub(z[j]).abs() - r0[i] - r0[j];
                if !(g > 0.0) {
                    return None;
                }
                h += 1.0 / g;
            }
        }
        let t = r0[i] * h;
        if !(t < 1.0) {
            return None;
        }
        let rt = r0[i] * t / (1.0 - t) + errn[i];
        let azt = zt[i].abs();
        if !(rt <= 4.0 * U * azt) {
            return None;
        }
        r[i] = rt + U * azt;
    }
    for i in 0..n {
        for j in (i + 1)..n {
            if !(zt[i].sub(zt[j]).abs() > r[i] + r[j]) {
                return None;
            }
        }
    }
    Some((zt, r))
}

/// Стадия 3 (М-C-016).
fn stage3(a: &[DD], z0: &[C], passes1: u32) -> (Vec<C>, bool, u32) {
    let n = z0.len();
    let nf = n as f64;
    let mut z: Vec<CDD> = z0.iter().map(|w| CDD::from_f64(w.re, w.im)).collect();
    let mut frozen = vec![false; n];
    let limit = K_T.saturating_sub(passes1);
    let mut passes = 0;
    let tol = ldexp(1.0, -100);
    while passes < limit && frozen.iter().any(|f| !f) {
        passes += 1;
        for i in 0..n {
            if frozen[i] {
                continue;
            }
            let (nn, pabs, b) = newton_dd(a, z[i]);
            if pabs <= 4.0 * nf * UD * b {
                frozen[i] = true;
                continue;
            }
            let mut s = CDD::ZERO;
            let mut coincide = false;
            for j in 0..n {
                if j != i {
                    let d = z[i].sub(z[j]);
                    if d.re.hi == 0.0 && d.im.hi == 0.0 {
                        coincide = true;
                        break;
                    }
                    s = s.add(CDD::from_f64(1.0, 0.0).div(d));
                }
            }
            if coincide || !(nn.re.hi.is_finite() && nn.im.hi.is_finite()) {
                let w = shift(C::new(z[i].re.hi, z[i].im.hi), ldexp(1.0, -30));
                z[i] = CDD::from_f64(w.re, w.im);
                continue;
            }
            let den = CDD::from_f64(1.0, 0.0).sub(nn.mul(s));
            let step = if den.abs_f64() <= 1e-30 { nn } else { nn.div(den) };
            z[i] = z[i].sub(step);
            if step.abs_f64() <= tol * z[i].abs_f64() {
                frozen[i] = true;
            }
        }
    }
    // уточнение Ньютона, до 3 шагов
    for i in 0..n {
        let (_, mut p0, mut b0) = newton_dd(a, z[i]);
        for _ in 0..3 {
            let (nn, _, _) = newton_dd(a, z[i]);
            let mut gap = f64::INFINITY;
            for j in 0..n {
                if j != i {
                    gap = gap.min(z[i].sub(z[j]).abs_f64());
                }
            }
            if !(nn.abs_f64() < 0.5 * gap) {
                break;
            }
            let zn = z[i].sub(nn);
            let (_, p1, b1) = newton_dd(a, zn);
            if p1 / b1 < p0 / b0 {
                z[i] = zn;
                p0 = p1;
                b0 = b1;
            } else {
                break;
            }
        }
    }
    let mut ok = true;
    for i in 0..n {
        let (_, p, b) = newton_dd(a, z[i]);
        if !frozen[i] && p > 64.0 * nf * UD * b {
            ok = false;
        }
    }
    let out = z.iter().map(|w| { let (re, im) = w.to_c64(); C::new(re, im) }).collect();
    (out, ok, passes)
}

/// М-C-020 (упрощённо): корень в круге, задевающем ось, — вещественный;
/// сопряжённые пары с пересекающимися кругами выравниваются; затем порядок
/// по (Re, Im). Отрицательный радиус — круга нет.
fn finish(mut z: Vec<C>, mut r: Vec<f64>, nz: usize) -> (Vec<C>, Vec<f64>) {
    let n = z.len();
    for i in 0..n {
        if z[i].im.abs() <= r[i] {
            z[i].im = 0.0;
        }
    }
    let mut used = vec![false; n];
    for i in 0..n {
        if used[i] || z[i].im <= 0.0 {
            continue;
        }
        let mut best = usize::MAX;
        let mut bd = f64::INFINITY;
        for j in 0..n {
            if j != i && !used[j] && z[j].im < 0.0 {
                let d = z[j].sub(z[i].conj()).abs();
                if d < bd {
                    bd = d;
                    best = j;
                }
            }
        }
        // пара только если круги z_j и сопряжённого z_i пересекаются
        if best != usize::MAX && bd <= r[i] + r[best] {
            let re = 0.5 * (z[i].re + z[best].re);
            let im = 0.5 * (z[i].im - z[best].im);
            let rr = r[i].max(r[best]);
            z[i] = C::new(re, im);
            z[best] = C::new(re, -im);
            r[i] = rr;
            r[best] = rr;
            used[i] = true;
            used[best] = true;
        }
    }
    for _ in 0..nz {
        z.push(C::ZERO);
        r.push(0.0);
    }
    let mut idx: Vec<usize> = (0..z.len()).collect();
    idx.sort_by(|&a, &b| z[a].re.total_cmp(&z[b].re).then(z[a].im.total_cmp(&z[b].im)));
    (idx.iter().map(|&k| z[k]).collect(), idx.iter().map(|&k| r[k]).collect())
}

/// γ сборки в E_d (М-C-016, М-C-017): 8(n + 1) для многочлена степени n,
/// собранного по М-B-040; тот же множитель c_n в tolerances.md.
pub fn gamma_assembly(n: usize) -> f64 {
    8.0 * (n as f64 + 1.0)
}

/// Основной путь: три стадии. `gamma` — множитель ошибки сборки в E_d
/// (М-C-017; для отдельного массива с M = |a| брать 0).
pub fn roots(a_in: &[DD], gamma: f64) -> Roots {
    let (a, nz) = prepare(a_in);
    let n = a.len() - 1;
    if n == 0 {
        let (z, r) = finish(vec![], vec![], nz);
        return Roots { z, radius: r, stage: 2, ok: true, passes1: 0, passes3: 0 };
    }
    if n == 1 {
        let q = a[1].div(a[0]).neg();
        let (z, r) = finish(vec![C::new(q.to_f64(), 0.0)], vec![U * q.hi.abs()], nz);
        return Roots { z, radius: r, stage: 2, ok: true, passes1: 0, passes3: 0 };
    }
    let c: Vec<f64> = a.iter().map(|x| x.to_f64()).collect();
    let mut z = initial(&c);
    let p1 = stage1(&c, &mut z);
    if let Some((zt, r)) = stage2(&a, &c, &z, gamma) {
        let (z, r) = finish(zt, r, nz);
        return Roots { z, radius: r, stage: 2, ok: true, passes1: p1, passes3: 0 };
    }
    let (z3, ok, p3) = stage3(&a, &z, p1);
    let r = radii(&a, &z3, gamma);
    let (z, r) = finish(z3, r, nz);
    Roots { z, radius: r, stage: 3, ok, passes1: p1, passes3: p3 }
}

/// Только стадия 1 в f64 (для сравнения f64 / double-double в п. 6).
pub fn roots_f64(a_in: &[f64]) -> Vec<C> {
    let dd: Vec<DD> = a_in.iter().map(|&x| DD::new(x)).collect();
    let (a, nz) = prepare(&dd);
    let n = a.len() - 1;
    let c: Vec<f64> = a.iter().map(|x| x.to_f64()).collect();
    if n == 0 {
        return finish(vec![], vec![], nz).0;
    }
    if n == 1 {
        return finish(vec![C::new(-c[1] / c[0], 0.0)], vec![0.0], nz).0;
    }
    let mut z = initial(&c);
    stage1(&c, &mut z);
    // радиусов нет: без привязки к оси и без сопряжения, только порядок
    let r = vec![-1.0; n];
    finish(z, r, nz).0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: C, re: f64, im: f64, tol: f64) -> bool {
        (a.re - re).abs() <= tol && (a.im - im).abs() <= tol
    }

    #[test]
    fn initial_p3_minus_1() {
        let z = initial(&[1.0, 0.0, 0.0, -1.0]);
        assert!(close(z[0], -0.112152526935, -0.993691003633, 1e-12));
        assert!(close(z[1], 0.916637916126, 0.399718564392, 1e-12));
        assert!(close(z[2], -0.804485389191, 0.593972439241, 1e-12));
    }

    #[test]
    fn one_pass_p3_minus_1() {
        // М-C-013: один проход Гаусса–Зейделя
        let c = [1.0, 0.0, 0.0, -1.0];
        let mut z = initial(&c);
        for i in 0..3 {
            let (nn, _) = newton_f64(&c, z[i]);
            let mut s = C::ZERO;
            for j in 0..3 {
                if j != i {
                    s = s.add(z[i].sub(z[j]).inv());
                }
            }
            z[i] = z[i].sub(nn.div(C::ONE.sub(nn.mul(s))));
        }
        assert!(close(z[0], -0.545184712812, -0.838315948146, 1e-11));
        assert!(close(z[1], 0.999677950310, -0.025377069630, 1e-11));
        assert!(close(z[2], -0.504473653037, 0.863427086320, 1e-11));
    }

    #[test]
    fn wilkinson10_exact() {
        let f: Vec<Vec<DD>> = (1..=10).map(|k| vec![DD::ONE, DD::new(-(k as f64))]).collect();
        let a = crate::poly::product(&f).unwrap();
        let r = roots(&a, 0.0);
        for (k, z) in r.z.iter().enumerate() {
            assert_eq!(z.re, (k + 1) as f64, "{r:?}");
            assert_eq!(z.im, 0.0);
        }
    }

    #[test]
    fn uc03_point() {
        // М-C-031: D = [0,316017; 1,5571; 2,27; 1 + A], A = 1
        let a = [DD::new(0.316017), DD::new(1.5571), DD::new(2.27), DD::new(2.0)];
        let r = roots(&a, 0.0);
        assert!(close(r.z[0], -3.345658598578, 0.0, 1e-11), "{r:?}");
        assert!(close(r.z[1], -0.790803986262, -1.125285124111, 1e-11));
        assert!(close(r.z[2], -0.790803986262, 1.125285124111, 1e-11));
    }

    #[test]
    fn zero_roots_and_degree1() {
        let r = roots(&[DD::new(2.0), DD::new(4.0), DD::ZERO, DD::ZERO], 0.0);
        assert_eq!(r.z, vec![C::new(-2.0, 0.0), C::ZERO, C::ZERO]);
    }
}
