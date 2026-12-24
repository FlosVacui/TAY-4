//! Хеши модели CONTROL: одинаковые биты на трёх ОС и в WASM (NFR-ACC-002).
//!
//! Печатает SHA-256 групп в том же виде, что `hashes` ядра. Имена групп
//! начинаются с `control-`: вывод дописывается к хешам ядра и сравнивается
//! вместе с ними (`crates/core/scripts/compare_hashes.py`).
#![allow(clippy::unwrap_used, clippy::print_stdout)]

use sha2::{Digest, Sha256};
use tay4_control::minimum::{self as search, Report};
use tay4_control::quality::{FrequencyMark, FrequencyPlot, frequency_mark, steady_state};
use tay4_control::{
    BlockOrder, CalcParams, Channel, Formula, Grid, HarmonicModel, LetterValues, LinearModel, Mode,
    NumberText, Position, Process, ProcessModel, Quantity, Settings, Side, Value, Variant, files,
    link, step_by_roots,
};
use tay4_core::freq::{
    Field, Phase, PointCode, Range, bandwidth, bode, bode_grid, frequency_table, magnitude,
    margins, nyquist, peak,
};
use tay4_core::harmonic;
use tay4_core::nonlin::Nonlinearity;
use tay4_core::ode::{Options, Trajectory};
use tay4_core::pade::PadeOrder;
use tay4_core::{Bounded, Dd};

/// `SplitMix64`.
struct Rng(u64);

impl Rng {
    fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.bits() % n
    }

    /// Число с тремя знаками после точки из [lo; hi).
    fn number(&mut self, lo: i32, hi: i32) -> f64 {
        let span = u64::try_from((hi - lo) * 1000).unwrap();
        (i64::from(lo) * 1000 + self.below(span).cast_signed()) as f64 / 1000.0
    }

    fn value(&mut self, lo: i32, hi: i32) -> Value {
        Value::parse(&self.number(lo, hi).to_string()).unwrap()
    }
}

#[derive(Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn f(&mut self, x: f64) {
        self.0.extend(x.to_bits().to_le_bytes());
    }
    fn dd(&mut self, x: Dd) {
        self.f(x.hi());
        self.f(x.lo());
    }
    fn text(&mut self, s: &str) {
        self.0.extend(s.as_bytes());
        self.0.push(0);
    }
    fn bounded(&mut self, b: &Bounded) {
        b.poly().coeffs().iter().for_each(|&x| self.dd(x));
        b.majorant().iter().for_each(|&x| self.f(x));
    }
}

fn random_variant(r: &mut Rng) -> Variant {
    let mut v = Variant::default();
    for p in Position::LINKS {
        let kind = 1 + r.below(20) as u8;
        v.select(p, kind).unwrap();
        for i in 0..p.param_count(kind).unwrap() {
            v.set_param(p, kind, i, r.value(0, 3)).unwrap();
        }
    }
    // W чаще всего должно быть строго правильным, а R — без запаздывания
    let kind = [3, 4, 5, 8, 9, 13, 15, 16][r.below(8) as usize];
    v.select(Position::W, kind).unwrap();
    for i in 0..Position::W.param_count(kind).unwrap() {
        v.set_param(Position::W, kind, i, r.value(0, 3)).unwrap();
    }
    let kind = [1, 2, 3, 6, 7, 10, 14, 17, 18, 19][r.below(10) as usize];
    v.select(Position::R, kind).unwrap();
    for i in 0..Position::R.param_count(kind).unwrap() {
        v.set_param(Position::R, kind, i, r.value(0, 3)).unwrap();
    }
    v
}

fn systems(o: &mut Bytes) {
    let mut r = Rng(1);
    let letters = LetterValues::default();
    for i in 0..3000 {
        let v = random_variant(&mut r);
        for p in Position::LINKS {
            match link::view(&v, p, &letters) {
                Ok(x) => o.f(x.map_or(-1.0, |x| x.tf.delay())),
                Err(e) => o.text(&format!("{e:?}")),
            }
        }
        match LinearModel::build(&v, &letters, PadeOrder::ALL[i % 5]) {
            Err(e) => o.text(&format!("{e:?}")),
            Ok(m) => {
                m.parts().into_iter().for_each(|p| o.bounded(p));
                o.bounded(m.characteristic());
                for resp in [m.response(), m.response_pade()] {
                    for omega in [0.01, 0.3, 1.7, 44.0] {
                        let t = resp.at(omega).unwrap();
                        for c in Channel::ALL {
                            let z = t.channel(c).unwrap().value().unwrap();
                            o.f(z.map_or(0.0, |z| z.log10_abs()));
                            o.f(z.map_or(0.0, |z| z.arg()));
                        }
                    }
                }
            }
        }
    }
}

/// Величина точки или причина её отсутствия.
fn quantity(o: &mut Bytes, x: Result<f64, PointCode>) {
    match x {
        Ok(x) => o.f(x),
        Err(e) => o.text(&format!("{e:?}")),
    }
}

/// Кривые, фаза, таблица, запасы и показатели АЧХ. Группа считается и с
/// признаком `parallel`: биты обязаны совпасть.
fn frequency(o: &mut Bytes) {
    let mut r = Rng(5);
    let letters = LetterValues::default();
    let grid: Vec<f64> = bode_grid(2).unwrap().into_iter().step_by(5).collect();
    let field = Field { x: (-3.0, 2.0), y: (-2.0, 3.0), pixel: (0.01, 0.01) };
    for i in 0..120 {
        let v = random_variant(&mut r);
        let Ok(m) = LinearModel::build(&v, &letters, PadeOrder::ALL[i % 5]) else { continue };
        for (c, pade) in Channel::ALL.into_iter().zip([false, true, false]) {
            let built = if pade { m.frequency_pade(c) } else { m.frequency(c) };
            let Ok(ch) = built else { continue };
            let f = Phase::track(&ch, 1e2, &()).unwrap();
            for q in bode(&f, &grid, &()).unwrap().points {
                quantity(o, q.level);
                quantity(o, q.phase.degrees);
            }
            for q in magnitude(&ch, &grid, &()).unwrap().points {
                quantity(o, q.value);
            }
            if i % 8 == 0 {
                let axis = f.axis_points();
                for q in
                    nyquist(&ch, i % 16 == 8, 0.1, &field, &[0.5, 2.0], &axis, &()).unwrap().points
                {
                    o.f(q.omega);
                    quantity(o, q.at.map(|z| z.re));
                    quantity(o, q.at.map(|z| z.im));
                }
            }
            // числа в Debug печатаются без потерь
            o.text(&format!("{:?}", frequency_table(&f, Range::TABLE, &()).unwrap()));
            o.text(&format!("{:?}", margins(&f, Range::TABLE, &()).unwrap()));
            o.text(&format!("{:?}", peak(&ch, 1e2, &())));
            o.text(&format!("{:?}", bandwidth(&ch, 1e2, &())));
        }
    }
}

fn formulas(o: &mut Bytes) {
    let mut r = Rng(2);
    for _ in 0..3000 {
        let mut n = || r.number(0, 5);
        let text = format!(
            "{}*({}p+{})^3/((p^2+{}p+{})*({}p+1)^2)*exp(-{}p)+{}/p*exp(-{}p)",
            n(),
            n(),
            n(),
            n(),
            n(),
            n(),
            1.5,
            n(),
            1.5
        );
        let zero = NumberText::default().number();
        match Formula::parse(&text).and_then(|f| f.eval(zero, zero)) {
            Ok(v) => {
                v.num.coeffs().iter().chain(v.den.coeffs()).for_each(|&x| o.dd(x));
                o.f(v.tau);
            }
            Err(e) => o.text(&format!("{e:?}")),
        }
    }
}

fn nonlinearities(o: &mut Bytes) {
    let mut r = Rng(3);
    for i in 0..4000 {
        let mut p = [0.0; 20];
        p.iter_mut().for_each(|x| *x = r.number(-1, 5));
        let Ok(n) = Nonlinearity::new(1 + (i % 12) as u8, p) else { continue };
        let mut m = n.initial_memory();
        for _ in 0..50 {
            let x = r.number(-6, 6);
            let y = n.output(x, &m);
            o.f(y);
            o.f(n.output_sampled(x, &m));
            n.thresholds(x, &m).into_iter().flatten().for_each(|t| o.f(t));
            m = n.remember(x, y, &m);
        }
    }
}

fn signals(o: &mut Bytes) {
    let mut r = Rng(4);
    let mut v = Variant::default();
    v.select(Position::W, 13).unwrap();
    for i in 0..1200 {
        for p in Position::SIGNALS {
            let kind = 1 + r.below(10) as u8;
            v.select(p, kind).unwrap();
            for k in 0..p.param_count(kind).unwrap() {
                v.set_param(p, kind, k, r.value(0, 3)).unwrap();
            }
        }
        v.random_seed = Some(i);
        match ProcessModel::build(&v, &LetterValues::default(), BlockOrder::RN) {
            Err(e) => o.text(&format!("{e:?}")),
            Ok(m) => {
                let mut s = m.signals();
                for k in 0..60 {
                    let t = f64::from(k) * 0.1;
                    for p in Position::SIGNALS {
                        o.f(s.value(p, t, Side::Left).unwrap());
                        o.f(s.value(p, t, Side::Right).unwrap());
                        o.f(s.next_edge(p, t).unwrap().map_or(-1.0, |e| e.time));
                    }
                }
            }
        }
    }
}

/// Точный предел выхода и отметки на частотных графиках.
fn quality(o: &mut Bytes) {
    let mut r = Rng(5);
    for i in 0..1500 {
        let mut v = random_variant(&mut r);
        for p in Position::SIGNALS {
            v.select(p, 1).unwrap();
            v.set_param(p, 1, 0, r.value(-3, 3)).unwrap();
        }
        let pade = PadeOrder::ALL[i % 5];
        match ProcessModel::build(&v, &LetterValues::default(), BlockOrder::RN) {
            Err(e) => o.text(&format!("{e:?}")),
            Ok(m) => match steady_state(&m, pade, 10.0, &()) {
                Err(e) => o.text(e.code()),
                Ok(s) => {
                    for x in [s.output, s.reference, s.error] {
                        match x {
                            Ok(x) => o.f(x),
                            Err(e) => o.text(&format!("{e:?}")),
                        }
                    }
                }
            },
        }
        let Ok(m) = LinearModel::build(&v, &LetterValues::default(), pade) else { continue };
        let response = m.response();
        for plot in [FrequencyPlot::Bode(Channel::Closed), FrequencyPlot::Magnitude] {
            let omega = r.number(0, 9) + 0.01;
            match frequency_mark(&response, plot, FrequencyMark::Resonance, omega) {
                Ok(Ok(p)) => {
                    o.f(p.x);
                    o.f(p.y);
                }
                other => o.text(&format!("{other:?}")),
            }
        }
    }
}

/// Файлы варианта: байты записи в трёх форматах, отказы и места.
fn variant_files(o: &mut Bytes) {
    let mut r = Rng(5);
    for i in 0..1500 {
        let mut v = random_variant(&mut r);
        v.random_seed = (i % 3 != 0).then_some(i);
        v.set_order([None, Some(BlockOrder::RN), Some(BlockOrder::NR)][r.below(3) as usize]);
        v.set_title(["", "Реле \"1\"", "\u{85}😀"][r.below(3) as usize]).unwrap();
        let mut data = files::to_v3(&v).unwrap();
        o.0.extend(&data);
        o.0.extend(files::to_control2(&v).data);
        match files::to_vrt(&v) {
            Ok(e) => o.0.extend(e.data),
            Err(why) => o.text(&format!("{why:?}")),
        }
        let at = r.below(data.len() as u64) as usize;
        data[at] = b"\"{}[],:0a\\"[r.below(10) as usize];
        o.text(&format!("{:?}", files::read(&data, "x.json").map(|l| l.warnings)));
    }
}

/// Оба режима процесса на случайных схемах: узлы, события, интегралы, отказы.
fn processes(o: &mut Bytes) {
    let mut r = Rng(5);
    let end = NumberText::parse("2").unwrap().number().exact();
    let zero = NumberText::default().number().exact();
    let grid = Grid::new(&zero, &end, 50).unwrap();
    for i in 0..400_u32 {
        let mut v = random_variant(&mut r);
        v.select(Position::H, [1, 3, 20][r.below(3) as usize]).unwrap();
        v.select(Position::G, [1, 3, 20][r.below(3) as usize]).unwrap();
        for p in [Position::N].into_iter().chain(Position::SIGNALS) {
            let kind = if p == Position::N { 1 + (i % 12) as u8 } else { 1 + r.below(10) as u8 };
            v.select(p, kind).unwrap();
            let count = p.param_count(kind).unwrap();
            // Таблица типа 12: абсциссы возрастают
            let mut sum = -3.0;
            for k in 0..count {
                sum += r.number(0, 1);
                let x = if kind == 12 && k % 2 == 0 { sum } else { r.number(0, 2) };
                v.set_param(p, kind, k, Value::parse(&format!("{x:.3}")).unwrap()).unwrap();
            }
        }
        v.random_seed = Some(i);
        let model = match ProcessModel::build(&v, &LetterValues::default(), BlockOrder::RN) {
            Err(e) => {
                o.text(&format!("{e:?}"));
                continue;
            }
            Ok(m) => m,
        };
        for mode in [Mode::Main, Mode::Compat11] {
            let settings = Settings {
                mode,
                outputs: vec![Quantity::Y, Quantity::U, Quantity::Rate],
                integrals: true,
                options: Options { max_steps: 3000, ..Options::default() },
                ..Settings::default()
            };
            let mut out = Trajectory::new();
            let process = Process::new(&model, &grid, &settings);
            let end = process.and_then(|mut p| {
                p.run(&(), &mut out)?;
                p.integrals()
            });
            match end {
                Ok(i) => i.into_iter().for_each(|(a, b)| [a, b].iter().for_each(|&x| o.f(x))),
                Err(e) => o.text(&format!("{e:?}")),
            }
            (0..3).for_each(|j| out.column(j).for_each(|x| o.f(x)));
            for e in &out.events {
                o.f(e.t);
                e.left.iter().chain(&e.right).for_each(|&x| o.f(x));
            }
        }
    }
}

/// Поиск минимума: сетка 3 × 2 по случайному параметру R и усилению W, оба режима.
fn minimum(o: &mut Bytes) {
    let mut r = Rng(8);
    let text = |t: &str| NumberText::parse(t).unwrap();
    let range = |from, to, step| search::Range { from: text(from), to: text(to), step: text(step) };
    let (a, b) = (range("0.3", "1.5", "0.6"), range("0.5", "1.2", "0.7"));
    for i in 0..150_u32 {
        let mut v = random_variant(&mut r);
        let letter = |t| Value::parse(t).unwrap();
        let kind = v.selected(Position::R).kind();
        let last = Position::R.param_count(kind).unwrap() as u64;
        v.set_param(Position::R, kind, r.below(last) as usize, letter("A")).unwrap();
        v.set_param(Position::W, v.selected(Position::W).kind(), 0, letter("B")).unwrap();
        v.select(Position::InF, 1).unwrap();
        v.set_param(Position::InF, 1, 0, letter("1")).unwrap();
        if i % 3 == 0 {
            v.select(Position::N, 3).unwrap();
            v.set_param(Position::N, 3, 0, letter("1")).unwrap();
            v.set_param(Position::N, 3, 1, letter("0.2")).unwrap();
        }
        let mut params = CalcParams::default();
        params.set_step("0.1");
        for mode in [Mode::Main, Mode::Compat11] {
            params.set_mode(mode);
            let request = search::Request {
                variant: &v,
                params: &params,
                order: BlockOrder::RN,
                a: &a,
                b: &b,
                settling: &text(if i % 2 == 0 { "7" } else { "" }),
                curves: false,
                limits: search::Limits { max_steps: 20_000, ..search::Limits::default() },
            };
            match search::Search::new(&request) {
                Err(e) => o.text(&format!("{e:?}")),
                Ok(mut run) => {
                    run.run(&(), &());
                    let report = run.report();
                    for best in report.best.iter().flatten() {
                        let all = best.scores.values.iter().chain(&best.scores.errors);
                        all.chain(&best.letters).for_each(|&x| o.f(x));
                    }
                    let Report { count, skipped, failure, last_done, horizons, slowest, .. } =
                        &report;
                    o.text(&format!(
                        "{count} {skipped:?} {failure:?} {last_done:?} {horizons:?} {slowest:?}"
                    ));
                }
            }
        }
    }
}

/// Исследования окна «Анализ»: автоколебания схемы и характеристики по корням.
fn analysis(o: &mut Bytes) {
    let mut r = Rng(6);
    let pade = PadeOrder::P4;
    for i in 0..120 {
        let mut v = random_variant(&mut r);
        let letters = LetterValues::from(&v.letters);
        match step_by_roots(&v, &letters, pade, &()) {
            Err(e) => o.text(&format!("{e:?}")),
            Ok(x) => (0..40).for_each(|k| {
                if let Ok(h) = x.step(f64::from(k) * 0.1) {
                    o.f(h.value);
                    o.f(h.error);
                }
            }),
        }
        v.select(Position::N, 2 + (i % 11) as u8).unwrap();
        for k in 0..3 {
            v.set_param(Position::N, 2 + (i % 11) as u8, k, r.value(0, 3)).ok();
        }
        match HarmonicModel::build(&v, &letters, Mode::Main, pade) {
            Err(e) => o.text(&format!("{e:?}")),
            Ok(m) => {
                let ch = m.channel();
                let c = harmonic::cycles(ch, m.describing(), 20.0, &()).unwrap();
                o.text(&format!("{c:?}"));
            }
        }
    }
}

fn hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// Имя группы и заполнение её байтов.
type Group = (&'static str, fn(&mut Bytes));

/// Таблицы без окна: строки CSV, `Control.tab`, показатели.
fn table_texts(o: &mut Bytes) {
    use tay4_control::tables::{self, Csv, CsvFormat, Nodes, RootsOf, Session, Setup, StepPlan};
    let mut r = Rng(9);
    let nodes = Nodes::new(0.013, 77.0, 60).unwrap();
    let plan = StepPlan { to: None, intervals: 100 };
    for i in 0..150 {
        let v = random_variant(&mut r);
        let setup = Setup { pade: PadeOrder::ALL[i % 5], ..Setup::default() };
        let s = match Session::build(&v, setup) {
            Ok(s) => s,
            Err(e) => {
                o.text(&format!("{e:?}"));
                continue;
            }
        };
        let mut csv = Csv::new(CsvFormat::COMMAND_LINE, &["x"]);
        for row in s.bode(&nodes, &()).into_iter().flatten() {
            csv.numbers([Some(row.lg), Some(row.omega), row.level, row.phase]);
            csv.text(row.note.map_or("", tables::PointNote::code));
            csv.end_row();
        }
        for row in s.magnitude(&nodes, &()).into_iter().flatten() {
            csv.numbers([Some(row.omega), row.value]);
            csv.end_row();
        }
        if let Ok(step) = s.step(&plan, &()) {
            for k in 0..step.t.len() {
                csv.numbers([step.t[k], step.y[k], step.rate[k]].map(Some));
                csv.end_row();
            }
        }
        o.text(&csv.finish());
        for of in [RootsOf::Closed, RootsOf::Open] {
            match tables::layout::roots(&s, of, 6, &()) {
                Ok(lines) => o.0.extend(tables::block("", &lines, tables::Encoding::Dos).unwrap()),
                Err(e) => o.text(&format!("{e:?}")),
            }
        }
        o.text(&format!("{:?}", tables::layout::frequencies(&s, &())));
    }
    // Строки поиска минимума, в том числе с буквой без диапазона
    let text = |t: &str| NumberText::parse(t).unwrap();
    let a = search::Range { from: text("0.3"), to: text("1.5"), step: text("0.4") };
    for i in 0..40 {
        let mut v = random_variant(&mut r);
        v.select(Position::InF, 1).unwrap();
        v.set_param(Position::InF, 1, 0, Value::parse("1").unwrap()).unwrap();
        v.select(Position::R, 6).unwrap();
        for (k, t) in ["A", "B"].into_iter().enumerate() {
            v.set_param(Position::R, 6, k, Value::parse(t).unwrap()).unwrap();
        }
        v.letters.set(tay4_control::Letter::B, text("0.7"));
        let fields = tables::Fields {
            a: Some(a.clone()),
            settling: text(if i % 2 == 0 { "3" } else { "" }),
            ..tables::Fields::default()
        };
        let letters = LetterValues::from(&v.letters);
        match tables::Minimum::new(&v, &letters, Setup::default(), &fields) {
            Err(e) => o.text(&format!("{e:?}")),
            Ok(mut m) => {
                m.run(&(), &());
                for row in m.rows() {
                    o.text(row.code());
                    row.letters.iter().flatten().for_each(|&x| o.f(x));
                    row.scores().iter().flat_map(|s| s.values).for_each(|x| o.f(x));
                }
            }
        }
    }
}

fn main() {
    let groups: &[Group] = &[
        ("control-systems", systems),
        ("control-freq", frequency),
        ("control-formula", formulas),
        ("control-nonlin", nonlinearities),
        ("control-signals", signals),
        ("control-quality", quality),
        ("control-files", variant_files),
        ("control-process", processes),
        ("control-tables", table_texts),
        ("control-minimum", minimum),
        ("control-analysis", analysis),
    ];
    for &(name, fill) in groups {
        let mut out = Bytes::default();
        fill(&mut out);
        println!("{name:<16} {} {}", hex(&out.0), out.0.len());
    }
}
