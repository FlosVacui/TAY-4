//! Типы TypeScript из типов Rust: `app/contract/generated.ts` и метка версии.
//!
//! Проверка — `cargo test -p tay4-api --features ts --test contract`.
//! Пересоздать файлы — то же с `TAY4_WRITE=1` в окружении.
#![allow(clippy::disallowed_methods, clippy::disallowed_types, reason = "тест пишет файлы")]

use std::any::TypeId;
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use tay4_api::port::{FromCore, ToCore};
use tay4_api::problem::ArgValue;
use tay4_api::{SyncReply, SyncRequest, contract_hash};
use ts_rs::{Config, TS, TypeVisitor};

const HEAD: &str = "\
// Создано из crates/api (cargo test -p tay4-api --features ts --test contract).
// Руками не правится: см. docs/architecture/dev-setup.md.
/* eslint-disable */
";

struct Collect {
    config: Config,
    seen: HashSet<TypeId>,
    found: BTreeMap<String, String>,
}

impl TypeVisitor for Collect {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        if !self.seen.insert(TypeId::of::<T>()) {
            return;
        }
        // У встроенных типов (string, number, массив) своего объявления нет.
        if T::output_path().is_some() {
            let name = T::ident(&self.config);
            let docs = T::docs().unwrap_or_default();
            let text = format!("{docs}export {}\n", T::decl(&self.config));
            if let Some(other) = self.found.insert(name.clone(), text.clone()) {
                assert_eq!(other, text, "два разных типа с именем {name}");
            }
        }
        T::visit_dependencies(self);
        T::visit_generics(self);
    }
}

fn generate() -> String {
    let mut all = Collect { config: Config::new(), seen: HashSet::new(), found: BTreeMap::new() };
    all.visit::<ToCore>();
    all.visit::<FromCore>();
    all.visit::<SyncRequest>();
    all.visit::<SyncReply>();
    // Имя стоит в описании `args` текстом, сам обход его не находит.
    all.visit::<ArgValue>();
    let body: Vec<_> = all.found.into_values().collect();
    format!("{HEAD}\n{}", body.join("\n"))
}

#[test]
fn generated_types_are_fresh() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../app/contract");
    let types = generate();
    let hash = format!(
        "// Создано вместе с generated.ts, руками не правится.\n\
         /** Метка контракта: сверяется с ядром при запуске (ADR-0004, раздел 8). */\n\
         export const CONTRACT_HASH = '{}';\n",
        contract_hash(&types)
    );
    for (name, fresh) in [("generated.ts", types), ("hash.ts", hash)] {
        let path = folder.join(name);
        if std::env::var_os("TAY4_WRITE").is_some() {
            std::fs::write(&path, fresh).unwrap();
            continue;
        }
        let stored = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        assert!(stored == fresh, "{name} устарел: повторите с TAY4_WRITE=1");
    }
}
