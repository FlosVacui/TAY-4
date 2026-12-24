//! Снимок битов на наборе многочленов: значения, оценки, число проходов.
//!
//! Правильность проверяют другие тесты и сверка с оракулом. Этот ловит любое
//! незамеченное изменение хода счёта и расхождение битов между ОС (ADR-0002,
//! правило 1). Число меняется только вместе с объяснением в отчёте.

use super::super::compat::{self, Bairstow};
use super::*;

/// FNV-1a.
struct Hash(u64);

impl Hash {
    fn add(&mut self, x: u64) {
        for b in x.to_le_bytes() {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    fn dd(&mut self, x: Dd) {
        self.add(x.hi().to_bits());
        self.add(x.lo().to_bits());
    }
    fn roots(&mut self, r: &Result<Roots>) {
        let Ok(r) = r else { return self.add(77) };
        self.add(r.status() as u64);
        for x in r.as_slice() {
            [x.z.re, x.z.im, x.radius, x.sensitivity].iter().for_each(|v| self.add(v.to_bits()));
            self.add(x.multiplicity as u64 * 2 + u64::from(x.doubtful));
        }
        r.groups().iter().for_each(|g| self.add(g.center_error.to_bits()));
    }
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 =
            self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
    fn milli(&mut self) -> RBig {
        dec(1 + self.below(5000) as i64, -3)
    }
}

/// Набор: контуры, кратные и близкие корни, случайные коэффициенты, малые
/// коэффициенты у порога 10⁻¹² метода 1.1.
fn corpus() -> Vec<Bounded> {
    let mut r = Rng(54);
    (0..320)
        .map(|i| match i % 8 {
            0 | 1 => {
                let f: Vec<_> = (0..=r.below(9)).map(|_| plus(r.milli())).collect();
                let tail = Poly::new(vec![r.milli(), r.milli()]).unwrap();
                once(&Poly::product(&f).unwrap().add(&tail).unwrap())
            }
            2 | 3 => {
                let mut p = power(&plus(r.milli()), 1 + r.below(4) as usize);
                for _ in 0..r.below(3) {
                    let (a, b) = (r.milli(), r.milli());
                    let q = Poly::new(vec![RBig::ONE, a.clone(), &a * &a + b]).unwrap();
                    p = p.mul(&power(&q, 1 + r.below(3) as usize)).unwrap();
                }
                once(&p)
            }
            4 => {
                let a = r.milli();
                let gap = dec(1, -3 - r.below(13) as i32);
                let f = [a.clone(), a + gap, r.milli(), r.milli()].map(plus);
                once(&Poly::product(&f).unwrap())
            }
            5 => from_f64(
                &(0..2 + r.below(14))
                    .map(|_| (r.below(20_001) as f64 - 10_000.0) / 4096.0)
                    .collect::<Vec<_>>(),
            ),
            6 => {
                // порядки до 2^±250: метод 1.1 застревает и теряет числа
                let c = (0..=3 + r.below(8)).map(|_| {
                    let m = r.below(7) as f64 - 3.0;
                    m * ldexp(1.0, r.below(500) as i32 - 250)
                });
                from_f64(&c.collect::<Vec<_>>())
            }
            _ => from_f64(
                &(0..3 + r.below(5))
                    .map(|_| {
                        let m = 1.0 + r.below(4096) as f64 / 4096.0;
                        let e = r.below(46) as i32;
                        ldexp(if r.below(2) == 0 { m } else { -m }, -e)
                    })
                    .collect::<Vec<_>>(),
            ),
        })
        .collect()
}

#[test]
fn bits_and_course_are_frozen() {
    let (mut main, mut old) = (Hash(0xcbf2_9ce4_8422_2325), Hash(0xcbf2_9ce4_8422_2325));
    for p in corpus() {
        main.roots(&find(&p, &()));
        old.roots(&compat::find(&p, &()));
        if p.is_zero() {
            continue;
        }
        let p = p.reduce_degree();
        if p.degree() > 2 && !p.poly().coeffs()[p.degree()].is_zero() {
            let nodes = work(&p, 64.0).solve(Limits::SPEC, &()).unwrap();
            nodes.passes.iter().for_each(|&k| main.add(k as u64));
            for (z, r) in nodes.z.iter().zip(&nodes.r) {
                main.dd(z.re);
                main.dd(z.im);
                main.add(r.to_bits());
            }
        }
        let mut b = Bairstow::new(p.poly().coeffs());
        b.run(&()).unwrap();
        old.add(b.iterations as u64);
        for z in &b.z {
            old.dd(z.re);
            old.dd(z.im);
        }
    }
    assert_eq!(
        (main.0, old.0),
        (0xc77f_890b_d8c8_f62a, 0xfee7_4ee0_d288_5482),
        "{:#018x}, {:#018x}",
        main.0,
        old.0
    );
}
