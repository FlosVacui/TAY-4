//! Долгий счёт: один вход для всех исследований (ADR-0004, раздел 1).
//!
//! Модели CONTROL в этой ветке ещё нет, поэтому каждое исследование честно
//! отвечает отказом `notReady`. `summary` и `transferFunctions` подключаются
//! здесь после слияния 5.2, остальные виды — по мере слияния 5.3–5.7.

use tay4_core::cancel::Cancel;

use crate::Envelope;
use crate::check::{check, check_chunk};
use crate::problem::Problem;
use crate::reply::{Chunk, StudyResult};
use crate::request::JobRequest;

/// Приёмник событий долгого счёта. Частоту кусков ограничивает он, а не счёт:
/// часов в `api` нет (ADR-0003, раздел 2).
pub trait Sink {
    /// Оси и кривые без точек: перед первым куском.
    fn begin(&mut self, frame: Envelope<StudyResult>);
    /// Сделано частей из общего числа.
    fn progress(&mut self, done: u32, total: u32);
    /// Прибавка.
    fn chunk(&mut self, part: Envelope<Chunk>);
}

/// Накопитель кусков между отправками: приёмник с ограничением частоты копит
/// прибавку здесь и отдаёт одним куском.
#[derive(Clone, Debug, Default)]
pub struct Batch {
    part: Envelope<Chunk>,
}

impl Batch {
    /// Добавить кусок: номера его столбцов сдвигаются.
    pub fn push(&mut self, mut more: Envelope<Chunk>) {
        // столбцов в куске единицы: приведение точно
        let shift = self.part.columns.len() as u32;
        for c in &mut more.meta.curves {
            c.x += shift;
            c.y += shift;
            if let Some(p) = &mut c.param {
                p.col += shift;
            }
        }
        for p in &mut more.meta.points {
            p.x += shift;
            p.y += shift;
            p.param = p.param.map(|col| col + shift);
        }
        let all = &mut self.part.meta;
        all.curves.append(&mut more.meta.curves);
        all.points.append(&mut more.meta.points);
        all.rows.append(&mut more.meta.rows);
        if more.meta.home.is_some() {
            all.home = more.meta.home;
        }
        self.part.columns.append(&mut more.columns);
        self.part.blobs.append(&mut more.blobs);
    }

    /// Забрать накопленное. `None` — нового нет.
    pub fn take(&mut self) -> Option<Envelope<Chunk>> {
        let part = core::mem::take(&mut self.part);
        (part.meta != Chunk::default()).then_some(part)
    }
}

/// Чем кончилась задача.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Готово.
    Done(Envelope<StudyResult>),
    /// Прервано; готовая часть — если счёт начинался.
    Cancelled(Option<Envelope<StudyResult>>),
    /// Отказ; готовая часть — если она есть.
    Failed(Problem, Option<Envelope<StudyResult>>),
}

/// Посчитать.
pub fn run(request: &Envelope<JobRequest>, sink: &mut dyn Sink, cancel: &dyn Cancel) -> Outcome {
    // Когда виды подключатся, сюда придёт разбор `request.meta.study`.
    let _ = request;
    checked(sink, |_| {
        if cancel.is_cancelled() {
            return Outcome::Cancelled(None);
        }
        Outcome::Failed(Problem::not_ready(), None)
    })
}

/// Выполнить счёт под проверкой: каркас, куски и итог уходят наружу, только
/// если [`check`] их пропустил. Негодный кусок — внутренняя ошибка всей задачи.
pub fn checked(sink: &mut dyn Sink, work: impl FnOnce(&mut dyn Sink) -> Outcome) -> Outcome {
    let mut gate = Gate { sink, broken: false };
    let outcome = work(&mut gate);
    if gate.broken { Outcome::Failed(Problem::internal(), None) } else { seal(outcome) }
}

struct Gate<'a> {
    sink: &'a mut dyn Sink,
    broken: bool,
}

impl Sink for Gate<'_> {
    fn begin(&mut self, frame: Envelope<StudyResult>) {
        self.broken |= check(&frame).is_err() || frame.meta.complete;
        if !self.broken {
            self.sink.begin(frame);
        }
    }

    fn progress(&mut self, done: u32, total: u32) {
        if !self.broken {
            self.sink.progress(done, total);
        }
    }

    fn chunk(&mut self, part: Envelope<Chunk>) {
        self.broken |= check_chunk(&part).is_err();
        if !self.broken {
            self.sink.chunk(part);
        }
    }
}

/// Последняя проверка перед отправкой: ответ с NaN вне кривых — внутренняя
/// ошибка, а не картинка.
#[must_use]
pub fn seal(outcome: Outcome) -> Outcome {
    let part = match &outcome {
        Outcome::Done(r) => Some(r),
        Outcome::Cancelled(r) | Outcome::Failed(_, r) => r.as_ref(),
    };
    let broken = part.is_some_and(|r| {
        // завершённый ответ помечен завершённым, часть — частью
        check(r).is_err() || r.meta.complete != matches!(outcome, Outcome::Done(_))
    });
    if broken { Outcome::Failed(Problem::internal(), None) } else { outcome }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::problem::MsgCode;
    use crate::reply::ChunkPoints;

    #[test]
    fn batch_shifts_columns() {
        let piece = |from: u32| Envelope {
            meta: Chunk {
                points: vec![ChunkPoints {
                    curve: "y".into(),
                    from,
                    x: 0,
                    y: 1,
                    param: Some(0),
                    runs: Vec::new(),
                    jumps: Vec::new(),
                }],
                ..Chunk::default()
            },
            columns: vec![vec![f64::from(from)], vec![0.5]],
            blobs: Vec::new(),
        };
        let mut batch = Batch::default();
        assert_eq!(batch.take(), None);
        batch.push(piece(0));
        batch.push(piece(1));
        let all = batch.take().unwrap();
        let second = &all.meta.points[1];
        assert_eq!((second.from, second.x, second.y, second.param), (1, 2, 3, Some(2)));
        assert_eq!(all.columns[2], [1.0]);
        assert_eq!(batch.take(), None);
    }

    #[derive(Default)]
    struct Log(Vec<&'static str>);

    impl Sink for Log {
        fn begin(&mut self, _: Envelope<StudyResult>) {
            self.0.push("begin");
        }
        fn progress(&mut self, _: u32, _: u32) {
            self.0.push("progress");
        }
        fn chunk(&mut self, _: Envelope<Chunk>) {
            self.0.push("chunk");
        }
    }

    #[test]
    fn broken_chunks_do_not_leave() {
        let piece = |y| Envelope {
            meta: Chunk {
                points: vec![ChunkPoints {
                    curve: "y".into(),
                    from: 0,
                    x: 0,
                    y: 1,
                    param: None,
                    runs: Vec::new(),
                    jumps: Vec::new(),
                }],
                ..Chunk::default()
            },
            columns: vec![vec![0.0], vec![y]],
            blobs: Vec::new(),
        };
        let frame = |complete| Envelope::new(StudyResult { complete, ..StudyResult::default() });
        let internal = Outcome::Failed(Problem::new(MsgCode::M067), None);
        let mut log = Log::default();
        let end = checked(&mut log, |sink| {
            sink.begin(frame(false));
            sink.chunk(piece(1.0));
            sink.chunk(piece(f64::NAN));
            sink.progress(1, 2);
            sink.chunk(piece(2.0));
            Outcome::Done(frame(true))
        });
        assert_eq!((log.0, end), (vec!["begin", "chunk"], internal.clone()));
        let mut log = Log::default();
        let end = checked(&mut log, |sink| {
            sink.begin(frame(true));
            Outcome::Done(frame(true))
        });
        assert_eq!((log.0, end), (vec![], internal));
    }

    #[test]
    fn broken_results_do_not_leave() {
        let part = |complete| Envelope {
            meta: StudyResult { complete, ..StudyResult::default() },
            columns: Vec::new(),
            blobs: Vec::new(),
        };
        let internal = Outcome::Failed(Problem::new(MsgCode::M067), None);
        assert_eq!(seal(Outcome::Done(part(true))), Outcome::Done(part(true)));
        assert_eq!(seal(Outcome::Done(part(false))), internal);
        let cancelled = Outcome::Cancelled(Some(part(false)));
        assert_eq!(seal(cancelled.clone()), cancelled);
        assert_eq!(seal(Outcome::Cancelled(Some(part(true)))), internal);
        assert_eq!(seal(Outcome::Cancelled(None)), Outcome::Cancelled(None));
    }
}
