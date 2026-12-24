//! Приёмник событий счёта с ограничением частоты (ADR-0003, раздел 3, п. 7):
//! первые 100 мс молчит, дальше — не чаще раза в 50 мс.

use std::sync::Arc;
use std::time::{Duration, Instant};

use napi::threadsafe_function::ThreadsafeFunctionCallMode;
use serde::Serialize;
use tay4_api::reply::{Chunk, StudyResult};
use tay4_api::run::Batch;
use tay4_api::{Envelope, Sink};

use crate::{Emit, message};

const SILENCE: Duration = Duration::from_millis(100);
const PERIOD: Duration = Duration::from_millis(50);

#[derive(Serialize)]
#[serde(tag = "t", rename_all = "camelCase")]
enum Event {
    Begin { frame: StudyResult },
    Progress { done: u32, total: u32 },
    Chunk { part: Chunk },
}

/// События одной задачи.
pub(crate) struct EventSink {
    emit: Arc<Emit>,
    start: Instant,
    sent: Option<Instant>,
    frame: Option<Envelope<StudyResult>>,
    batch: Batch,
    progress: Option<(u32, u32)>,
}

impl EventSink {
    pub(crate) fn new(emit: Arc<Emit>, start: Instant) -> Self {
        Self { emit, start, sent: None, frame: None, batch: Batch::default(), progress: None }
    }

    fn send<M>(&self, part: Envelope<M>, event: impl FnOnce(M) -> Event) {
        let Envelope { meta, columns, blobs } = part;
        let event = Envelope { meta: event(meta), columns, blobs };
        self.emit.call(message(&event), ThreadsafeFunctionCallMode::NonBlocking);
    }

    fn flush(&mut self) {
        let now = Instant::now();
        let early = now.duration_since(self.start) < SILENCE;
        if early || self.sent.is_some_and(|at| now.duration_since(at) < PERIOD) {
            return;
        }
        self.sent = Some(now);
        if let Some(frame) = self.frame.take() {
            self.send(frame, |frame| Event::Begin { frame });
        }
        if let Some((done, total)) = self.progress.take() {
            self.send(Envelope::new(()), |()| Event::Progress { done, total });
        }
        if let Some(part) = self.batch.take() {
            self.send(part, |part| Event::Chunk { part });
        }
    }
}

impl Sink for EventSink {
    fn begin(&mut self, frame: Envelope<StudyResult>) {
        self.frame = Some(frame);
        self.flush();
    }

    fn progress(&mut self, done: u32, total: u32) {
        self.progress = Some((done, total));
        self.flush();
    }

    fn chunk(&mut self, part: Envelope<Chunk>) {
        self.batch.push(part);
        self.flush();
    }
}
