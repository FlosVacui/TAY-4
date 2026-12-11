//! Процесс: РК4 с постоянным шагом (М-F-011), звено в форме М-F-004,
//! реле типа 5 (М-F-008) с памятью, которая меняется только после
//! принятого шага.

/// Звено n/d, числитель выровнен до длины знаменателя (М-B-005).
#[derive(Clone, Debug)]
pub struct Link {
    pub n: Vec<f64>,
    pub d: Vec<f64>,
}

impl Link {
    pub fn new(num: &[f64], den: &[f64]) -> Link {
        assert!(num.len() <= den.len(), "числитель старше знаменателя");
        let mut n = vec![0.0; den.len() - num.len()];
        n.extend_from_slice(num);
        Link { n, d: den.to_vec() }
    }
    pub fn order(&self) -> usize {
        self.d.len() - 1
    }
    /// Прямой коэффициент K_X = n_0/d_0.
    pub fn k(&self) -> f64 {
        self.n[0] / self.d[0]
    }
    /// Известная часть выхода B_X (М-F-004).
    #[inline]
    pub fn b(&self, s: &[f64]) -> f64 {
        let q = self.order();
        let k = self.k();
        let mut acc = 0.0;
        for l in 1..=q {
            acc += (self.n[l] - k * self.d[l]) * s[q - l];
        }
        acc
    }
    /// Производные состояний при входе j.
    #[inline]
    pub fn deriv(&self, s: &[f64], j: f64, ds: &mut [f64]) {
        let q = self.order();
        for i in 0..q - 1 {
            ds[i] = s[i + 1];
        }
        let mut acc = j;
        for l in 1..=q {
            acc -= self.d[l] * s[q - l];
        }
        ds[q - 1] = acc / self.d[0];
    }
}

/// Нелинейность между ошибкой и объектом.
#[derive(Clone, Copy, Debug)]
pub enum Nl {
    /// Тип 1: N(ξ) = ξ.
    Linear,
    /// Тип 5: реле с зоной и гистерезисом (c, a, b).
    Relay5 { c: f64, a: f64, b: f64 },
}

const ETA: f64 = 1e-10;
const DELTA: f64 = 1e-4;

/// Выход нелинейности при памяти `p` (предыдущий выход).
#[inline]
pub fn nl_out(nl: Nl, xi: f64, p: f64) -> f64 {
    match nl {
        Nl::Linear => xi,
        Nl::Relay5 { c, a, b } => {
            let r = xi.abs();
            let cc = c.abs();
            let s = if r < ETA { 0.0 } else if xi > 0.0 { 1.0 } else { -1.0 };
            let h = if p.abs() > ETA && a > ETA { cc * s } else { p };
            if r > b + DELTA {
                cc * s
            } else if r < a - DELTA {
                0.0
            } else {
                h
            }
        }
    }
}

/// Результат: y и u в узлах t_k = k·T/N, k = 0…N.
#[derive(Clone, Debug)]
pub struct Trajectory {
    pub y: Vec<f64>,
    pub u: Vec<f64>,
}

/// Замкнутый контур f → e = f − y → N → W → y, f = 1(t).
/// РК4 с постоянным шагом h = T/N (М-F-011).
pub fn simulate(w: &Link, nl: Nl, t_end: f64, n_steps: usize) -> Trajectory {
    let q = w.order();
    assert!(w.k() == 0.0, "W должна быть строго правильной (K_W = 0)");
    let h = t_end / (n_steps as f64);
    let f = 1.0;
    let mut s = vec![0.0; q];
    let mut mem = 0.0; // память реле
    let mut y = Vec::with_capacity(n_steps + 1);
    let mut u = Vec::with_capacity(n_steps + 1);
    // сигналы в начальной точке (пятый вызов для k = 0)
    let y0 = w.b(&s);
    let u0 = nl_out(nl, f - y0, mem);
    mem = u0;
    y.push(y0);
    u.push(u0);
    let (mut k1, mut k2, mut k3, mut k4) = (vec![0.0; q], vec![0.0; q], vec![0.0; q], vec![0.0; q]);
    let mut tmp = vec![0.0; q];
    let rhs = |st: &[f64], mem: f64, ds: &mut [f64]| {
        let yy = w.b(st);
        let uu = nl_out(nl, f - yy, mem);
        w.deriv(st, uu, ds);
    };
    for _ in 0..n_steps {
        rhs(&s, mem, &mut k1);
        for i in 0..q {
            tmp[i] = s[i] + 0.5 * h * k1[i];
        }
        rhs(&tmp, mem, &mut k2);
        for i in 0..q {
            tmp[i] = s[i] + 0.5 * h * k2[i];
        }
        rhs(&tmp, mem, &mut k3);
        for i in 0..q {
            tmp[i] = s[i] + h * k3[i];
        }
        rhs(&tmp, mem, &mut k4);
        for i in 0..q {
            s[i] += h * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]) / 6.0;
        }
        // пятый вызов: сигналы в принятом состоянии, фиксация памяти
        let yy = w.b(&s);
        let uu = nl_out(nl, f - yy, mem);
        mem = uu;
        y.push(yy);
        u.push(uu);
    }
    Trajectory { y, u }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_control_number() {
        // М-F-004: (4p+5)/(2p+3), s1 = 2, j = 7
        let l = Link::new(&[4.0, 5.0], &[2.0, 3.0]);
        let s = [2.0];
        assert_eq!(l.k(), 2.0);
        assert_eq!(l.b(&s), -2.0);
        assert_eq!(l.b(&s) + l.k() * 7.0, 12.0);
        let mut ds = [0.0];
        l.deriv(&s, 7.0, &mut ds);
        assert_eq!(ds[0], 0.5);
    }

    #[test]
    fn relay5_control_number() {
        // М-F-008: c = 2, a = 1, b = 2; входы 0; 1,5; 3; 1,5; 0 → 0; 0; 2; 2; 0
        let nl = Nl::Relay5 { c: 2.0, a: 1.0, b: 2.0 };
        let mut p = 0.0;
        let mut out = vec![];
        for xi in [0.0, 1.5, 3.0, 1.5, 0.0] {
            p = nl_out(nl, xi, p);
            out.push(p);
        }
        assert_eq!(out, vec![0.0, 0.0, 2.0, 2.0, 0.0]);
    }

    #[test]
    fn first_order_rk4() {
        // y' = -y + 1 при W = 1/(p+1) без обратной связи нельзя; проверим
        // замкнутый контур 1/(p) → y = 1 − e^{−t}
        let w = Link::new(&[1.0], &[1.0, 0.0]);
        let tr = simulate(&w, Nl::Linear, 1.0, 1000);
        let exact = 1.0 - libm::exp(-1.0);
        assert!((tr.y[1000] - exact).abs() < 1e-13);
    }
}
