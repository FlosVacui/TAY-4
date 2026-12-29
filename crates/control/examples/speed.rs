//! Скорость на эталонных случаях ЭС-1…ЭС-3 (NFR-PRF-001; SRS, раздел 5).
//!
//!     cargo run --release -p tay4-control --features parallel --example speed [-- speed.json]
//!
//! Случаи, нормы и хеши ответов — `fixtures/speed.json`. Время — от варианта до готовых
//! чисел: прогрев и 20 прогонов. После каждого прогона идёт эталонная работа — счёт
//! постоянного объёма. На медленной машине дольше и случай, и она; у медленного кода
//! растёт отношение. Каждый ответ сверяется хешем: другие числа — код 1.
//!
//! Норму проверяет `tools/ci/speed.py`: здесь только замер.
#![allow(
    clippy::unwrap_used,
    clippy::print_stdout,
    clippy::disallowed_types,
    clippy::disallowed_methods
)]

#[path = "support/case.rs"]
mod case;

use std::hint::black_box;
use std::thread::available_parallelism;
use std::time::Instant;

use rayon::ThreadPool;
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use tay4_control::{
    BlockOrder, Channel, CharacteristicFamily, Grid, LetterValues, LinearModel, Mode, Opening,
    Process, ProcessModel, Quantity, Scalar, Settings, Variant,
};
use tay4_core::freq::{Phase, bode};
use tay4_core::math::exp10;
use tay4_core::ode::{Event, Sink, Trajectory};
use tay4_core::pade::PadeOrder;
use tay4_core::roots::find;
use tay4_core::roots::locus::locus;

const RUNS: usize = 20;

/// Эталонная работа: 16 точек поворачиваются на один и тот же угол. Кода расчётов в
/// ней нет, поэтому его правки её не меняют. Объём не трогать: отношения перестанут
/// сравниваться с прежними.
fn reference() {
    let mut points = black_box([[1.0_f64, 0.0]; 16]);
    for _ in 0..1_000_000 {
        for [x, y] in &mut points {
            (*x, *y) = (0.8 * *x - 0.6 * *y, 0.6 * *x + 0.8 * *y);
        }
    }
    black_box(points);
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1e3
}

fn sha(numbers: impl IntoIterator<Item = f64>) -> String {
    let bytes: Vec<u8> = numbers.into_iter().flat_map(|x| x.to_bits().to_le_bytes()).collect();
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn count(x: &Json) -> usize {
    usize::try_from(x.as_u64().unwrap()).unwrap()
}

/// Траектория и миг, когда готов её последний узел: дальше идёт проверка.
struct Curve {
    out: Trajectory,
    left: usize,
    ready: Option<Instant>,
}

impl Sink for Curve {
    fn begin(&mut self, nodes: usize, width: usize) -> tay4_core::Result<()> {
        self.left = nodes;
        self.out.begin(nodes, width)
    }
    fn node(&mut self, t: f64, row: &[f64]) -> tay4_core::Result<()> {
        self.out.node(t, row)?;
        self.left -= 1;
        if self.left == 0 {
            self.ready = Some(Instant::now());
        }
        Ok(())
    }
    fn event(&mut self, event: Event) -> tay4_core::Result<()> {
        self.out.event(event)
    }
}

/// ЭС-1: время до кривой, время проверки и хеш.
fn process(v: &Variant, c: &Json, settings: &Settings) -> ([f64; 2], String) {
    let start = Instant::now();
    let model = ProcessModel::build(v, &LetterValues::default(), BlockOrder::RN).unwrap();
    let to = case::exact(c["to"].as_str().unwrap());
    let grid = Grid::new(&case::exact("0"), &to, count(&c["steps"])).unwrap();
    let mut process = Process::new(&model, &grid, settings).unwrap();
    let mut curve = Curve { out: Trajectory::new(), left: 0, ready: None };
    process.run(&(), &mut curve).unwrap();
    let all = ms(start);
    let own = (curve.ready.unwrap() - start).as_secs_f64() * 1e3;
    let out = &curve.out;
    let rows = (0..out.times().len()).flat_map(|k| out.row(k).unwrap()).copied();
    let events = out.events.iter().map(|e| e.t);
    // Что нашла проверка: у ЭС-1 — ничего
    let doubt = process.sensitivity().map(|s| s.from);
    ([own, all - own], sha(out.times().iter().copied().chain(rows).chain(events).chain(doubt)))
}

/// ЭС-2: уровень и фаза.
fn frequency(v: &Variant, c: &Json) -> ([f64; 1], String) {
    let n = count(&c["points"]);
    let [from, to] = [0, 1].map(|i| c["decades"][i].as_f64().unwrap());
    let grid: Vec<f64> =
        (0..n).map(|i| exp10(from + (to - from) * i as f64 / (n - 1) as f64)).collect();
    let start = Instant::now();
    let model = LinearModel::build(v, &LetterValues::default(), PadeOrder::P4).unwrap();
    let channel = model.frequency(Channel::Open(Opening::H)).unwrap();
    let phase = Phase::track(&channel, grid[n - 1], &()).unwrap();
    let curve = bode(&phase, &grid, &()).unwrap();
    let time = ms(start);
    let numbers = curve.points.iter().flat_map(|p| [p.level.unwrap(), p.phase.degrees.unwrap()]);
    ([time], sha(numbers))
}

/// ЭС-3: сборка системы и корни в каждом узле.
fn roots(v: &Variant, c: &Json) -> ([f64; 1], String) {
    let per_unit = c["per_unit"].as_f64().unwrap();
    let values: Vec<f64> = (0..count(&c["points"])).map(|k| k as f64 / per_unit).collect();
    let start = Instant::now();
    let family = CharacteristicFamily::new(v, PadeOrder::P4);
    let system = |a: f64| {
        let a = Scalar::try_from(a).unwrap();
        family.at(&LetterValues { a, ..LetterValues::default() })
    };
    let found =
        locus(&values, |a| Ok::<_, tay4_core::Error>(system(a).unwrap()), find, &()).unwrap();
    let time = ms(start);
    assert!(found.converged());
    ([time], sha(found.points().flat_map(|(_, _, r)| [r.z.re, r.z.im])))
}

fn median(mut t: Vec<f64>) -> f64 {
    t.sort_by(f64::total_cmp);
    f64::midpoint(t[(t.len() - 1) / 2], t[t.len() / 2])
}

struct Bench {
    fixture: Json,
    rows: Vec<Json>,
    wrong: Vec<String>,
}

impl Bench {
    /// Прогрев и прогоны вперемежку с эталонной работой в стольких же потоках.
    fn measure<const N: usize>(
        &mut self,
        ids: [&str; N],
        [case, hash]: [&str; 2],
        pool: &ThreadPool,
        run: impl Fn() -> ([f64; N], String) + Sync,
    ) {
        let expected = self.fixture[case][hash].as_str().unwrap();
        let mut times = [const { Vec::new() }; N];
        let mut work = Vec::new();
        for k in 0..=RUNS {
            let (t, found) = pool.install(&run);
            let start = Instant::now();
            pool.broadcast(|_| reference());
            let r = ms(start);
            let note = format!("{case}.{hash}: {found}");
            if found != expected && !self.wrong.contains(&note) {
                self.wrong.push(note);
            }
            if k > 0 {
                times.iter_mut().zip(t).for_each(|(all, t)| all.push(t));
                work.push(r);
            }
        }
        for (id, times) in ids.into_iter().zip(times) {
            self.row(id, &times, &work, pool.current_num_threads());
        }
    }

    fn row(&mut self, id: &str, times: &[f64], work: &[f64], threads: usize) {
        let rows = self.fixture["rows"].as_array().unwrap();
        let mut row = rows.iter().find(|r| r["id"] == id).unwrap().clone();
        let least = |t: &[f64]| t.iter().copied().fold(f64::INFINITY, f64::min);
        let most = times.iter().copied().fold(0.0, f64::max);
        let ratio = median(times.iter().zip(work).map(|(t, w)| t / w).collect());
        let numbers = json!({
            "threads": threads,
            "median_ms": median(times.to_vec()), "min_ms": least(times), "max_ms": most,
            "reference_ms": median(work.to_vec()), "reference_min_ms": least(work),
            "ratio": ratio, "times_ms": times, "reference_times_ms": work,
        });
        row.as_object_mut().unwrap().extend(numbers.as_object().unwrap().clone());
        println!(
            "{:<40} {threads:>7} {:>9.2} {:>8.2} {:>8.2} {:>10.2} {ratio:>10.2} {:>10.2}",
            row["name"].as_str().unwrap(),
            median(times.to_vec()),
            least(times),
            most,
            median(work.to_vec()),
            least(times) / least(work),
        );
        self.rows.push(row);
    }
}

fn main() -> Result<(), String> {
    if !cfg!(feature = "parallel") {
        return Err("нужен признак сборки: --features parallel".into());
    }
    let text = include_str!("../../../fixtures/speed.json");
    let fixture: Json = serde_json::from_str(text).unwrap();
    let [es1, es2, es3] = ["es1", "es2", "es3"].map(|id| fixture[id].clone());
    let [v1, v2, v3] = [&es1, &es2, &es3].map(case::variant);
    let mut bench = Bench { fixture, rows: Vec::new(), wrong: Vec::new() };

    let cores = available_parallelism().map_or(1, usize::from);
    let pool = |n| rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap();
    // Как у быстрой очереди программы: crates/node/src/pools.rs
    let (one, fast) = (pool(1), pool(cores.saturating_sub(1).clamp(1, 4)));

    println!(
        "{:<40} {:>7} {:>9} {:>8} {:>8} {:>10} {:>10} {:>10}",
        "мс, 20 прогонов", "потоков", "медиана", "мин", "макс", "эталонная", "отношение", "по мин"
    );
    let main = Settings { outputs: vec![Quantity::Y, Quantity::U], ..Settings::default() };
    let window = Settings { integrals: true, dense: true, ..main.clone() };
    let compat = Settings { mode: Mode::Compat11, ..main.clone() };
    bench.measure(["es1", "es1_check"], ["es1", "sha256"], &one, || process(&v1, &es1, &main));
    for (id, hash, settings) in
        [("es1_window", "sha256_window", window), ("es1_rk4", "sha256_rk4", compat)]
    {
        bench.measure([id], ["es1", hash], &one, || {
            let ([curve, _], found) = process(&v1, &es1, &settings);
            ([curve], found)
        });
    }
    bench.measure(["es2"], ["es2", "sha256"], &one, || frequency(&v2, &es2));
    bench.measure(["es3"], ["es3", "sha256"], &fast, || roots(&v3, &es3));
    bench.measure(["es3_one"], ["es3", "sha256"], &one, || roots(&v3, &es3));

    if !bench.wrong.is_empty() {
        let found = bench.wrong.join("; ");
        return Err(format!(
            "ответ не тот, что в fixtures/speed.json. Счёт меняли намеренно — впишите: {found}"
        ));
    }
    if let Some(path) = std::env::args().nth(1) {
        let cpu = std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_default();
        let report = json!({
            "schema": "tau4-speed/1", "os": std::env::consts::OS, "cpu": cpu, "cores": cores,
            "runs": RUNS, "rows": bench.rows,
        });
        std::fs::write(path, format!("{report:#}\n")).unwrap();
    }
    Ok(())
}
