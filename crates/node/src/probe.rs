//! Проверочные задачи: идут тем же путём, что настоящие, и нужны тестам
//! живучести. В поставке их нет.
//!
//! | `kind` | Что делает |
//! |---|---|
//! | `chunks` | `ms` мс отдаёт точки кусками, отмену слушает |
//! | `deaf` | `ms` мс спит, отмену не слушает |
//! | `columns` | отдаёт 5 столбцов по `ms` чисел |
//! | `panic` | паникует |
//! | `panicPool` | паникует в потоке долгого пула |
//! | `nan` | отдаёт NaN вне пустого участка |
//! | `nanChunk` | то же в куске, итог исправен |
//! | `pools` | потоков в двух пулах; ответил ли быстрый, пока долгий занят |
//! | `abort` | обрывает процесс |

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

use tay4_api::diagram::{
    Axis, Curve, CurveRole, Diagram, DiagramKind, Frame, Join, Quantity, Range, Scale, TickRule,
    Viewport, Zoom,
};
use tay4_api::number::Unit;
use tay4_api::reply::{Chunk, ChunkPoints, StudyResult};
use tay4_api::request::Lane;
use tay4_api::run::checked;
use tay4_api::{Envelope, Outcome, Problem, Sink};

use crate::pools::install;

fn result(columns: Vec<Vec<f64>>, complete: bool) -> Envelope<StudyResult> {
    let axis =
        |quantity, unit| Axis { quantity, unit, scale: Scale::Linear, ticks: TickRule::Nice125 };
    let curve = Curve {
        id: "y".into(),
        role: CurveRole::Main,
        axis: 0,
        x: 0,
        y: 1,
        param: None,
        join: Join::Line,
        runs: Vec::new(),
        jumps: Vec::new(),
        subject: Vec::new(),
    };
    let one = Range { from: 0.0, to: 1.0 };
    let diagram = Diagram {
        kind: DiagramKind::Process,
        frame: Frame::Plain,
        x: axis(Quantity::Time, Unit::S),
        y: vec![axis(Quantity::Signal, Unit::None)],
        curves: vec![curve],
        marks: Vec::new(),
        guides: Vec::new(),
        home: Viewport { x: one, y: vec![one] },
        zoom: Zoom::Process,
    };
    let meta = StudyResult { diagrams: vec![diagram], complete, ..StudyResult::default() };
    Envelope { meta, columns, blobs: Vec::new() }
}

pub(crate) fn run(kind: &str, ms: u32, sink: &mut dyn Sink, flag: &AtomicBool) -> Outcome {
    checked(sink, |sink| work(kind, ms, sink, flag))
}

fn piece(from: u32, x: f64, y: f64) -> Envelope<Chunk> {
    let points = ChunkPoints {
        curve: "y".into(),
        from,
        x: 0,
        y: 1,
        param: None,
        runs: Vec::new(),
        jumps: Vec::new(),
    };
    let meta = Chunk { points: vec![points], ..Chunk::default() };
    Envelope { meta, columns: vec![vec![x], vec![y]], blobs: Vec::new() }
}

fn work(kind: &str, ms: u32, sink: &mut dyn Sink, flag: &AtomicBool) -> Outcome {
    let end = Instant::now() + Duration::from_millis(u64::from(ms));
    match kind {
        "chunks" => {
            sink.begin(result(vec![Vec::new(), Vec::new()], false));
            let (mut x, mut y) = (Vec::new(), Vec::new());
            while Instant::now() < end {
                if flag.load(Ordering::Relaxed) {
                    return Outcome::Cancelled(Some(result(vec![x, y], false)));
                }
                sleep(Duration::from_millis(5));
                let n = x.len() as u32;
                let next = (f64::from(n) / 1000.0, f64::from(n % 10) / 10.0);
                sink.chunk(piece(n, next.0, next.1));
                sink.progress(n, ms / 5);
                x.push(next.0);
                y.push(next.1);
            }
            Outcome::Done(result(vec![x, y], true))
        }
        "deaf" => {
            sleep(end - Instant::now());
            Outcome::Done(result(vec![Vec::new(), Vec::new()], true))
        }
        "columns" => {
            let column: Vec<f64> = (0..ms).map(f64::from).collect();
            Outcome::Done(result(vec![column; 5], true))
        }
        #[expect(clippy::panic, reason = "проверка перехвата")]
        "panic" => panic!("проверочная паника с данными пользователя"),
        #[expect(clippy::panic, reason = "проверка перехвата")]
        "panicPool" => {
            install(Lane::Long, || rayon::join(|| (), || panic!("паника в потоке пула")).1)
        }
        "nanChunk" => {
            sink.begin(result(vec![Vec::new(), Vec::new()], false));
            sleep(Duration::from_millis(120));
            sink.chunk(piece(0, 0.0, f64::NAN));
            Outcome::Done(result(vec![vec![0.0], vec![0.0]], true))
        }
        "nan" => Outcome::Done(result(vec![vec![0.0], vec![f64::NAN]], true)),
        "pools" => {
            // Долгий пул занят целиком, пока не ответит быстрый: порядок, а не
            // миллисекунды. Срок — чтобы ошибка не повесила проверку.
            static ANSWERED: AtomicBool = AtomicBool::new(false);
            ANSWERED.store(false, Ordering::SeqCst);
            let wait = |_: rayon::BroadcastContext<'_>| {
                let start = Instant::now();
                while !ANSWERED.load(Ordering::SeqCst) {
                    if start.elapsed() > Duration::from_secs(10) {
                        return false;
                    }
                    sleep(Duration::from_millis(1));
                }
                true
            };
            let (busy, started) = std::sync::mpsc::channel();
            let long = std::thread::spawn(move || {
                install(Lane::Long, || {
                    rayon::broadcast(|ctx| {
                        let _ = busy.send(());
                        wait(ctx)
                    })
                })
            });
            let _ = started.recv();
            let fast = install(Lane::Fast, || rayon::broadcast(|_| ()).len());
            ANSWERED.store(true, Ordering::SeqCst);
            let long = long.join().unwrap_or_default();
            let first = !long.is_empty() && long.iter().all(|ok| *ok);
            let numbers = vec![fast as f64, long.len() as f64, f64::from(u8::from(first))];
            Outcome::Done(result(vec![vec![0.0, 1.0, 2.0], numbers], true))
        }
        "abort" => std::process::abort(),
        _ => Outcome::Failed(Problem::internal(), None),
    }
}
