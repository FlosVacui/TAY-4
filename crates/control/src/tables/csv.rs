//! Запись CSV. Командная строка: «;» и точка на всех ОС (FR-CLI-017); кривые из
//! окна: знак выбирает человек (FR-OUT-020, М-I-012).

use super::number::shortest;

/// Десятичный знак и разделитель полей.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CsvFormat {
    decimal: char,
    separator: char,
}

impl CsvFormat {
    /// Командная строка: точка и «;». FR-CLI-017.
    pub const COMMAND_LINE: Self = Self { decimal: '.', separator: ';' };
    /// Кривые с десятичной запятой: разделитель «;». FR-OUT-020.
    pub const COMMA: Self = Self { decimal: ',', separator: ';' };
    /// Кривые с десятичной точкой: разделитель «,». FR-OUT-020.
    pub const DOT: Self = Self { decimal: '.', separator: ',' };
}

/// Таблица CSV: UTF-8, строка кончается LF. BOM добавляет вызывающий, если он
/// нужен.
#[derive(Clone, Debug)]
pub struct Csv {
    format: CsvFormat,
    text: String,
    is_start: bool,
}

impl Csv {
    /// Таблица с заголовком.
    #[must_use]
    pub fn new(format: CsvFormat, header: &[&str]) -> Self {
        let mut csv = Self { format, text: String::new(), is_start: true };
        header.iter().for_each(|name| csv.text(name));
        csv.end_row();
        csv
    }

    fn next(&mut self) {
        if !self.is_start {
            self.text.push(self.format.separator);
        }
        self.is_start = false;
    }

    /// Поле-число; нет значения, NaN и бесконечность — пустое поле. М-I-015.
    pub fn number(&mut self, x: Option<f64>) {
        self.next();
        let Some(s) = x.and_then(shortest) else { return };
        if self.format.decimal == '.' {
            self.text.push_str(&s);
        } else {
            self.text.push_str(&s.replace('.', &self.format.decimal.to_string()));
        }
    }

    /// Несколько полей-чисел подряд.
    pub fn numbers(&mut self, all: impl IntoIterator<Item = Option<f64>>) {
        all.into_iter().for_each(|x| self.number(x));
    }

    /// Поле-текст. Кавычки — только если без них строка разберётся иначе. Знак
    /// формулы в начале закрывает апостроф: Excel не примет подпись за формулу
    /// (FR-OUT-020).
    pub fn text(&mut self, s: &str) {
        self.next();
        let guard = if s.starts_with(['=', '+', '-', '@']) { "'" } else { "" };
        if s.contains([self.format.separator, '"', '\n', '\r']) {
            let body = s.replace('"', "\"\"");
            self.text.push_str(&format!("\"{guard}{body}\""));
        } else {
            self.text.push_str(guard);
            self.text.push_str(s);
        }
    }

    /// Конец строки.
    pub fn end_row(&mut self) {
        self.text.push('\n');
        self.is_start = true;
    }

    /// Готовый текст.
    #[must_use]
    pub fn finish(self) -> String {
        self.text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(format: CsvFormat) -> String {
        let mut csv = Csv::new(format, &["a", "b;c", "d,e"]);
        csv.number(Some(0.5));
        csv.number(None);
        csv.text("=1+\"x\"");
        csv.end_row();
        csv.number(Some(f64::NAN));
        csv.number(Some(-1000.0));
        csv.text("");
        csv.end_row();
        csv.finish()
    }

    #[test]
    fn m_i_012_separators_and_quotes() {
        let line = sample(CsvFormat::COMMAND_LINE);
        assert_eq!(line, "a;\"b;c\";d,e\n0.5;;\"'=1+\"\"x\"\"\"\n;-1e3;\n");
        assert_eq!(sample(CsvFormat::COMMA), line.replace("0.5", "0,5"));
        let dot = "a,b;c,\"d,e\"\n0.5,,\"'=1+\"\"x\"\"\"\n,-1e3,\n";
        assert_eq!(sample(CsvFormat::DOT), dot);
    }
}
