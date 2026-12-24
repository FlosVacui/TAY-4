//! Ядро в WASM без `wasm-bindgen`: запрос и ответ лежат в буферах модуля.
//!
//! Порядок вызова: `request(n)` даёт адрес буфера на `n` байт, туда пишется
//! запрос ([`pack`]); `sync()` или `run()` считает; `reply()` и `reply_len()`
//! дают адрес и длину ответа. Ответ живёт до следующего вызова.
//!
//! Паники в WASM не перехватываются: ловушка останавливает экземпляр. Вызывающий
//! создаёт новый и повторяет один раз (ADR-0003, раздел 1).

pub mod pack;

use std::cell::RefCell;

use serde::Serialize;
use tay4_api::problem::{MsgCode, Problem, ReasonCode};
use tay4_api::{Envelope, SyncReply};

thread_local! {
    static REQUEST: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static REPLY: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Буфер запроса на `len` байт: его адрес.
#[unsafe(no_mangle)]
pub extern "C" fn request(len: usize) -> usize {
    REQUEST.with_borrow_mut(|b| {
        b.clear();
        b.resize(len, 0);
        b.as_ptr().addr()
    })
}

/// Адрес ответа.
#[unsafe(no_mangle)]
pub extern "C" fn reply() -> usize {
    REPLY.with_borrow(|b| b.as_ptr().addr())
}

/// Длина ответа в байтах.
#[unsafe(no_mangle)]
pub extern "C" fn reply_len() -> usize {
    REPLY.with_borrow(Vec::len)
}

fn answer<M: Serialize>(message: &Envelope<M>) {
    REPLY.set(pack::pack(message).unwrap_or_default());
}

fn bad_request() -> Problem {
    Problem::new(MsgCode::M067).because(ReasonCode::BadRequest)
}

/// Быстрая функция: `SyncRequest` → `SyncReply`.
#[unsafe(no_mangle)]
pub extern "C" fn sync() {
    let reply = match REQUEST.with_borrow(|b| pack::unpack(b)) {
        Some(request) => tay4_api::sync(&request),
        None => SyncReply::Refused { problem: bad_request() },
    };
    answer(&Envelope::new(reply));
}

/// Версия: `{ hash, core }`.
#[unsafe(no_mangle)]
pub extern "C" fn version() {
    let (hash, core) = tay4_api::version();
    answer(&Envelope::new(Version { hash, core }));
}

#[derive(Serialize)]
struct Version {
    hash: String,
    core: &'static str,
}

/// Долгий счёт: ответ — завершающее событие без номера задачи. Нужен
/// контрактным тестам и веб-версии. Сборка пока одна, полная: делить её на
/// малую и полную решает замер загрузки окна (ADR-0003, раздел 1).
///
/// Куски в этой обёртке не идут: чтобы отдать их по ходу счёта, модулю нужен
/// импорт из JS, а это рукописный `unsafe`. Решает веб-версия (1.x).
#[unsafe(no_mangle)]
pub extern "C" fn run() {
    use tay4_api::Outcome;

    #[derive(Serialize)]
    #[serde(tag = "t", rename_all = "camelCase")]
    enum End {
        Done { result: tay4_api::StudyResult },
        Cancelled { result: Option<tay4_api::StudyResult> },
        Failed { problem: Problem, result: Option<tay4_api::StudyResult> },
    }
    struct Silent;
    impl tay4_api::Sink for Silent {
        fn begin(&mut self, _: Envelope<tay4_api::StudyResult>) {}
        fn progress(&mut self, _: u32, _: u32) {}
        fn chunk(&mut self, _: Envelope<tay4_api::reply::Chunk>) {}
    }

    let outcome = match REQUEST.with_borrow(|b| pack::unpack(b)) {
        Some(request) => tay4_api::run(&request, &mut Silent, &()),
        None => Outcome::Failed(bad_request(), None),
    };
    let split = |part: Option<Envelope<tay4_api::StudyResult>>| match part {
        Some(e) => (Some(e.meta), e.columns, e.blobs),
        None => (None, Vec::new(), Vec::new()),
    };
    let (meta, columns, blobs) = match outcome {
        Outcome::Done(e) => (End::Done { result: e.meta }, e.columns, e.blobs),
        Outcome::Cancelled(part) => {
            let (result, columns, blobs) = split(part);
            (End::Cancelled { result }, columns, blobs)
        }
        Outcome::Failed(problem, part) => {
            let (result, columns, blobs) = split(part);
            (End::Failed { problem, result }, columns, blobs)
        }
    };
    answer(&Envelope { meta, columns, blobs });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tay4_api::SyncRequest;
    use tay4_api::number::{Lang, Unit, Value};

    fn put(bytes: &[u8]) {
        request(bytes.len());
        REQUEST.with_borrow_mut(|b| b.copy_from_slice(bytes));
    }

    fn got() -> SyncReply {
        assert_eq!(reply_len(), REPLY.with_borrow(Vec::len));
        REPLY.with_borrow(|b| pack::unpack::<SyncReply>(b)).unwrap().meta
    }

    #[test]
    fn a_call_goes_through_the_buffers() {
        let values = vec![Value::significant(1.671_395_3, Unit::RadPerS, 5)];
        let ask = SyncRequest::FormatNumber { values, lang: Lang::Ru };
        put(&pack::pack(&Envelope::new(ask)).unwrap());
        sync();
        assert_eq!(got(), SyncReply::FormatNumber { texts: vec!["1,6714".into()] });
        put(b"garbage");
        sync();
        assert!(matches!(got(), SyncReply::Refused { .. }));
    }
}
