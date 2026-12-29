//! Файлы поиска минимума: `/min`, `/minreport`, `/mincurve`. FR-CLI-019;
//! тексты итога — М-G-011.

use tay4_api::problem::{MsgCode, Problem};
use tay4_api::{text, translate};
use tay4_control::Letter;
use tay4_control::minimum::table::{Remark, remarks};
use tay4_control::minimum::{Best, End, Range, Report, Skip};
use tay4_control::tables::minimum::{FieldError, Fields, skip_code};
use tay4_control::tables::number::shortest;
use tay4_control::tables::{Csv, CsvFormat, Minimum};

use crate::report::show;

/// Критерии: имя в CSV и слова.
const CRITERIA: [(&str, &str); 3] = [
    ("I1", "Интеграл от модуля ошибки I1"),
    ("I2", "Интеграл от квадрата ошибки I2"),
    ("treg", "Время регулирования tрег"),
];

/// Оговорка к поиску: код возврата задаёт только отказ.
pub(crate) enum Word {
    Say(String),
    Warn(String),
    Fail(String),
}

/// Почему поиск не начался — строкой.
pub(crate) fn refusal(e: &FieldError, fields: &Fields) -> String {
    let (msg, words) = translate::field_error(e, fields);
    let title = msg.map(|m: MsgCode| text::line(&Problem::new(m)) + " ").unwrap_or_default();
    format!("{title}{words}.")
}

/// Все варианты: `/min`.
pub(crate) fn variants(m: &Minimum) -> Vec<u8> {
    let header = ["n", "A", "B", "I1", "I2", "treg", "T", "code"];
    let mut csv = Csv::new(CsvFormat::COMMAND_LINE, &header);
    for row in m.rows() {
        let scores = row.scores();
        let value = |k: usize| scores.map(|s| s.values[k]);
        csv.text(&row.number.to_string());
        csv.numbers(row.letters);
        csv.numbers([value(0), value(1), value(2), scores.map(|s| s.horizon)]);
        csv.text(row.code());
        csv.end_row();
    }
    csv.finish().into_bytes()
}

/// Кривые e(t) лучших: `/mincurve`. Скачок — две строки с одним t.
pub(crate) fn curves(m: &Minimum) -> Vec<u8> {
    let mut csv = Csv::new(CsvFormat::COMMAND_LINE, &["criterion", "n", "t", "e"]);
    let best = m.report().best;
    for ((curve, best), (name, _)) in m.best_curves().into_iter().zip(best).zip(CRITERIA) {
        let (Some(curve), Some(best)) = (curve, best) else { continue };
        for (t, e) in curve.t.iter().zip(curve.column(0)) {
            csv.text(name);
            csv.text(&best.number.to_string());
            csv.numbers([Some(*t), Some(*e)]);
            csv.end_row();
        }
    }
    csv.finish().into_bytes()
}

/// Число так, как его ввели бы: A и B лучшего варианта переписывают в другие ключи.
fn plain(x: f64) -> String {
    shortest(x).unwrap_or_default()
}

/// «A = 2, B = 0.5» — только буквы схемы.
fn letters(m: &Minimum, values: [f64; 2]) -> String {
    let one = |(letter, x): (Letter, f64)| format!("{} = {}", letter.text(), plain(x));
    let both = [Letter::A, Letter::B].into_iter().zip(values);
    let used = both.zip(m.used()).filter(|(_, used)| *used);
    used.map(|(x, _)| one(x)).collect::<Vec<_>>().join(", ")
}

fn counts(report: &Report) -> String {
    format!("Просчитано вариантов: {} из {}", report.count, report.total)
}

fn best_line(m: &Minimum, best: &Best, k: usize) -> String {
    let (name, _) = CRITERIA[k];
    let (n, at) = (best.number, letters(m, best.letters));
    format!("Лучший по {name}: n = {n}, {at}, {name} = {}", show(best.scores.values[k]))
}

fn remark(m: &Minimum, r: &Remark) -> String {
    match r {
        Remark::Skipped { unstable, degenerate, uncounted } => {
            let parts = [
                ("неустойчивы или затухают слишком медленно", unstable),
                ("вырождение петли", degenerate),
                ("не посчитаны", uncounted),
            ];
            let shown = parts.iter().filter(|p| *p.1 > 0).map(|(w, n)| format!("{w} — {n}"));
            let shown = shown.collect::<Vec<_>>().join(", ");
            format!("Пропущено {}: {shown}", unstable + degenerate + uncounted)
        }
        Remark::OnlyAmongCounted => "Лучшие — среди посчитанных: среди непосчитанных вариантов \
                                     может быть лучший"
            .into(),
        Remark::TryCompat => {
            "Скользящий режим: посчитайте в режиме совместимости (-mode 1.1)".into()
        }
        Remark::CommonHorizon(slowest) if let Some(at) = m.report().cut => format!(
            "I1 и I2 всех вариантов посчитаны на отрезке [0; {}], длиннее не бывает. Вариант {} \
             за это время не затухает или едва успевает. Другой отрезок — задайте время \
             регулирования (-treg)",
            show(slowest.horizon),
            letters(m, at)
        ),
        Remark::CommonHorizon(slowest) => format!(
            "I1 и I2 всех вариантов посчитаны на отрезке [0; {}]. Он выбран по самому медленному \
             варианту: n = {}, {}. Другой отрезок — задайте время регулирования (-treg)",
            show(slowest.horizon),
            slowest.number,
            letters(m, slowest.letters)
        ),
        Remark::OwnHorizons => "I1 и I2 каждого варианта посчитаны на своём отрезке [0; T], и \
                                сравнивать их нельзя. Чтобы отрезок был один, задайте время \
                                регулирования (-treg) или считайте в основном режиме"
            .into(),
    }
}

/// Причина пропуска словами: М-G-009.
fn skip(reason: Skip) -> String {
    match reason {
        // Порог — не 0, а −0,03: М-G-004
        Skip::Unstable => "неустойчив или затухает медленнее 0.03 1/с".into(),
        Skip::OnThreshold => "на пороге устойчивости: погрешность корней больше запаса".into(),
        Skip::NoRoots => "корни не посчитаны".into(),
        Skip::NodeOutOfRange => "узел вне диапазона чисел".into(),
        Skip::DegenerateLoop(_) if reason.is_degenerate() => "вырождение петли R и G".into(),
        Skip::DegenerateLoop(_) => "мгновенная петля через N".into(),
        Skip::DelayBelowStep => "запаздывание в G меньше разрешения шага".into(),
        Skip::Process(halt) => {
            let words = text::line(&translate::halt(halt));
            // Совет о режиме 1.1 — отдельной строкой
            words.split([':', '.']).next().unwrap_or_default().to_lowercase()
        }
        _ => "нет слов для причины".into(),
    }
}

/// Строки для журнала и вывода ошибок.
pub(crate) fn words(m: &Minimum, fields: &Fields, is_stopped: bool) -> Vec<Word> {
    let report = m.report();
    let mut out = vec![Word::Say(counts(&report))];
    out.extend(translate::field_warnings(m, fields).into_iter().map(Word::Warn));
    let best = report.best.iter().enumerate();
    out.extend(best.filter_map(|(k, b)| Some(Word::Say(best_line(m, b.as_ref()?, k)))));
    if let Some((n, e)) = &report.failure {
        let why = text::line(&translate::search(e));
        out.push(Word::Fail(format!("счёт прерван на варианте n = {n}: {why}")));
    } else if !is_stopped {
        out.extend(translate::nothing_counted(&report).map(|p| Word::Fail(text::line(&p))));
    }
    out.extend(remarks(&report).iter().map(|r| match r {
        Remark::CommonHorizon(_) | Remark::Skipped { .. } => Word::Say(remark(m, r)),
        _ => Word::Warn(remark(m, r)),
    }));
    out.extend(notes(&report).into_iter().map(Word::Warn));
    out.extend(doubts(&report).into_iter().map(Word::Warn));
    out
}

/// Лучшие варианты, чьи кривые разошлись с проверочным расчётом.
fn doubts(report: &Report) -> Vec<String> {
    translate::doubtful_best(report).iter().map(text::line).collect()
}

/// Замечания о посчитанных вариантах.
fn notes(report: &Report) -> Vec<String> {
    let n = report.notes;
    let all = [
        (n.step_unchecked, "корни не найдены, шаг счёта не проверен"),
        (n.short_pulses, "импульс воздействия короче шага счёта"),
        (n.rounding, "воздействия вычитаются, точность y снижена"),
    ];
    let known = all.into_iter().filter(|x| x.0 > 0);
    known.map(|(count, why)| format!("вариантов с оговоркой «{why}»: {count}")).collect()
}

fn range_line(letter: Letter, range: Option<&Range>, only: f64) -> String {
    let name = letter.text();
    match range {
        Some(r) => {
            format!("{name} от {} до {} с шагом {}", r.from.text(), r.to.text(), r.step.text())
        }
        None => format!("{name} = {}", plain(only)),
    }
}

/// Итог: `/minreport`.
pub(crate) fn report(m: &Minimum, fields: &Fields) -> String {
    let r = m.report();
    let mut out = String::from("Поиск минимума\n");
    let mut line = |s: &str| {
        out.push_str(s);
        out.push('\n');
    };
    let number = if r.criteria == 3 { "трём" } else { "двум" };
    line(&format!("Качество процесса оценивается по {number} критериям"));
    for (k, (_, words)) in CRITERIA.iter().take(r.criteria).enumerate() {
        line(&format!("{}. {words}", k + 1));
    }
    if r.criteria == 2 {
        line(&format!("Время регулирования задано: {} с", fields.settling.text()));
    }
    line("");
    line(&counts(&r));
    let ranges = [(Letter::A, &fields.a), (Letter::B, &fields.b)];
    let first = m.rows().next().map_or([None; 2], |row| row.letters);
    for (((letter, range), used), only) in ranges.into_iter().zip(m.used()).zip(first) {
        if used {
            line(&range_line(letter, range.as_ref(), only.unwrap_or(f64::NAN)));
        }
    }
    line("Нумерация вариантов от 0, при каждом B — перебор по всем A");
    translate::field_warnings(m, fields).iter().for_each(|s| line(s));
    if !r.complete {
        line(&match r.last_done {
            Some([i, j]) => {
                format!("Счёт прерван. Последний посчитанный вариант: {i} по A, {j} по B")
            }
            None => "Счёт прерван до первого посчитанного варианта".to_owned(),
        });
    }
    if let Some((n, e)) = &r.failure {
        line(&format!("Прервал вариант n = {n}: {}", text::line(&translate::search(e))));
    }
    // Прервал человек — «ни один не просчитан» сказало бы, что считать было нечего
    if let Some(p) = translate::nothing_counted(&r).filter(|_| r.complete || r.failure.is_some()) {
        line(&text::line(&p));
    }
    for one in remarks(&r) {
        line(&remark(m, &one));
        if matches!(one, Remark::Skipped { .. }) {
            for s in &r.skipped {
                let (code, words) = (skip_code(s.reason), skip(s.reason));
                line(&format!("  {code}: {words} — {}, первый n = {}", s.count, s.first));
            }
        }
    }
    notes(&r).iter().for_each(|s| line(s));
    doubts(&r).iter().for_each(|s| line(s));
    for (k, best) in r.best.iter().enumerate() {
        let Some(best) = best else { continue };
        line("");
        line(&best_line(m, best, k));
        let [i1, i2, settling] = best.scores.values.map(show);
        let horizon = show(best.scores.horizon);
        line(&format!("  I1 = {i1}, I2 = {i2}, tрег = {settling} на отрезке [0; {horizon}]"));
        for (letter, edge) in [Letter::A, Letter::B].into_iter().zip(best.edge) {
            if let Some(edge) = edge {
                let end = if edge == End::First { "начале" } else { "конце" };
                let name = letter.text();
                line(&format!("  {name} — в {end} диапазона: минимум может лежать за ним"));
            }
        }
        if let Some(rival) = best.rival.filter(|r| r.close) {
            let n = rival.number;
            line(&format!("  Вариант n = {n} не хуже в пределах ошибки счёта"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tay4_control::{Halt, LoopReason};

    /// У каждой причины свои слова, и они не зовут пропущенный вариант
    /// неустойчивым зря.
    #[test]
    fn skip_words() {
        let all = [
            Skip::Unstable,
            Skip::OnThreshold,
            Skip::NoRoots,
            Skip::NodeOutOfRange,
            Skip::DegenerateLoop(LoopReason::DegenerateLoop),
            Skip::DegenerateLoop(LoopReason::NonlinearLoop),
            Skip::DelayBelowStep,
            Skip::Process(Halt::StepBudget),
            Skip::Process(Halt::Sliding),
            Skip::Process(Halt::Overflow),
        ];
        let words = all.map(skip);
        let different: std::collections::HashSet<_> = words.iter().collect();
        assert_eq!(different.len(), all.len());
        assert_eq!(words[0], "неустойчив или затухает медленнее 0.03 1/с");
        assert!(words[1].starts_with("на пороге устойчивости: "));
        assert!(words.iter().skip(1).all(|w| !w.contains("неустойчив") && !w.is_empty()));
        assert_eq!(words[7], "достигнут предел числа шагов");
    }
}
