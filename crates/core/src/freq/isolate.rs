//! Изоляция корней на участке по знакам производных (М-E-010).
//!
//! Если производная порядка m не обращается в нуль, производная порядка m − 1
//! монотонна, и так далее до самой функции (теорема Ролля). Знак каждой
//! производной известен только там, где она больше своей ошибки. Поэтому вниз
//! передаются не точки деления, а **зоны**: участки, где знак неизвестен. Вне
//! зон функция доказуемо монотонна, внутри зоны она меняется не больше чем на
//! длину зоны, умноженную на границу производной.

/// Зона, где знак функции неизвестен или меняется.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Zone {
    pub(super) lo: f64,
    pub(super) hi: f64,
    /// Лучшая оценка особой точки: корень или стационарная точка.
    pub(super) at: f64,
    /// Граница |функции| в зоне.
    sup: f64,
    /// Функция в зоне монотонна и меняет знак: корень ровно один.
    pub(super) single: bool,
}

/// Функция одного уровня: производная порядка j, делённая на j!, или — при
/// j = 0 — сам остаток.
pub(super) struct Layer<'f> {
    /// Значение; ноль, если оно меньше своей ошибки.
    pub(super) value: &'f dyn Fn(f64) -> f64,
    /// Границы модуля: |g| не больше первого числа и не меньше второго.
    pub(super) range: &'f dyn Fn(f64) -> (f64, f64),
}

impl Layer<'_> {
    /// Ближайшая к `from` точка по дороге к `to`, где `known` верно; в самом
    /// `to` оно верно. Функция между ними монотонна, поэтому дальше знак уже не
    /// меняется.
    fn edge(&self, from: f64, to: f64, known: &dyn Fn(f64) -> bool) -> f64 {
        let mut step = (to - from) * f64::EPSILON * f64::EPSILON;
        let mut last = from;
        // шаг растёт вчетверо: до `to` не больше 53 шагов
        while step.abs() < (to - from).abs() {
            let x = from + step;
            if x != last {
                if known((self.value)(x)) {
                    return self.tighten(last, x, known);
                }
                last = x;
            }
            step *= 4.0;
        }
        self.tighten(last, to, known)
    }

    /// Сужает границу зоны: `bad` — внутри, `good` — снаружи.
    fn tighten(&self, bad: f64, good: f64, known: &dyn Fn(f64) -> bool) -> f64 {
        let (mut bad, mut good) = (bad, good);
        for _ in 0..4 {
            let x = 0.5 * (bad + good);
            if known((self.value)(x)) { good = x } else { bad = x }
        }
        good
    }

    /// Зона корня монотонной функции на [a; b]; знаки на концах разные.
    fn root(&self, a: f64, b: f64, fa: f64, fb: f64) -> Zone {
        let at = solve(&mut |x| (self.value)(x), a, b, fa, fb);
        let side = |end: f64, sign: f64| {
            let known = |v: f64| v * sign > 0.0;
            if known((self.value)(at)) { at } else { self.edge(at, end, &known) }
        };
        let (lo, hi) = (side(a, fa), side(b, fb));
        let sup = (self.range)(lo).0.max((self.range)(hi).0);
        Zone { lo, hi, at, sup, single: true }
    }

    /// Зоны функции по зонам её производной. `order` — множитель в
    /// (g^(j)/j!)′ = (j + 1)·g^(j+1)/(j + 1)!. `None` — знак на краю участка
    /// неизвестен: доказать ничего нельзя.
    pub(super) fn descend(&self, above: &[Zone], order: f64, rho: f64) -> Option<Vec<Zone>> {
        let mut out: Vec<Zone> = Vec::new();
        let (mut a, mut fa) = (-rho, (self.value)(-rho));
        if fa == 0.0 {
            return None;
        }
        for k in 0..=above.len() {
            let next = above.get(k);
            let b = next.map_or(rho, |z| z.lo);
            let fb = (self.value)(b);
            // [a; b] — монотонный кусок; при fa = 0 последняя зона открыта в a
            if fa == 0.0 {
                let end = if fb == 0.0 { b } else { self.edge(a, b, &|v| v != 0.0) };
                self.grow(out.last_mut(), end);
                (a, fa) = (end, (self.value)(end));
            }
            if fa != 0.0 && fb == 0.0 {
                let start = self.edge(b, a, &|v| v != 0.0);
                let fs = (self.value)(start);
                if fa * fs < 0.0 {
                    out.push(self.root(a, start, fa, fs));
                }
                out.push(Zone { lo: start, hi: b, at: b, sup: 0.0, single: false });
                self.grow(out.last_mut(), b);
            } else if fa * fb < 0.0 {
                out.push(self.root(a, b, fa, fb));
            }
            let Some(z) = next else {
                if fb == 0.0 {
                    return None;
                }
                break;
            };
            // внутри зоны производной функция меняется не больше чем на change
            let change = (z.hi - z.lo) * order * z.sup;
            let fc = (self.value)(z.hi);
            let kept = fb * fc > 0.0 && (self.range)(b).1 > change;
            if !kept {
                if fb != 0.0 {
                    out.push(Zone { lo: b, hi: b, at: z.at, sup: 0.0, single: false });
                }
                self.grow(out.last_mut(), b);
                self.grow(out.last_mut(), z.hi);
                if let Some(last) = out.last_mut() {
                    last.at = z.at;
                    last.sup += change;
                }
            }
            (a, fa) = (z.hi, fc);
        }
        Some(out)
    }

    /// Расширяет зону до `end`; граница модуля — по обоим концам.
    fn grow(&self, zone: Option<&mut Zone>, end: f64) {
        if let Some(z) = zone {
            z.sup = z.sup.max((self.range)(z.lo).0).max((self.range)(end).0);
            z.hi = z.hi.max(end);
            z.single = false;
        }
    }
}

/// Корень непрерывной `f` на [a; b] с разными знаками на концах: ложное
/// положение; если участок не сузился вдвое, следующий шаг — середина.
/// Останов — соседние числа f64 или точный нуль. М-E-010.
pub(super) fn solve(f: &mut dyn FnMut(f64) -> f64, a: f64, b: f64, fa: f64, fb: f64) -> f64 {
    let (mut a, mut b, mut fa, mut fb) = (a, b, fa, fb);
    let mut halve = false;
    for _ in 0..300 {
        let width = b - a;
        let middle = a + width * 0.5;
        if !(middle > a && middle < b) {
            break;
        }
        let mut x = middle;
        if !halve {
            let step = width * (fa / (fa - fb));
            // шаг от ближнего конца удваивается: корень попадает в узкую скобку
            x = if step < width * 0.125 {
                a + 2.0 * step
            } else if width - step < width * 0.125 {
                b - 2.0 * (width - step)
            } else {
                a + step
            };
            // корень в последнем разряде у конца
            if x <= a {
                x = a.next_up();
            } else if x >= b {
                x = b.next_down();
            }
            if !(x > a && x < b) {
                x = middle;
            }
        }
        let fx = f(x);
        if fx == 0.0 {
            return x;
        }
        if (fx > 0.0) == (fa > 0.0) {
            (a, fa) = (x, fx);
        } else {
            (b, fb) = (x, fx);
        }
        halve = b - a > width * 0.5;
    }
    if fa.abs() <= fb.abs() { a } else { b }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Многочлен по возрастанию степеней с постоянной ошибкой значения.
    fn zones(c: &[f64], noise: f64) -> Option<Vec<Zone>> {
        // g^(j)/j! прямой суммой: C(k, j)·c_k·h^(k−j)
        let at = |j: usize, h: f64| {
            (j..c.len()).rev().fold(0.0, |v, k| {
                let b = (0..j).fold(1.0, |r, i| r * (k - i) as f64 / (i + 1) as f64);
                v * h + b * c[k]
            })
        };
        let mut found = Vec::new();
        for j in (0..c.len() - 1).rev() {
            let value = |h: f64| {
                let v = at(j, h);
                if v.abs() <= noise { 0.0 } else { v }
            };
            let range = |h: f64| (at(j, h).abs() + noise, (at(j, h).abs() - noise).max(0.0));
            let layer = Layer { value: &value, range: &range };
            found = layer.descend(&found, (j + 1) as f64, 1.0)?;
        }
        Some(found)
    }

    #[test]
    fn simple_roots_are_single() {
        // (h − 1/2)(h + 1/4)(h − 1/8)
        let z = zones(&[1.0 / 64.0, -3.0 / 32.0, -3.0 / 8.0, 1.0], 1e-15).unwrap();
        assert_eq!(z.len(), 3, "{z:?}");
        for (z, root) in z.iter().zip([-0.25, 0.125, 0.5]) {
            assert!(z.single && z.lo <= root && root <= z.hi && z.hi - z.lo < 1e-13, "{z:?}");
        }
        // без корней зон нет
        assert_eq!(zones(&[1.0, 0.3, 0.25], 1e-15), Some(vec![]));
        assert_eq!(zones(&[1.0, 0.0, 1.0], 1e-15), Some(vec![]));
        // знак на краю тонет в ошибке
        assert_eq!(zones(&[1.0, 1.0], 1e-3), None);
        assert_eq!(zones(&[-1.0, 1.0], 1e-3), None);
    }

    #[test]
    fn close_roots_are_found_or_enclosed() {
        // (h − a)(h + a) с ошибкой ε: видна пара при a² > ε, иначе одна зона
        for k in 1..40 {
            let a = crate::math::exp10(-0.25 * f64::from(k));
            for noise in [1e-15, 1e-10, 1e-5] {
                let Some(z) = zones(&[-a * a, 0.0, 1.0], noise) else { continue };
                let inside = |x: f64| z.iter().any(|z| z.lo <= x && x <= z.hi);
                assert!(inside(a) && inside(-a), "{a} {noise}: {z:?}");
                let both = z.iter().filter(|z| z.single).count() == 2;
                // у самого порога годятся оба ответа
                assert!(both || a * a < 4.0 * noise, "{a} {noise}: {z:?}");
                assert!(!both || a * a > noise, "{a} {noise}: {z:?}");
            }
        }
    }

    #[test]
    fn three_roots_in_a_noisy_cluster_stay_enclosed() {
        // h³ − a²h: средний корень и пара рядом; производная тонет раньше
        for k in 4..60 {
            let a = crate::math::exp10(-0.1 * f64::from(k));
            for noise in [1e-14, 1e-9, 1e-6] {
                let Some(z) = zones(&[0.0, -a * a, 0.0, 1.0], noise) else { continue };
                for root in [-a, 0.0, a] {
                    let inside = z.iter().filter(|z| z.lo <= root && root <= z.hi).count();
                    assert_eq!(inside, 1, "{a} {noise} {root}: {z:?}");
                }
                // зона с одним обещанным корнем держит ровно один
                for z in z.iter().filter(|z| z.single) {
                    let n = [-a, 0.0, a].iter().filter(|r| z.lo <= **r && **r <= z.hi).count();
                    assert_eq!(n, 1, "{a} {noise}: {z:?}");
                }
            }
        }
    }

    /// Зона производной [−0,1; 0,1] с границей 1 и множителем 3 разрешает
    /// функции измениться на 0,6.
    #[test]
    fn zone_is_passed_only_with_a_proof() {
        let above = [Zone { lo: -0.1, hi: 0.1, at: 0.0, sup: 1.0, single: false }];
        let run = |size: f64| {
            let (value, range) = (|_: f64| size, |_: f64| (size, size));
            Layer { value: &value, range: &range }.descend(&above, 3.0, 1.0).unwrap()
        };
        assert_eq!(run(0.7), []);
        let z = run(0.5);
        assert_eq!((z.len(), z[0].lo, z[0].hi, z[0].at, z[0].single), (1, -0.1, 0.1, 0.0, false));
        assert!((z[0].sup - 1.1).abs() < 1e-15, "{z:?}");
    }

    /// Граница модуля в зоне корня — по обоим концам, в объединённой зоне — по
    /// всем кускам, и обещания одного корня у неё больше нет.
    #[test]
    fn bounds_of_a_zone() {
        // знак известен при |h| > 0,25; слева модуль втрое больше
        let value = |h: f64| if h.abs() <= 0.25 { 0.0 } else { h };
        let range = |h: f64| (if h < 0.0 { 3.0 * h.abs() } else { h }, 0.0);
        let layer = Layer { value: &value, range: &range };
        let z = layer.descend(&[], 1.0, 1.0).unwrap();
        assert!(z.len() == 1 && z[0].single && z[0].lo < -0.25 && z[0].hi > 0.25, "{z:?}");
        assert_eq!(z[0].sup, 3.0 * z[0].lo.abs());
        // зона производной накрывает ноль: корень внутри может быть не один
        let above = [Zone { lo: -0.1, hi: 0.5, at: 0.0, sup: 0.5, single: true }];
        let z = layer.descend(&above, 2.0, 1.0).unwrap();
        assert!(z.len() == 1 && !z[0].single && z[0].lo < -0.25 && z[0].hi == 0.5, "{z:?}");
        assert!((z[0].sup - (3.0 * z[0].lo.abs() + 0.6)).abs() < 1e-15, "{z:?}");
    }

    /// Корень перед местом, где знак снова тонет в ошибке, не теряется.
    #[test]
    fn root_before_a_lost_sign_is_kept() {
        let above = [Zone { lo: 0.9, hi: 0.95, at: 0.92, sup: 0.0, single: false }];
        let value = |h: f64| if h > 0.8 && h < 0.97 { 0.0 } else { h };
        let range = |h: f64| (h.abs(), h.abs());
        let z = Layer { value: &value, range: &range }.descend(&above, 1.0, 1.0).unwrap();
        assert_eq!(z.len(), 2, "{z:?}");
        assert!(z[0].single && z[0].at.abs() < 1e-15);
        assert!(!z[1].single && z[1].lo > 0.7 && z[1].lo <= 0.8 && z[1].hi >= 0.97, "{z:?}");
    }

    #[test]
    fn m_e_010_false_position_with_halving() {
        let run = |f: &dyn Fn(f64) -> f64, a: f64, b: f64| {
            let mut calls = 0;
            let mut g = |x: f64| {
                assert!(x > a && x < b);
                calls += 1;
                f(x)
            };
            (solve(&mut g, a, b, f(a), f(b)), calls)
        };
        // прямая, парабола в обе стороны, кубика с пологим концом
        let (x, calls) = run(&|x| x - 1.0 / 3.0, 0.0, 1.0);
        assert!((x - 1.0 / 3.0).abs() <= 1e-16 && calls < 12, "{x} {calls}");
        for (f, root) in [
            ((|x| x * x - 2.0) as fn(f64) -> f64, 2f64.sqrt()),
            (|x| 2.0 - x * x, 2f64.sqrt()),
            (|x| (x - 1.7) * (x - 1.7) * (x - 1.7), 1.7),
            (|x| x * x * x * x * x * x - 60.0, 1.978_602_446_467_926_4),
        ] {
            let (x, calls) = run(&f, 0.5, 3.0);
            assert!((x - root).abs() <= 5e-16, "{x} ≠ {root}");
            assert!(calls < 100, "{calls}");
        }
        // скачок: ответ — один из двух соседних f64
        let (x, calls) = run(&|x| if x < 1.1 { -1.0 } else { 5.0 }, 1.0, 2.0);
        assert!((x - 1.1).abs() <= f64::EPSILON && calls <= 110, "{x} {calls}");
    }
}
