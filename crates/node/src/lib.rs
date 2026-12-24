//! Ядро для служебного процесса Electron (ADR-0003): долгий счёт в пуле Node,
//! отмена признаком, куски по ходу счёта, перехват паники на каждом входе.
//!
//! Правил расчёта здесь нет: только перевод типов, часы и потоки. Новая
//! возможность появляется как новый вид запроса в `tay4-api`.
//! Обёртку типами описывает `app/core-host/native.ts`.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "часы и потоки ADR-0003 отдаёт этому крейту"
)]

mod guard;
mod pools;
#[cfg(feature = "probe")]
mod probe;
mod sink;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use napi::bindgen_prelude::{AsyncTask, Float64Array, Uint8Array};
use napi::threadsafe_function::{ThreadsafeFunction, ThreadsafeFunctionCallMode};
use napi::{Env, Result, Task};
use napi_derive::napi;
use serde::Serialize;
use tay4_api::problem::{MsgCode, Problem, ReasonCode};
use tay4_api::{Envelope, JobRequest, Outcome, SyncReply};

use sink::EventSink;

/// Сообщение: описание JSON, столбцы и файлы.
#[napi(object)]
pub struct Message {
    /// JSON.
    pub meta: String,
    /// Столбцы чисел.
    pub columns: Vec<Float64Array>,
    /// Файлы.
    pub blobs: Vec<Uint8Array>,
}

/// Версия ядра.
#[napi(object)]
pub struct Version {
    /// Хеш контракта.
    pub hash: String,
    /// Версия программы.
    pub core: String,
}

type Emit = ThreadsafeFunction<Message, (), Message, napi::Status, false>;

fn message<M: Serialize>(event: &Envelope<M>) -> Message {
    Message {
        meta: serde_json::to_string(&event.meta).unwrap_or_default(),
        columns: event.columns.iter().map(|c| Float64Array::new(c.clone())).collect(),
        blobs: event.blobs.iter().map(|b| Uint8Array::new(b.clone())).collect(),
    }
}

fn read<M: serde::de::DeserializeOwned>(input: &Message) -> Option<Envelope<M>> {
    Some(Envelope {
        meta: serde_json::from_str(&input.meta).ok()?,
        columns: input.columns.iter().map(|c| c.to_vec()).collect(),
        blobs: input.blobs.iter().map(|b| b.to_vec()).collect(),
    })
}

fn bad_request() -> Problem {
    Problem::new(MsgCode::M067).because(ReasonCode::BadRequest)
}

/// Версия: стороны сверяют её при запуске.
#[napi]
pub fn version() -> Version {
    let (hash, core) = tay4_api::version();
    Version { hash, core: core.to_owned() }
}

/// Быстрая функция: `SyncRequest` → `SyncReply`, обе — JSON.
#[napi]
pub fn sync(request: Message) -> String {
    let reply = guard::catch(|| match read(&request) {
        Some(request) => tay4_api::sync(&request),
        None => SyncReply::Refused { problem: bad_request() },
    });
    let reply = reply.unwrap_or_else(|_| SyncReply::Refused { problem: Problem::internal() });
    serde_json::to_string(&reply).unwrap_or_default()
}

/// Признак отмены одной задачи.
#[napi]
#[derive(Default)]
pub struct CancelFlag(Arc<AtomicBool>);

#[napi]
impl CancelFlag {
    /// Новый признак.
    #[napi(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    /// Попросить остановиться. Ядро спрашивает не реже раза в 20 мс.
    #[napi]
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Завершающее событие. `panicAt` — для журнала: файл и строка исходника.
#[derive(Serialize)]
#[serde(tag = "t", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum End {
    Done {
        core_ms: f64,
        result: tay4_api::StudyResult,
    },
    Cancelled {
        #[serde(skip_serializing_if = "Option::is_none")]
        result: Option<tay4_api::StudyResult>,
    },
    Failed {
        problem: Problem,
        #[serde(skip_serializing_if = "Option::is_none")]
        result: Option<tay4_api::StudyResult>,
        #[serde(skip_serializing_if = "Option::is_none")]
        panic_at: Option<String>,
    },
}

type Work = Box<dyn FnOnce(&mut EventSink, &AtomicBool) -> Outcome + Send>;

/// Задача в пуле Node. Все события идут одним каналом, поэтому завершающее
/// приходит последним.
pub struct Job {
    work: Option<Work>,
    flag: Arc<AtomicBool>,
    emit: Arc<Emit>,
}

impl Task for Job {
    type Output = ();
    type JsValue = ();

    fn compute(&mut self) -> Result<()> {
        let Some(work) = self.work.take() else { return Ok(()) };
        let start = Instant::now();
        let mut sink = EventSink::new(Arc::clone(&self.emit), start);
        let outcome = guard::catch(|| work(&mut sink, &self.flag));
        let core_ms = start.elapsed().as_secs_f64() * 1e3;
        let (part, end) = match outcome {
            Ok(Outcome::Done(r)) => (
                Envelope { meta: (), columns: r.columns, blobs: r.blobs },
                End::Done { core_ms, result: r.meta },
            ),
            Ok(Outcome::Cancelled(r)) => {
                let (rest, result) = split(r);
                (rest, End::Cancelled { result })
            }
            Ok(Outcome::Failed(problem, r)) => {
                let (rest, result) = split(r);
                (rest, End::Failed { problem, result, panic_at: None })
            }
            Err(at) => {
                let problem = Problem::internal();
                (Envelope::new(()), End::Failed { problem, result: None, panic_at: Some(at) })
            }
        };
        let event = Envelope { meta: end, columns: part.columns, blobs: part.blobs };
        self.emit.call(message(&event), ThreadsafeFunctionCallMode::NonBlocking);
        Ok(())
    }

    fn resolve(&mut self, _: Env, (): ()) -> Result<()> {
        Ok(())
    }
}

fn split(
    part: Option<Envelope<tay4_api::StudyResult>>,
) -> (Envelope<()>, Option<tay4_api::StudyResult>) {
    match part {
        Some(r) => (Envelope { meta: (), columns: r.columns, blobs: r.blobs }, Some(r.meta)),
        None => (Envelope::new(()), None),
    }
}

fn job(work: Work, flag: &CancelFlag, emit: Emit) -> AsyncTask<Job> {
    AsyncTask::new(Job { work: Some(work), flag: Arc::clone(&flag.0), emit: Arc::new(emit) })
}

/// Запустить расчёт. События приходят в `on_event` описанием без номера задачи:
/// номер добавляет диспетчер. Обещание исполняется, когда поток свободен.
#[napi(ts_return_type = "Promise<void>")]
pub fn start(request: Message, flag: &CancelFlag, on_event: Emit) -> AsyncTask<Job> {
    // Разбор — в потоке счёта: сотня тысяч точек не держит цикл событий.
    let work: Work = Box::new(move |sink, flag| match read::<JobRequest>(&request) {
        // Потоки ядра — из пула своей очереди: долгий счёт не займёт быстрые
        Some(request) => {
            let lane = tay4_api::quick::lane(&request.meta);
            pools::install(lane, || tay4_api::run(&request, sink, flag))
        }
        None => Outcome::Failed(bad_request(), None),
    });
    job(work, flag, on_event)
}

/// Проверочная задача: `kind` — см. модуль `probe`.
#[cfg(feature = "probe")]
#[napi(ts_return_type = "Promise<void>")]
pub fn start_probe(kind: String, ms: u32, flag: &CancelFlag, on_event: Emit) -> AsyncTask<Job> {
    job(Box::new(move |sink, flag| probe::run(&kind, ms, sink, flag)), flag, on_event)
}
