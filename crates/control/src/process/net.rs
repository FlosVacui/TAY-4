//! Уравнения схемы: звенья в канонической форме и сумматоры (М-F-004, М-F-005).
//!
//! Один и тот же набор формул считает и сигналы, и их производные: сумматоры
//! линейны, меняется только закон N — в производных вместо N(ξ) стоит N′·ξ̇.

use tay4_core::math::{exponent, ldexp};
use tay4_core::{Dd, Error, Result, Tf};

use crate::MAX_ORDER;
use crate::process::ProcessModel;
use crate::scheme::BlockOrder;

/// Звено с состояниями s₁…s_q: ṡ_i = s_{i+1}, ṡ_q = (вход − Σ d·s)/d₀. М-F-004.
#[derive(Clone, Debug)]
pub(crate) struct Block {
    /// Номер s₁ в общем векторе.
    first: usize,
    /// d₀.
    lead: f64,
    /// d_q…d₁: множители при s₁…s_q.
    den: Vec<f64>,
    /// Выход от состояния B_X: множители при s₁…s_q.
    out: Vec<f64>,
    /// Прямой коэффициент K∞.
    direct: f64,
}

impl Block {
    fn new(tf: &Tf, direct: Dd, first: usize) -> Result<Self> {
        let (num, den) = (tf.aligned_num()?, tf.den());
        // s_i стоит при коэффициентах с номером q − i + 1.
        let order = || (1..=tf.order()).rev();
        // Разность — в double-double: в f64 она теряет цифры (раздел 7, п. 1).
        let out = |l: usize| (num.coeffs()[l] - direct * den.coeffs()[l]).to_f64();
        let block = Self {
            first,
            lead: den.coeffs()[0].to_f64(),
            den: order().map(|l| den.coeffs()[l].to_f64()).collect(),
            out: order().map(out).collect(),
            direct: direct.to_f64(),
        };
        let finite = |v: &[f64]| v.iter().all(|x| x.is_finite());
        if finite(&block.den) && finite(&block.out) && finite(&[block.lead, block.direct]) {
            Ok(block)
        } else {
            Err(Error::RangeHigh)
        }
    }

    #[inline]
    fn states<'a>(&self, s: &'a [f64]) -> &'a [f64] {
        &s[self.first..self.first + self.den.len()]
    }

    /// Номер первого состояния и множители выхода.
    pub(crate) fn weights(&self) -> (usize, &[f64]) {
        (self.first, &self.out)
    }

    /// B_X: выход без прямого члена.
    #[inline]
    pub(crate) fn output(&self, s: &[f64]) -> f64 {
        dot(&self.out, self.states(s))
    }

    /// Прямой член K∞·вход. При K∞ = 0 вход не читается: там может стоять
    /// нечисло — признак лишнего чтения истории.
    #[inline]
    fn pass(&self, input: f64) -> f64 {
        if self.direct == 0.0 { 0.0 } else { self.direct * input }
    }

    #[inline]
    fn rate(&self, s: &[f64], input: f64, ds: &mut [f64]) {
        let q = self.den.len();
        if q == 0 {
            return;
        }
        let own = self.states(s);
        let to = &mut ds[self.first..self.first + q];
        to[..q - 1].copy_from_slice(&own[1..]);
        to[q - 1] = (input - dot(&self.den, own)) / self.lead;
    }

    /// Наибольшее усиление звена, не меньше 1: по нему допуск выхода переносится
    /// на вход.
    fn gain(&self) -> f64 {
        let top = |v: &[f64]| v.iter().fold(0.0, |a: f64, x| a.max(x.abs()));
        let out = top(&self.out);
        let ratio = if out == 0.0 { 0.0 } else { out / top(&self.den).max(self.lead.abs()) };
        ratio.max(self.direct.abs()).max(1.0)
    }

    /// То же без нижней границы и не больше 1: во сколько раз звено ослабляет
    /// вход.
    fn damping(&self) -> f64 {
        let top = |v: &[f64]| v.iter().fold(0.0, |a: f64, x| a.max(x.abs()));
        let out = top(&self.out);
        let ratio = if out == 0.0 { 0.0 } else { out / top(&self.den).max(self.lead.abs()) };
        ratio.max(self.direct.abs()).min(1.0)
    }

    /// Наибольший вес состояния в выходе, не меньше 1.
    fn weight(&self) -> f64 {
        self.out.iter().fold(1.0, |a, x| a.max(x.abs()))
    }
}

#[inline]
fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).fold(0.0, |sum, (x, y)| sum + x * y)
}

/// Σ|a·b|.
fn size(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).fold(0.0, |sum, (x, y)| sum + (x * y).abs())
}

/// Значения запаздывающих входов; `None` — запаздывания нет, вход текущий.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Past {
    /// u(t − τ_G): вход G.
    pub(crate) g: Option<f64>,
    /// (y + z)(t − τ_H): вход H.
    pub(crate) h: Option<f64>,
    /// u(t − τ_W): вход W.
    pub(crate) w: Option<f64>,
}

/// Сигналы схемы в одной точке. М-F-005.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wires {
    /// y, f, g, h, u, v, x, z.
    pub(crate) all: [f64; 8],
    /// Вход R.
    pub(crate) into_r: f64,
    /// Вход N.
    pub(crate) xi: f64,
}

/// Номера в [`Wires::all`].
pub(crate) const Y: usize = 0;
const F: usize = 1;
const U: usize = 4;
const Z: usize = 7;

impl Wires {
    pub(crate) fn u(&self) -> f64 {
        self.all[U]
    }

    /// y + z: вход H.
    pub(crate) fn h_input(&self) -> f64 {
        self.all[Y] + self.all[Z]
    }

    /// e = f − y. М-F-017.
    pub(crate) fn error(&self) -> f64 {
        self.all[F] - self.all[Y]
    }
}

/// Схема из четырёх звеньев. Состояния — в порядке G, H, R, W.
#[derive(Clone, Debug)]
pub(crate) struct Net {
    pub(crate) g: Block,
    pub(crate) h: Block,
    pub(crate) r: Block,
    pub(crate) w: Block,
    order: BlockOrder,
    linear: bool,
    /// Наибольший наклон N, не меньше 1.
    slope: f64,
    /// 1 + K при мгновенном G.
    one_plus_k: f64,
    dim: usize,
}

impl Net {
    pub(crate) fn new(model: &ProcessModel) -> Result<Self> {
        let [w, r, h, g] = model.links();
        let [kw, kr, kh, kg] = *model.direct();
        let (h1, r1) = (g.order(), g.order() + h.order());
        let w1 = r1 + r.order();
        Ok(Self {
            g: Block::new(g, kg, 0)?,
            h: Block::new(h, kh, h1)?,
            r: Block::new(r, kr, r1)?,
            w: Block::new(w, kw, w1)?,
            order: model.block_order(),
            linear: model.nonlinearity().is_linear(),
            slope: model.nonlinearity().steepness().max(1.0),
            one_plus_k: (model.loop_gain() + Dd::ONE).to_f64(),
            dim: model.order(),
        })
    }

    /// N — последний блок прямой цепи: её выход и есть u.
    pub(crate) fn ends_with_n(&self) -> bool {
        self.order == BlockOrder::RN
    }

    /// У R нет своих состояний.
    pub(crate) fn has_static_r(&self) -> bool {
        self.r.den.is_empty()
    }

    pub(crate) fn dim(&self) -> usize {
        self.dim
    }

    /// Сигналы при состоянии `s`, воздействиях f, g, v, z и законе N. М-F-005.
    ///
    /// При |K| ≤ η и включённой N мгновенная петля через N не замыкается
    /// (ОМ-F-3): ξ от выхода N не зависит.
    #[inline]
    pub(crate) fn wires(
        &self,
        s: &[f64],
        [f, g, v, z]: [f64; 4],
        past: &Past,
        law: impl FnOnce(f64) -> f64,
    ) -> Wires {
        let y = self.w.output(s) + g;
        let h = self.h.output(s) + self.h.pass(past.h.unwrap_or(y + z));
        let (bg, k) = match past.g {
            Some(u) => (self.g.output(s) + self.g.pass(u), 0.0),
            None => (self.g.output(s), self.g.direct),
        };
        let (br, kr) = (self.r.output(s), self.r.direct);
        let one_plus_k = if past.g.is_some() { 1.0 } else { self.one_plus_k };
        let l = f - h - bg;
        let (xi, x, into_r, u);
        match self.order {
            BlockOrder::RN => {
                if self.linear {
                    u = (br + kr * l + v) / one_plus_k;
                    xi = u;
                } else {
                    xi = br + kr * l + v;
                    u = law(xi);
                }
                into_r = l - k * u;
                x = br + kr * into_r;
            }
            BlockOrder::NR => {
                xi = l - k * (br + kr * v);
                x = if self.linear { xi / one_plus_k } else { law(xi) };
                into_r = x + v;
                u = br + kr * into_r;
            }
        }
        Wires { all: [y, f, g, h, u, v, x, z], into_r, xi }
    }

    /// Правая часть. М-F-004.
    #[inline]
    pub(crate) fn rates(&self, s: &[f64], w: &Wires, past: &Past, ds: &mut [f64]) {
        self.g.rate(s, past.g.unwrap_or(w.u()), ds);
        self.h.rate(s, past.h.unwrap_or(w.h_input()), ds);
        self.r.rate(s, w.into_r, ds);
        self.w.rate(s, past.w.unwrap_or(w.u()), ds);
    }

    /// Сумма модулей слагаемых сигналов u и y + z без воздействий: оценка сверху
    /// по ней — их округление. `slope` — наклон ветви N. М-F-015.
    pub(crate) fn size(&self, s: &[f64], w: &Wires, slope: f64) -> f64 {
        let state = |b: &Block| size(&b.out, b.states(s));
        let signals: f64 = w.all.iter().map(|x| x.abs()).sum();
        let inner = [&self.g, &self.h, &self.r, &self.w].map(state).iter().sum::<f64>() + signals;
        inner * (1.0 + self.r.direct.abs()) * (1.0 + slope.abs())
    }

    /// Во сколько раз прямой проход после N усиливает её выход: в порядке N → R —
    /// через R.
    pub(crate) fn after_law(&self) -> f64 {
        1.0 + self.r.direct.abs()
    }

    /// То же для скоростей сигналов: `ds` и `dw` — производные состояний и
    /// сигналов.
    pub(crate) fn rate_size(
        &self,
        s: &[f64],
        w: &Wires,
        ds: &[f64],
        dw: &Wires,
        slope: f64,
    ) -> f64 {
        // Старшая производная состояния — разность входа и Σ d·s.
        let input: f64 = w.all.iter().map(|x| x.abs()).sum::<f64>() + w.into_r.abs();
        let last = |b: &Block| {
            let weight = b.out.last().map_or(0.0, |c| (c / b.lead).abs());
            weight * (size(&b.den, b.states(s)) + input)
        };
        let own = [&self.g, &self.h, &self.r, &self.w].map(last).iter().sum::<f64>();
        self.size(ds, dw, slope) + own * (1.0 + self.r.direct.abs()) * (1.0 + slope.abs())
    }

    /// Множитель atol каждого состояния. М-F-013.
    ///
    /// Допуск atol задан для сигналов схемы. Состояние звена с усилением 10⁹
    /// само порядка 10⁻⁹, и прежний atol дал бы ошибку y в тысячные доли.
    /// Поэтому допуск состояния делится на его вес в выходе звена и на усиление
    /// остального пути до y, в том числе на наибольший наклон N.
    pub(crate) fn scales(&self) -> Vec<f64> {
        let [_, after_r, after_h] = self.gains();
        let block = |b: &Block, after: f64| {
            let scale = 1.0 / (b.weight() * after);
            // Меньше 10⁻²⁰⁰ допуск уже ничего не значит, а ноль запрещён.
            vec![scale.max(1e-200); b.den.len()]
        };
        [
            block(&self.g, after_h),
            block(&self.h, after_h),
            block(&self.r, after_r),
            block(&self.w, 1.0),
        ]
        .concat()
    }

    /// Усиление пути до y: от u, от выхода R и от входа прямой цепи.
    fn gains(&self) -> [f64; 3] {
        let after_u = self.w.gain();
        let all = after_u * self.slope * self.r.gain();
        match self.order {
            BlockOrder::RN => [after_u, after_u * self.slope, all],
            BlockOrder::NR => [after_u, after_u, all],
        }
    }

    /// С каким весом воздействия f, g, v, z входят в y: f и g — прямо, v — через W,
    /// z — через H. Больше единицы веса нет: усиление растит и сам y. М-F-010.
    pub(crate) fn input_weights(&self) -> [f64; 4] {
        [1.0, 1.0, self.w.damping(), self.h.damping()]
    }

    /// Множители сигналов истории u и y + z — степени двойки: допуск записи
    /// переносится на y так же, как у состояний. М-F-010.
    pub(crate) fn history_scales(&self) -> [f64; 2] {
        let [after_u, _, after_h] = self.gains();
        [after_u.max(self.g.gain() * after_h), self.h.gain() * after_h]
            .map(|x| ldexp(1.0, exponent(x).unwrap_or(0).clamp(0, 400)))
    }
}

/// Место под правую часть без выделения памяти.
pub(crate) const NO_RATES: [f64; MAX_ORDER] = [0.0; MAX_ORDER];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheme::Position::{G, H, InF, R, W};
    use crate::testing::process;
    use tay4_core::Poly;

    #[test]
    fn m_f_004_one_link() {
        // (4p + 5)/(2p + 3), s = 2, вход 7: K = 2, B = −2, выход 12, ṡ = 0,5
        let poly = |c: &[f64]| Poly::new(c.iter().map(|&x| x.into()).collect()).unwrap();
        let tf = Tf::new(&poly(&[4.0, 5.0]), &poly(&[2.0, 3.0]), 0.0).unwrap();
        let b = Block::new(&tf, tf.direct().unwrap(), 1).unwrap();
        let s = [9.0, 2.0, 9.0];
        assert_eq!((b.direct, b.output(&s), b.output(&s) + b.pass(7.0)), (2.0, -2.0, 12.0));
        let mut ds = [0.0; 3];
        b.rate(&s, 7.0, &mut ds);
        assert_eq!(ds, [0.0, 0.5, 0.0]);
        // Порядок состояний — от координаты к производным: 3/(p² + 5p + 7)
        let tf = Tf::new(&poly(&[3.0]), &poly(&[1.0, 5.0, 7.0]), 0.0).unwrap();
        let b = Block::new(&tf, Dd::ZERO, 0).unwrap();
        let mut ds = [0.0; 2];
        b.rate(&[2.0, 1.0], 20.0, &mut ds);
        assert_eq!((b.output(&[2.0, 1.0]), ds), (6.0, [1.0, 1.0]));
        // Лишнего чтения истории нет: K = 0 — вход не нужен
        assert_eq!(b.pass(f64::NAN), 0.0);
    }

    #[test]
    fn m_f_013_scales_follow_the_gain() {
        // Усиление W — 10⁶ при den = [1, 1]; R = 10; у H своё состояние
        let m = process(&[
            (W, 3, &["1000000", "1"]),
            (R, 21, &["10/(p+1)"]),
            (H, 21, &["1/(p+1)"]),
            (InF, 1, &["1"]),
        ]);
        let net = Net::new(&m.unwrap()).unwrap();
        let near = |a: &[f64], b: &[f64]| {
            assert_eq!(a.len(), b.len());
            a.iter().zip(b).for_each(|(a, b)| assert!((a / b - 1.0).abs() < 1e-12, "{a:e} {b:e}"));
        };
        near(&net.scales(), &[1e-7, 1e-7, 1e-6]);
        // u — вход W: 10⁶ → 2¹⁹ (или больше, если велик G); y + z — ещё и через R
        assert_eq!(net.history_scales(), [ldexp(1.0, 23), ldexp(1.0, 23)]);
        // Обычные усиления не больше 1 допуска не меняют
        let m = process(&[(W, 3, &["0.5", "1"]), (G, 1, &["0.1"])]).unwrap();
        let net = Net::new(&m).unwrap();
        assert_eq!((net.scales(), net.history_scales()), (vec![1.0], [1.0, 1.0]));
    }

    #[test]
    fn sizes_cover_the_signals() {
        let m = process(&[(W, 3, &["2", "1"]), (R, 1, &["3"]), (InF, 1, &["1"])]).unwrap();
        let net = Net::new(&m).unwrap();
        let w = net.wires(&[5.0], [1.0, 0.0, 0.0, 0.0], &Past::default(), |x| x);
        // y = 10, e = −9, u = −27
        assert_eq!((w.all[Y], w.error(), w.u(), w.h_input()), (10.0, -9.0, -27.0, 10.0));
        // Состояние 2·5, сигналы 10 + 1 + 10 + 27 + 27; множитель 1 + K_R
        assert_eq!(net.size(&[5.0], &w, 0.0), 4.0 * (10.0 + 75.0));
        let mut ds = [0.0];
        net.rates(&[5.0], &w, &Past::default(), &mut ds);
        assert_eq!(ds, [-32.0]);
        let dw = net.wires(&ds, [0.0; 4], &Past::default(), |x| x);
        // ẏ = −64, u̇ = 192: 2·32 + 512; ṡ — разность: 2·(5 + 75 + 9)
        let rate = 4.0 * 2.0 * (64.0 + 512.0) + 4.0 * 2.0 * 178.0;
        assert_eq!(net.rate_size(&[5.0], &w, &ds, &dw, 1.0), rate);
    }
}
