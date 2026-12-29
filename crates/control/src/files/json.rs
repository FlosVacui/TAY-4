//! Разбор JSON для файлов варианта. `variant-v3.md`, разделы 7 и 12.
//!
//! Текст проверяется целиком за один проход, а значения остаются его кусками
//! ([`Node`]): число `1.50E+400` незнакомого поля вернётся в файл дословно, а у
//! отказа есть место. Время линейно, лишней памяти — только ключи одного
//! объекта.

use std::borrow::Cow;

use super::MAX_DEPTH;
use super::reason::{FileError, Place, Reason, quote};

type Result<T> = core::result::Result<T, FileError>;
/// Проход по тексту; отказ — байт, на котором он остановился.
type Scan<T> = core::result::Result<T, usize>;

pub(super) fn without_bom(data: &[u8]) -> &[u8] {
    data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data)
}

/// Место байта `offset`. Знак UTF-8 считается один раз.
fn locate(data: &[u8], offset: usize, path: String) -> Place {
    let before = &data[..offset.min(data.len())];
    let (mut line, mut start) = (1, 0);
    for (i, b) in before.iter().enumerate() {
        // CR перед LF строку ещё не кончает
        if *b == b'\n' || (*b == b'\r' && data.get(i + 1) != Some(&b'\n')) {
            (line, start) = (line + 1, i + 1);
        }
    }
    // Байты продолжения 10xxxxxx знака не начинают
    let column = 1 + before[start..].iter().filter(|&&b| b & 0xC0 != 0x80).count();
    Place { line, column, path }
}

fn not_json(data: &[u8], offset: usize) -> FileError {
    FileError { reason: Reason::NotJson, place: Some(locate(data, offset, String::new())) }
}

/// Место первой скобки глубже `limit` вне строк. Считается до разбора, поэтому
/// текст может быть любым.
fn too_deep(text: &str, limit: usize) -> Option<usize> {
    let limit = limit.cast_signed();
    let mut depth = 0_isize;
    let mut in_string = false;
    let mut bytes = text.bytes().enumerate();
    while let Some((i, b)) = bytes.next() {
        match b {
            b'"' => in_string = !in_string,
            b'\\' if in_string => _ = bytes.next(),
            _ if in_string => {}
            b'[' | b'{' if depth >= limit => return Some(i),
            b'[' | b'{' => depth += 1,
            b']' | b'}' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Корень файла: UTF-8, вложенность, синтаксис, объект, повторы ключей — в
/// порядке шага 3 раздела 7. `data` — без BOM.
pub(super) fn parse(data: &[u8]) -> Result<Node<'_>> {
    let text = core::str::from_utf8(data).map_err(|e| not_json(data, e.valid_up_to()))?;
    if let Some(i) = too_deep(text, MAX_DEPTH) {
        let place = Some(locate(data, i, String::new()));
        return Err(FileError { reason: Reason::TooDeep, place });
    }
    let (root, repeat) = verify(text).map_err(|i| not_json(data, i))?;
    // Корень-объект проверяется раньше повторов
    if !root.is_object() {
        return Err(root.fail(Reason::NotJson));
    }
    repeat.map_or(Ok(root), |r| Err(root.error(Reason::DuplicateKey { key: quote(&r.key) }, r.at)))
}

/// Можно ли вписать `text` в файл на глубину, где остаётся `depth` уровней: это
/// ровно одно значение JSON без пробелов по краям и без повторов ключей.
pub(super) fn check_value(text: &str, depth: usize) -> core::result::Result<(), Reason> {
    if too_deep(text, depth).is_some() {
        return Err(Reason::TooDeep);
    }
    match verify(text) {
        Ok((_, Some(repeat))) => Err(Reason::DuplicateKey { key: quote(&repeat.key) }),
        Ok((node, None)) if node.raw() == text => Ok(()),
        _ => Err(Reason::NotJson),
    }
}

/// Полная проверка текста: одно значение; заодно — первый по тексту повтор
/// ключа.
fn verify(text: &str) -> Scan<(Node<'_>, Option<Key<'_>>)> {
    let mut s = Scanner { text, at: 0 };
    let mut repeat = None;
    s.skip_blank();
    let start = s.at;
    s.value(&mut Some(&mut repeat))?;
    let root = Node { text, start, end: s.at };
    s.skip_blank();
    if s.at == text.len() { Ok((root, repeat)) } else { Err(s.at) }
}

/// Ключ объекта и байт его первой кавычки.
struct Key<'a> {
    key: Cow<'a, str>,
    at: usize,
}

/// Проход по тексту слева направо.
struct Scanner<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Scanner<'a> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    /// Следующий байт — `b`? Тогда он прочитан.
    fn eat(&mut self, b: u8) -> bool {
        let found = self.peek() == Some(b);
        self.at += usize::from(found);
        found
    }

    fn expect(&mut self, b: u8) -> Scan<()> {
        if self.eat(b) { Ok(()) } else { Err(self.at) }
    }

    fn skip_while(&mut self, f: impl Fn(u8) -> bool) {
        while self.peek().is_some_and(&f) {
            self.at += 1;
        }
    }

    fn skip_blank(&mut self) {
        self.skip_while(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'));
    }

    /// Одно значение. `repeat` — искать ли повторы ключей и куда записать
    /// первый; без него проход только находит конец значения. Рекурсия не глубже
    /// вложенности, а она уже проверена.
    fn value(&mut self, repeat: &mut Option<&mut Option<Key<'a>>>) -> Scan<()> {
        match self.peek() {
            Some(b'{') => {
                let mut keys = Vec::new();
                let mut more = self.enter(b'}');
                while more {
                    let at = self.at;
                    self.key()?;
                    if repeat.is_some() {
                        let raw = &self.text[at..self.at];
                        keys.push(Key { key: decode(raw), at });
                    }
                    self.colon()?;
                    self.value(repeat)?;
                    more = self.next(b'}')?;
                }
                if let Some(found) = repeat {
                    note_repeat(keys, found);
                }
                Ok(())
            }
            Some(b'[') => {
                let mut more = self.enter(b']');
                while more {
                    self.value(repeat)?;
                    more = self.next(b']')?;
                }
                Ok(())
            }
            Some(b'"') => self.string(),
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => ["true", "false", "null"]
                .iter()
                .find(|w| self.text.as_bytes()[self.at..].starts_with(w.as_bytes()))
                .map(|w| self.at += w.len())
                .ok_or(self.at),
        }
    }

    /// Открывающая скобка. Ответ — есть ли внутри хоть один элемент; если сразу
    /// идёт `close`, список прочитан целиком.
    fn enter(&mut self, close: u8) -> bool {
        self.at += 1;
        self.skip_blank();
        !self.eat(close)
    }

    /// После элемента: запятая — будет ещё один, `close` — конец.
    fn next(&mut self, close: u8) -> Scan<bool> {
        self.skip_blank();
        if self.eat(close) {
            return Ok(false);
        }
        self.expect(b',')?;
        self.skip_blank();
        Ok(true)
    }

    fn key(&mut self) -> Scan<()> {
        if self.peek() == Some(b'"') { self.string() } else { Err(self.at) }
    }

    fn colon(&mut self) -> Scan<()> {
        self.skip_blank();
        self.expect(b':')?;
        self.skip_blank();
        Ok(())
    }

    /// Строка с кавычками. Одиночный суррогат — отказ: такого знака в UTF-8 нет.
    fn string(&mut self) -> Scan<()> {
        self.at += 1;
        loop {
            self.skip_while(|b| b != b'"' && b != b'\\' && b >= b' ');
            if self.eat(b'"') {
                return Ok(());
            }
            let start = self.at;
            self.expect(b'\\')?;
            match self.peek() {
                Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => self.at += 1,
                Some(b'u') => match self.unit()? {
                    0xD800..0xDC00 => {
                        let low = self.eat(b'\\') && self.peek() == Some(b'u');
                        if !low || !(0xDC00..0xE000).contains(&self.unit()?) {
                            return Err(start);
                        }
                    }
                    0xDC00..0xE000 => return Err(start),
                    _ => {}
                },
                _ => return Err(self.at),
            }
        }
    }

    /// `uXXXX` после обратной черты.
    fn unit(&mut self) -> Scan<u32> {
        self.at += 1;
        let mut unit = 0;
        for _ in 0..4 {
            let digit = self.peek().and_then(|b| char::from(b).to_digit(16)).ok_or(self.at)?;
            unit = unit * 16 + digit;
            self.at += 1;
        }
        Ok(unit)
    }

    fn digits(&mut self) -> Scan<()> {
        let start = self.at;
        self.skip_while(|b| b.is_ascii_digit());
        if self.at > start { Ok(()) } else { Err(start) }
    }

    fn number(&mut self) -> Scan<()> {
        self.eat(b'-');
        // После ведущего нуля цифр быть не может
        if !self.eat(b'0') {
            self.digits()?;
        }
        if self.eat(b'.') {
            self.digits()?;
        }
        if self.eat(b'e') || self.eat(b'E') {
            _ = self.eat(b'+') || self.eat(b'-');
            self.digits()?;
        }
        Ok(())
    }
}

/// Повтор среди ключей одного объекта; `found` хранит самый первый по тексту.
/// Сортировка, а не хеш-таблица: подобранные ключи её не замедлят.
fn note_repeat<'a>(mut keys: Vec<Key<'a>>, found: &mut Option<Key<'a>>) {
    keys.sort_unstable_by(|a, b| a.key.cmp(&b.key).then(a.at.cmp(&b.at)));
    let mut first: Option<usize> = None;
    for (i, pair) in keys.windows(2).enumerate() {
        if pair[0].key == pair[1].key && first.is_none_or(|k| pair[1].at < keys[k].at) {
            first = Some(i + 1);
        }
    }
    if let Some(i) = first {
        let key = keys.swap_remove(i);
        if found.as_ref().is_none_or(|f| key.at < f.at) {
            *found = Some(key);
        }
    }
}

/// Строка JSON без кавычек и экранов. `raw` уже проверена.
fn decode(raw: &str) -> Cow<'_, str> {
    let inner = raw.get(1..raw.len().saturating_sub(1)).unwrap_or_default();
    if !inner.contains('\\') {
        return Cow::Borrowed(inner);
    }
    let mut out = String::with_capacity(inner.len());
    let mut rest = inner;
    while let Some((plain, escape)) = rest.split_once('\\') {
        out.push_str(plain);
        let (code, tail) = escape.split_at_checked(1).unwrap_or_default();
        rest = tail;
        out.push(match code {
            "b" => '\u{8}',
            "f" => '\u{C}',
            "n" => '\n',
            "r" => '\r',
            "t" => '\t',
            "u" => {
                let unit = |s: &str| s.get(..4).and_then(|h| u16::from_str_radix(h, 16).ok());
                // Пара суррогатов: XXXX\uXXXX
                let units = [unit(tail), tail.get(6..).and_then(unit)];
                let decoded = char::decode_utf16(units.into_iter().flatten()).next();
                let c = decoded.and_then(|c| c.ok()).unwrap_or(char::REPLACEMENT_CHARACTER);
                rest = tail.get(if c.len_utf16() == 2 { 10 } else { 4 }..).unwrap_or_default();
                c
            }
            other => other.chars().next().unwrap_or(char::REPLACEMENT_CHARACTER),
        });
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// Значение проверенного текста JSON.
#[derive(Clone, Copy)]
pub(super) struct Node<'a> {
    text: &'a str,
    start: usize,
    end: usize,
}

/// Член объекта.
pub(super) struct Member<'a> {
    pub(super) key: Cow<'a, str>,
    pub(super) value: Node<'a>,
}

/// Члены объекта в порядке файла.
pub(super) struct Fields<'a> {
    object: Node<'a>,
    members: Vec<Member<'a>>,
}

impl<'a> Node<'a> {
    /// Текст значения, как в файле.
    pub(super) fn raw(&self) -> &'a str {
        &self.text[self.start..self.end]
    }

    fn is_object(&self) -> bool {
        self.raw().starts_with('{')
    }

    /// Проход по элементам: `head` читает то, что перед значением.
    fn walk<T>(
        self,
        close: u8,
        head: impl Fn(&mut Scanner<'a>) -> Scan<T>,
    ) -> impl Iterator<Item = (T, Self)> {
        let mut s = Scanner { text: self.text, at: self.start };
        let mut more = s.enter(close);
        core::iter::from_fn(move || {
            if !more {
                return None;
            }
            // Текст проверен: отказа здесь не бывает
            let head = head(&mut s).ok()?;
            let start = s.at;
            s.value(&mut None).ok()?;
            let value = Self { text: self.text, start, end: s.at };
            more = s.next(close).ok()?;
            Some((head, value))
        })
    }

    fn members(self) -> impl Iterator<Item = Member<'a>> {
        let key = |s: &mut Scanner<'a>| {
            let at = s.at;
            s.key()?;
            let key = decode(&s.text[at..s.at]);
            s.colon()?;
            Ok(key)
        };
        self.walk(b'}', key).map(|(key, value)| Member { key, value })
    }

    /// Члены объекта; `None` — не объект.
    pub(super) fn object(self) -> Option<Fields<'a>> {
        self.is_object().then(|| Fields { object: self, members: self.members().collect() })
    }

    /// Элементы массива; `None` — не массив.
    pub(super) fn array(self) -> Option<impl Iterator<Item = Self>> {
        let is_array = self.raw().starts_with('[');
        is_array.then(|| self.walk(b']', |_| Ok(())).map(|(_, value)| value))
    }

    /// Строка; `None` — значение другого вида.
    pub(super) fn string(&self) -> Option<Cow<'a, str>> {
        self.raw().starts_with('"').then(|| decode(self.raw()))
    }

    /// Логическое значение.
    pub(super) fn boolean(&self) -> Option<bool> {
        self.raw().parse().ok()
    }

    /// Целое без дробной части и порядка. Длинная запись заменяется числом вне
    /// любых пределов: сравнениям этого хватает. `variant-v3.md`, раздел 3.
    pub(super) fn integer(&self) -> Option<i64> {
        let raw = self.raw();
        let digits = raw.strip_prefix('-').unwrap_or(raw);
        // Начинается с цифры или минуса — значит, число; дробь и порядок не годятся
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let far = if raw.starts_with('-') { i64::MIN } else { i64::MAX };
        Some(raw.parse().unwrap_or(far))
    }

    /// Отказ в байте `at` этого текста.
    fn error(&self, reason: Reason, at: usize) -> FileError {
        let place = locate(self.text.as_bytes(), at, path_to(self.text, at));
        FileError { reason, place: Some(place) }
    }

    /// Отказ в этом значении.
    pub(super) fn fail(&self, reason: Reason) -> FileError {
        self.error(reason, self.start)
    }
}

/// Скобка, внутри которой идёт проход: у объекта — текущий ключ, у массива —
/// номер элемента.
enum Level<'a> {
    Object { raw_key: &'a str, wants_key: bool },
    Array { index: usize },
}

/// Указатель RFC 6901 на значение или ключ, который начинается с байта `at`
/// проверенного текста. Один проход от начала.
fn path_to(text: &str, at: usize) -> String {
    let mut levels = Vec::new();
    let mut s = Scanner { text, at: 0 };
    while let Some(b) = s.peek() {
        let start = s.at;
        if b == b'"' {
            // Текст проверен: отказа здесь не бывает
            _ = s.string();
            if let Some(Level::Object { raw_key, wants_key: wants_key @ true }) = levels.last_mut()
            {
                (*raw_key, *wants_key) = (&text[start..s.at], false);
            }
        }
        if start >= at {
            break;
        }
        s.at = s.at.max(start + 1);
        match (b, levels.last_mut()) {
            (b'{', _) => levels.push(Level::Object { raw_key: "", wants_key: true }),
            (b'[', _) => levels.push(Level::Array { index: 0 }),
            (b'}' | b']', _) => _ = levels.pop(),
            (b',', Some(Level::Object { wants_key, .. })) => *wants_key = true,
            (b',', Some(Level::Array { index })) => *index += 1,
            _ => {}
        }
    }
    let step = |level| match level {
        Level::Object { raw_key, .. } => format!("/{}", escape(&decode(raw_key))),
        Level::Array { index } => format!("/{index}"),
    };
    levels.into_iter().map(step).collect()
}

/// Имя в указателе: обрезано, как в сообщениях, `~` и `/` заменены по RFC 6901.
fn escape(key: &str) -> String {
    quote(key).replace('~', "~0").replace('/', "~1")
}

impl<'a> Fields<'a> {
    /// Значение поля.
    pub(super) fn get(&self, key: &str) -> Option<Node<'a>> {
        self.members.iter().find(|m| m.key == key).map(|m| m.value)
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &Member<'a>> {
        self.members.iter()
    }

    /// Члены, чьих имён нет в `known`.
    pub(super) fn unknown(&self, known: &[&str]) -> impl Iterator<Item = &Member<'a>> {
        self.iter().filter(move |m| !known.contains(&m.key.as_ref()))
    }

    /// Отказ в поле `key`: место — значение поля, а если поля нет — начало
    /// объекта.
    pub(super) fn fail(&self, key: &str, reason: Reason) -> FileError {
        if let Some(value) = self.get(key) {
            return value.fail(reason);
        }
        let mut error = self.object.fail(reason);
        if let Some(place) = &mut error.place {
            place.path.push('/');
            place.path.push_str(&escape(key));
        }
        error
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value as Json;

    use super::*;

    fn root(text: &str) -> Node<'_> {
        verify(text).unwrap().0
    }

    /// Разбор совпал с `serde_json`: и ответ «верно ли», и строки, и состав.
    fn same_as_serde(text: &str) {
        let ours = verify(text);
        match serde_json::from_str::<Json>(text) {
            Ok(want) => {
                same_value(ours.unwrap_or_else(|i| panic!("{text:?}: отказ в {i}")).0, &want)
            }
            Err(_) => assert!(ours.is_err(), "{text:?}"),
        }
    }

    fn same_value(node: Node<'_>, want: &Json) {
        let text = node.raw();
        assert_eq!(serde_json::from_str::<Json>(text).unwrap(), *want);
        assert_eq!(node.string().as_deref(), want.as_str(), "{text}");
        assert_eq!(node.boolean(), want.as_bool(), "{text}");
        assert_eq!(node.array().is_some(), want.is_array());
        assert_eq!(node.object().is_some(), want.is_object());
        for (item, want) in
            node.array().into_iter().flatten().zip(want.as_array().into_iter().flatten())
        {
            same_value(item, want);
        }
        assert_eq!(node.array().map(Iterator::count), want.as_array().map(Vec::len));
        let fields = node.object();
        let members: Vec<_> = fields.iter().flat_map(Fields::iter).collect();
        // при повторе ключа serde_json хранит последнее значение
        for (i, m) in members.iter().enumerate() {
            if members[i + 1..].iter().all(|x| x.key != m.key) {
                same_value(m.value, &want[m.key.as_ref()]);
            }
        }
    }

    #[test]
    fn grammar_equals_serde_json_on_all_short_texts() {
        let alphabet = br#"{}[]",:\ue10-+. n"#;
        let mut text = Vec::new();
        for len in 0..=4 {
            for mut code in 0..alphabet.len().pow(len) {
                text.clear();
                for _ in 0..len {
                    text.push(alphabet[code % alphabet.len()]);
                    code /= alphabet.len();
                }
                same_as_serde(core::str::from_utf8(&text).unwrap());
            }
        }
    }

    #[test]
    fn grammar_equals_serde_json_on_chosen_texts() {
        let texts = [
            "true",
            "false",
            "null",
            "tru",
            "True",
            "nullx",
            "null null",
            " [1 , 2]\t\r\n",
            "[1,]",
            "[,1]",
            "{,}",
            "{\"a\":1,}",
            "{\"a\" 1}",
            "{\"a\":}",
            "{a:1}",
            "{1:1}",
            "[1}",
            "{\"a\":1]",
            "-0",
            "-0.0e-0",
            "01",
            "-01",
            "1.",
            ".5",
            "+1",
            "1e",
            "1e+",
            "1E+05",
            "1.5e-3",
            "-",
            "--1",
            "0x1",
            "1_0",
            "NaN",
            "-Infinity",
            "// \n1",
            "\u{FEFF}1",
            "\u{A0}1",
            "\u{B}1",
            "\u{C}1",
            "\"\n\"",
            "\"\t\"",
            "\"\u{1f}\"",
            "\"\u{7f}\u{85}\u{2028}\"",
            "\"\\x\"",
            "\"\\",
            "\"\\\"",
            "\"\\\\\"",
            "'a'",
            "\"\\u004\"",
            "\"\\u00g1\"",
            "\"\\u+041\"",
            "\"\\u0041\"",
            "\"\\U0041\"",
            r#""\" \\ \/ \b \f \n \r \t \u0000 \u00e9 \uFFFF \uD83D\uDE00!""#,
            r#""\ud83d""#,
            r#""\ud83dx""#,
            r#""\ud83d\n""#,
            r#""\ud83d\nde00""#,
            r#""\ud83dude00""#,
            r#""\ud83d\u0041""#,
            r#""\ud83d\ud83d\ude00""#,
            r#""\ude00""#,
            r#""\ude00\ud83d""#,
            r#""\ud83d\ude0""#,
            r#""\udbff\udfff\u0041""#,
            r#""\ud7ff\ue000""#,
            r#"{"\ud83d\ude00":"я\u044f","":{"":[[],{}]}}"#,
            r#"{"\udc00":1}"#,
            r#"{"$serde_json::private::Number":"x","b":[{"c":null}]}"#,
        ];
        texts.into_iter().for_each(same_as_serde);
        assert_eq!(root(r#""\u0041\ud83d\ude00\\u""#).string().unwrap(), "A\u{1F600}\\u");
    }

    #[test]
    fn stops_at_the_wrong_byte() {
        for (text, at) in [
            ("", 0),
            ("  ", 2),
            ("[1 2]", 3),
            ("{\"a\" 1}", 5),
            ("{\"a\":1,}", 7),
            ("{\"a\":1} x", 8),
            ("[\"a\nb\"]", 3),
            ("[\"ab\\q\"]", 5),
            ("[\"ab", 4),
            ("[\"ab\\u00x0\"]", 8),
            // одиночный суррогат: место — его обратная черта
            ("[\"ab\\ud800\"]", 4),
            ("[\"ab\\udc00\"]", 4),
            ("[\"ab\\ud800\\u0041\"]", 4),
            ("[1.x]", 3),
            ("[1ex]", 3),
            ("[-x]", 2),
        ] {
            assert_eq!(verify(text).err(), Some(at), "{text}");
        }
    }

    #[test]
    fn first_repeated_key_in_text_order() {
        let repeat = |text| verify(text).unwrap().1.map(|r| (r.key.into_owned(), r.at));
        let some = |k: &str, at| Some((k.to_owned(), at));
        assert_eq!(repeat(r#"{"a":1,"b":{"a":1},"c":[{"a":1},{"a":1}]}"#), None);
        assert_eq!(repeat(r#"{"a":1,"a":{"b":1,"b":2}}"#), some("a", 7));
        assert_eq!(repeat(r#"{"b":1,"a":{"c":1,"c":2},"b":2}"#), some("c", 18));
        assert_eq!(repeat(r#"{"z":1,"z":2,"a":1,"a":2,"z":3}"#), some("z", 7));
        assert_eq!(repeat(r#"{"z":1,"a":2,"a":1,"a":2,"z":3}"#), some("a", 13));
        assert_eq!(repeat(r#"[{"x":1},{"x":1,"\u0078":2}]"#), some("x", 16));
    }

    #[test]
    fn depth_is_counted_outside_strings() {
        assert_eq!(too_deep("[[]]", 2), None);
        assert_eq!(too_deep("[[]]", 1), Some(1));
        assert_eq!(too_deep("{[", 0), Some(0));
        assert_eq!(too_deep(r#"["[[\"[["]"#, 1), None);
        assert_eq!(too_deep(r#"["\\"[["#, 1), Some(5));
        assert_eq!(too_deep("[][][]{}", 1), None);
        // как у эталона: лишние закрывающие скобки счёт уменьшают
        assert_eq!(too_deep("]][[[", 1), None);
        assert_eq!(too_deep("]}{[[[", 1), Some(5));
        // вне строки обратная черта ничего не экранирует
        assert_eq!(too_deep("\\[[", 1), Some(2));
    }

    #[test]
    fn places() {
        let place = |data: &str, at| {
            let p = locate(data.as_bytes(), at, String::new());
            (p.line, p.column)
        };
        let text = "aя\r\nb\rc\n\nd";
        assert_eq!(place(text, 0), (1, 1));
        assert_eq!(place(text, 3), (1, 3));
        assert_eq!(place(text, 4), (1, 4));
        assert_eq!(place(text, 5), (2, 1));
        assert_eq!(place(text, 7), (3, 1));
        assert_eq!(place(text, 9), (4, 1));
        assert_eq!(place(text, 10), (5, 1));
        assert_eq!(place(text, 99), (5, 2));
        assert_eq!(place("\r", 1), (2, 1));
    }

    #[test]
    fn paths_are_json_pointers() {
        let text =
            r#" {"a/b~":[10,{"c":"x"}],"длинное имя поля, больше тридцати двух знаков":[7]}"#;
        let path = |part: &str| path_to(text, text.find(part).unwrap());
        assert_eq!(path("{\"a"), "");
        assert_eq!(path("[10"), "/a~1b~0");
        assert_eq!(path("10"), "/a~1b~0/0");
        assert_eq!(path("{\"c"), "/a~1b~0/1");
        assert_eq!(path("\"c"), "/a~1b~0/1/c");
        assert_eq!(path("\"x"), "/a~1b~0/1/c");
        assert_eq!(path("7"), "/длинное имя поля, больше тридцат…/0");
        // Поля нет: место — объект, путь — с именем поля
        let inner = root(r#"{"o":{"p":1}}"#).object().unwrap().get("o").unwrap().object().unwrap();
        let place = |key| inner.fail(key, Reason::NoRecords).place.unwrap();
        assert_eq!((place("q/").column, place("q/").path.as_str()), (6, "/o/q~1"));
        assert_eq!((place("p").column, place("p").path.as_str()), (11, "/o/p"));
    }

    #[test]
    fn integers_have_no_fraction_or_exponent() {
        for (text, want) in [
            ("3", Some(3)),
            ("-0", Some(0)),
            ("-12", Some(-12)),
            ("999999999999999999", Some(999_999_999_999_999_999)),
            ("99999999999999999999", Some(i64::MAX)),
            ("-99999999999999999999", Some(i64::MIN)),
            ("3.0", None),
            ("3e0", None),
            ("\"3\"", None),
            ("true", None),
            ("[3]", None),
        ] {
            assert_eq!(root(text).integer(), want, "{text}");
        }
    }

    #[test]
    fn check_value_wants_exactly_one_value() {
        let check = |t, d| check_value(t, d);
        for good in ["1", "\"a b\"", "[1, [2]]", "{\"a\" : 1}"] {
            assert_eq!(check(good, 2), Ok(()));
        }
        for bad in ["", " 1", "1 ", "1,2", "1, \"order\": \"R\"", "nul", "\"\\ud800\""] {
            assert_eq!(check(bad, 2), Err(Reason::NotJson), "{bad:?}");
        }
        assert_eq!(check("[[[]]]", 2), Err(Reason::TooDeep));
        let repeat = Reason::DuplicateKey { key: "a".into() };
        assert_eq!(check("{\"a\":1,\"a\":1}", 2), Err(repeat));
    }
}
