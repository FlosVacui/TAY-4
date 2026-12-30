//! Тексты файлов `/quality` и `/tf`, сводка журнала, справка. FR-CLI-003,
//! FR-CLI-012, FR-CLI-013, FR-CLI-015.

use tay4_api::formula::{FormulaStyle, write};
use tay4_api::number::Lang;
use tay4_api::reply::FormulaId;
use tay4_api::request::{
    self, BlockOrder, CalcMode, CalcParams, ElementInput, JobRequest, OpenAt, Study, SystemInput,
};
use tay4_api::run::{Outcome, Sink};
use tay4_api::{Envelope, Problem, StudyResult, reply::Chunk, text, translate};
use tay4_control::process::Sensitivity;
use tay4_control::tables::number::significant;
use tay4_control::tables::{Quality, RootSet, Session, StepNote, TableError};
use tay4_control::{Letter, Mode, Opening, Position, Value};
use tay4_core::cancel::Cancel;
use tay4_core::freq::{Absence, Found, Outcome as Search, PointCode, Range};
use tay4_core::quality::{Basis, Estimate, Indicator, Missing, RootQuality};
use tay4_core::roots::{Roots, Side};
use tay4_core::routh::Stability;
use tay4_core::tf::Trust;

/// Значащих цифр у показателя: столько же в сценариях UC.
const DIGITS: usize = 5;

/// Показатель числом. Конечность проверило ядро.
pub(crate) fn show(x: f64) -> String {
    significant(x, DIGITS).unwrap_or_default()
}

pub(crate) fn opening(o: Opening) -> &'static str {
    match o {
        Opening::H => "h",
        Opening::X => "x",
    }
}

/// Сводка о корнях для журнала. FR-CLI-003.
pub(crate) fn roots(session: &Session, r: &RootSet) -> Vec<String> {
    let count = |r: &Roots| r.as_slice().len();
    let (right, axis) = (r.closed.count(Side::Right), r.closed.count(Side::Axis));
    let verdict = if right > 0 {
        format!("неустойчива (корней справа от мнимой оси: {right})")
    } else if axis > 0 {
        format!("на границе устойчивости (корней на мнимой оси: {axis})")
    } else {
        "устойчива".to_owned()
    };
    let mut lines = vec![
        format!(
            "Порядок системы {}, размыкание в точке {}",
            session.linear().order(),
            opening(session.setup().opening)
        ),
        format!(
            "Разомкнутая система: полюсов {} (справа от оси {}, на оси {}), нулей {}",
            count(&r.poles),
            r.poles.count(Side::Right),
            r.poles.count(Side::Axis),
            count(&r.zeros)
        ),
        format!("Замкнутая система: корней {}, {verdict}", count(&r.closed)),
    ];
    lines.extend(linear_only(session));
    let all = [&r.closed, &r.poles, &r.zeros].into_iter().flat_map(|r| r.as_slice());
    let doubtful = all.filter(|r| r.doubtful).count();
    if doubtful > 0 {
        lines.push(format!("Кратные или близкие корни ({doubtful}): их точность снижена"));
    }
    lines
}

/// Корни и частоты нелинейной системы — это её линейная часть. FR-SCH-021.
pub(crate) fn linear_only(session: &Session) -> Option<String> {
    let nonlinear = session.variant().is_nonlinear();
    nonlinear.then(|| "Система нелинейна: корни и частоты — линейной части, без N".to_owned())
}

/// Оговорка к процессу.
pub(crate) fn step_note(note: &StepNote) -> String {
    match note {
        StepNote::Sensitive { from, error } => {
            text::line(&translate::doubt(&Sensitivity { from: *from, error: *error }))
        }
        StepNote::DefaultDuration => "корни не найдены, длительность взята 10 с".into(),
        StepNote::StepUnchecked => {
            "корни не найдены: расхождение кривой может быть ошибкой шага".into()
        }
        StepNote::ShortPulses(list) => {
            let list: Vec<_> = list.iter().map(ToString::to_string).collect();
            format!("импульсы короче шага счёта: {}", list.join(", "))
        }
        _ => "есть оговорка к процессу".into(),
    }
}

/// Почему показателя нет. Слова — из текстов CONTROL 2 и М-K-097.
fn missing(reason: Missing) -> &'static str {
    match reason {
        Missing::TooFewPoints => "мало точек",
        Missing::TimeNotIncreasing => "время не возрастает",
        Missing::NotFinite => "число вне диапазона",
        Missing::NearZero => "установившееся значение близко к нулю",
        Missing::Unstable => "система неустойчива, установившегося значения нет",
        Missing::Interrupted => "процесс не досчитан",
        Missing::LateExit | Missing::Drift | Missing::Departing => "процесс не установился",
        Missing::LevelNotReached => "процесс не дошёл до 90 % установившегося значения",
        Missing::NoOvershoot => "нет: процесс не превышает установившееся значение",
        Missing::MaximumAtEdge => "наибольшее значение — на краю окна",
        Missing::Nonlinear => "система нелинейна, точного предела нет",
        Missing::NoInputLimit => "воздействие не стремится к постоянному значению",
        Missing::ZeroReference => "задание стремится к нулю",
        Missing::NoRoots => "корней нет",
        Missing::NoLeftRoots => "слева от мнимой оси корней нет",
        Missing::NoOscillation => "нет: колебаний нет",
        Missing::NoCrossing => "корни не пересекают мнимую ось",
        Missing::BoundaryAtEdge => "граница на краю диапазона",
        Missing::Unresolved => "пересечение не определено, нужен меньший шаг",
        Missing::UndampedPair => "пара корней не сходит с мнимой оси",
        Missing::NotOnCurve => "точка не лежит на кривой",
        Missing::Unreliable => "кривая гарантирована не до конца окна",
    }
}

fn absence(reason: Absence) -> &'static str {
    match reason {
        Absence::NotFound => "нет в диапазоне",
        Absence::BelowUnity => "нет: модуль всюду меньше 1",
        Absence::AboveUnity => "нет: модуль всюду больше 1",
        Absence::OnlyInJump => "нет: уровень проходится только скачком фазы",
        Absence::Untrusted => "значения диапазона недостоверны",
        Absence::ZeroAtOrigin => "нет: модуль при ω = 0 равен нулю",
        Absence::PoleAtOrigin => "нет: полюс при ω = 0",
        Absence::Unbounded => "нет: полюс на мнимой оси, модуль не ограничен",
    }
}

fn point(code: PointCode) -> &'static str {
    match code {
        PointCode::Pole => "полюс на этой частоте",
        PointCode::ZeroModulus => "модуль равен нулю",
        PointCode::Undetermined => "значение меньше ошибки счёта",
        PointCode::DelayOverflow | PointCode::Overflow => "число больше предела",
    }
}

fn refusal(e: &TableError) -> String {
    text::line(&translate::table(e))
}

/// Строки раздела: «название = значение» или «название: причина».
struct Section(String);

impl Section {
    fn new(title: &str) -> Self {
        Self(format!("{title}\n"))
    }

    fn line(&mut self, s: &str) {
        self.0.push_str(s);
        self.0.push('\n');
    }

    fn put(&mut self, name: &str, value: Result<String, &str>) {
        match value {
            Ok(v) => self.line(&format!("{name} = {v}")),
            Err(why) => self.line(&format!("{name}: {why}")),
        }
    }

    /// Ответ поиска; `values` — строки найденного.
    fn search<T>(&mut self, name: &str, o: &Search<T>, values: impl FnOnce(&mut Self, &T)) {
        match &o.found {
            Found::At(x) => values(self, x),
            Found::Interval { from, to } => {
                self.line(&format!("{name}: любая частота от {} до {}", show(*from), show(*to)))
            }
            Found::None(why) => self.put(name, Err(absence(*why))),
        }
        if !o.is_complete() {
            let gaps: Vec<_> =
                o.gaps.iter().map(|g| format!("{}…{}", show(g.from), show(g.to))).collect();
            self.line(&format!("  поиск неполный, не проверено: {}", gaps.join(", ")));
        }
    }
}

fn doubt(trust: Trust) -> &'static str {
    if trust == Trust::Reliable { "" } else { " (значение недостоверно)" }
}

fn estimate(e: Indicator<Estimate>) -> Result<String, &'static str> {
    e.map(|e| show(e.value) + if e.doubtful { " (?)" } else { "" }).map_err(missing)
}

fn frequency_section(q: &Quality, range: Range) -> Section {
    let mut s = Section::new(&format!(
        "Частотные показатели (ω от {} до {})",
        show(range.from()),
        show(range.to())
    ));
    match &q.frequency.margins {
        Err(e) => s.line(&format!("не посчитаны: {}", refusal(e))),
        Ok(m) => {
            s.search("Частота среза", &m.cut, |s, c| {
                s.put("Частота среза ωс", Ok(show(c.omega)));
                let margin = c.phase_margin().map(|x| show(x) + "°" + doubt(c.phase.trust));
                s.put("Запас по фазе", margin.map_err(point));
            });
            s.search("Критическая частота", &m.critical, |s, c| {
                s.put("Критическая частота ω180", Ok(show(c.omega)));
                let margin = show(c.gain_margin()) + " дБ" + doubt(c.trust);
                s.put("Запас по амплитуде", Ok(margin));
            });
        }
    }
    match &q.frequency.peak {
        Err(e) => s.line(&format!("АЧХ замкнутой системы не посчитана: {}", refusal(e))),
        Ok(p) => s.search("Показатель колебательности M", p, |s, p| {
            let ratio = p.ratio.map(|m| show(m) + doubt(p.trust));
            s.put("Показатель колебательности M", ratio.ok_or("нет: модуль при ω = 0 равен нулю"));
            s.put("Наибольший модуль АЧХ", Ok(show(p.value) + doubt(p.trust)));
            if p.omega > 0.0 {
                s.put("Резонансная частота ωр", Ok(show(p.omega)));
            } else {
                s.put("Резонансная частота ωр", Err("нет: наибольший модуль при ω = 0"));
            }
        }),
    }
    if let Ok(b) = &q.frequency.bandwidth {
        s.search("Полоса пропускания", b, |s, w| {
            s.put("Полоса пропускания ωп", Ok(show(*w)))
        });
    }
    s
}

fn step_section(q: &Quality, band: f64) -> Section {
    let mut s = Section::new("Показатели переходной характеристики");
    let r = match &q.step {
        Err(e) => {
            s.line(&format!("не посчитаны: {}", refusal(e)));
            return s;
        }
        Ok(r) => r,
    };
    let k = &r.quality;
    // Момент — здесь же: строка с причиной может стоять отдельно от замечаний
    let until = r.sensitivity.map_or(String::new(), |s| {
        let from = significant(s.from, 3).unwrap_or_default();
        format!("{}, а до t = {from} с", missing(Missing::Unreliable))
    });
    let why = |m| if m == Missing::Unreliable { until.as_str() } else { missing(m) };
    let indicator = |s: &mut Section, name: &str, value: Indicator, unit: &str| {
        s.put(name, value.map(|x| show(x) + unit).map_err(why));
    };
    indicator(&mut s, "Установившееся значение y∞", k.y_inf, "");
    if k.basis == Some(Basis::Tail) {
        s.line("  y∞ — среднее последних 5 % узлов: точного предела нет");
    }
    indicator(&mut s, "Установившаяся ошибка ε", r.error, " %");
    indicator(&mut s, "Максимальное значение yмакс", k.y_max, "");
    indicator(&mut s, "Перерегулирование σ", k.overshoot, " %");
    if k.by_window {
        s.line("  σ и yмакс — по окну: процесс не установился");
    }
    indicator(&mut s, "Время первого максимума tм", k.peak_time, "");
    indicator(&mut s, "Время нарастания tн (10–90 %)", k.rise_time, "");
    indicator(&mut s, &format!("Время регулирования tр (±{} %)", show(band)), k.settling_time, "");
    s.put("Число колебаний N", k.oscillations.map(|n| n.to_string()).map_err(why));
    s
}

fn root_section(q: &Result<RootQuality, TableError>) -> Section {
    let mut s = Section::new("Корни характеристического многочлена");
    match q {
        Err(e) => s.line(&format!("не посчитаны: {}", refusal(e))),
        Ok(r) => {
            s.line(match r.stability {
                Ok(Stability::Stable) => "Система устойчива",
                Ok(Stability::Boundary) => "Система на границе устойчивости",
                Ok(Stability::Unstable(_)) => "Система неустойчива",
                Err(_) => "Корней нет",
            });
            s.put("Степень устойчивости η", estimate(r.eta));
            s.put("Колебательность μ", estimate(r.mu));
            s.put("Затухание за период ψ", estimate(r.psi));
        }
    }
    s
}

/// Файл `/quality` и для журнала — что не посчитано и почему.
pub(crate) fn quality(
    session: &Session,
    q: &Quality,
    range: Range,
    band: f64,
) -> (String, Vec<(&'static str, TableError)>) {
    let sections = [frequency_section(q, range), step_section(q, band), root_section(&q.roots)];
    let refused = [
        ("частота среза и запасы", q.frequency.margins.as_ref().err()),
        ("АЧХ замкнутой системы", q.frequency.peak.as_ref().err()),
        ("переходная характеристика", q.step.as_ref().err()),
        ("корни", q.roots.as_ref().err()),
    ];
    let refused = refused.into_iter().filter_map(|(name, e)| Some((name, e?.clone()))).collect();
    let head = linear_only(session).map_or_else(String::new, |s| s + "\n\n");
    (head + &sections.map(|s| s.0).join("\n"), refused)
}

/// Счёт формул короткий: его события не нужны.
struct Quiet;

impl Sink for Quiet {
    fn begin(&mut self, _: Envelope<StudyResult>) {}
    fn progress(&mut self, _: u32, _: u32) {}
    fn chunk(&mut self, _: Envelope<Chunk>) {}
}

fn request(session: &Session) -> JobRequest {
    let (v, setup) = (session.variant(), session.setup());
    let element = |p: Position| {
        let r = v.selected(p);
        ElementInput {
            position: p.into(),
            kind: r.kind().into(),
            params: r.params().iter().map(|x: &Value| x.text().to_owned()).collect(),
            formula: (!r.formula().is_empty()).then(|| r.formula().to_owned()),
        }
    };
    let letter = |l| Some(v.letters.get(l).text().to_owned()).filter(|t| !t.is_empty());
    JobRequest {
        system: SystemInput {
            order: match v.order().unwrap_or_default() {
                tay4_control::BlockOrder::RN => BlockOrder::R,
                tay4_control::BlockOrder::NR => BlockOrder::N,
            },
            elements: Position::ALL.map(element).into(),
            letters: request::Letters {
                a: letter(Letter::A),
                b: letter(Letter::B),
                c: letter(Letter::C),
                d: letter(Letter::D),
            },
            random_seed: v.random_seed.unwrap_or(0),
        },
        calc: CalcParams {
            mode: match setup.mode {
                Mode::Main => CalcMode::Main,
                Mode::Compat11 => CalcMode::Compat11,
            },
            pade: setup.pade.order(),
            step: "0.01".into(),
            digits: 6,
            history_mb: 256,
        },
        study: Study::TransferFunctions {
            open: match setup.opening {
                Opening::H => OpenAt::H,
                Opening::X => OpenAt::X,
            },
        },
        draft: false,
    }
}

/// Файл `/tf`. FR-CLI-013.
pub(crate) fn functions(session: &Session, cancel: &dyn Cancel) -> Result<String, Problem> {
    let done = tay4_api::run(&Envelope::new(request(session)), &mut Quiet, cancel);
    let result = match done {
        Outcome::Done(r) => r.meta,
        Outcome::Cancelled(_) => return Err(translate::interrupted()),
        Outcome::Failed(p, _) => return Err(p),
    };
    let setup = session.setup();
    let mut out = format!(
        "Передаточные функции, размыкание в точке {}, порядок системы {}\n",
        opening(setup.opening),
        session.linear().order()
    );
    if session.linear().links().iter().any(|l| l.delay() != 0.0) {
        out += &format!(
            "У звеньев запаздывание точное; в Wраз, Φ и D оно заменено дробью Паде порядка {}\n",
            setup.pade.order()
        );
    }
    for (title, style) in [("Обычный текст", FormulaStyle::Text), ("LaTeX", FormulaStyle::Latex)]
    {
        out += &format!("\n{title}\n");
        for f in &result.formulas {
            let (plain, latex) = name(f.id);
            let name = if style == FormulaStyle::Latex { latex } else { plain };
            let body = write(&f.node, style, Lang::En).ok_or_else(Problem::internal)?;
            out += &format!("{name} = {body}\n");
        }
    }
    Ok(out)
}

fn name(id: FormulaId) -> (&'static str, &'static str) {
    match id {
        FormulaId::LinkW => ("W(p)", "W(p)"),
        FormulaId::LinkR => ("R(p)", "R(p)"),
        FormulaId::LinkH => ("H(p)", "H(p)"),
        FormulaId::LinkG => ("G(p)", "G(p)"),
        FormulaId::Open => ("Wраз(p)", "W_{\\text{раз}}(p)"),
        FormulaId::Closed => ("Φ(p)", "\\Phi(p)"),
        FormulaId::Characteristic => ("D(p)", "D(p)"),
        FormulaId::StepResponse => ("h(t)", "h(t)"),
    }
}

/// Справка. FR-CLI-015.
pub(crate) const HELP: &str = "\
ТАУ-4: CONTROL, расчёт без окна.

  control-cli -calc ФАЙЛ [результаты] [параметры]

Ключ начинается с «-» или «--», на Windows ещё и с «/»; регистр не важен.
Значение — следующий аргумент или после «=»: -A 2, -A=2.

Вариант
  -calc ФАЙЛ       вариант: .json или .vrt, обязателен
  -A Х … -D Х      значения букв; без ключа — из варианта, иначе 0
  -order R|N       порядок блоков R и N; без ключа — из варианта, иначе R

Результаты
  -bode ФАЙЛ       ЛАЧХ и ЛФЧХ разомкнутой системы: lg_w;w;L_dB;phi_deg;code
  -nyquist ФАЙЛ    АФХ разомкнутой системы: w;re;im;code
  -ach ФАЙЛ        АЧХ замкнутой системы: w;A;code
  -step ФАЙЛ       процесс от нулевого состояния: t;y;dy_dt
  -roots ФАЙЛ      корни: type;n;re;im (closed, open_pole, open_zero)
  -quality ФАЙЛ    показатели: частотные, переходной характеристики, корней
  -tf ФАЙЛ         передаточные функции текстом и в LaTeX
  -tab ФАЙЛ        таблицы корней и частот в виде Control.tab, Windows-1251;
                   таблицы поиска минимума в нём нет
  -min ФАЙЛ        поиск минимума, все варианты: n;A;B;I1;I2;treg;T;code
  -minreport ФАЙЛ  его итог: лучшие по каждому критерию, пропуски, отрезок
  -mincurve ФАЙЛ   кривые e(t) лучших вариантов: criterion;n;t;e
  -log ФАЙЛ        журнал; без ключа сообщения идут на консоль

Параметры
  -openpt h|x      точка размыкания (h)
  -pade N          порядок дроби Паде: 2, 4, 6, 8, 10 (4)
  -mode main|1.1   режим: основной или методы CONTROL 1.1 (main)
  -wmin Х -wmax Х  диапазон частот (0.01 и 100; у -quality — 1e-4 и 1e4)
  -points N        число частот, 2…1000000 (400)
  -tmax Х          длина процесса, с (по корням; 10 у нелинейной системы)
  -tpoints N       число шагов выдачи процесса, 10…2000000 (2000)
  -band Х          полоса времени регулирования, % (5)
  -arange ОТ:ДО:ШАГ  значения A для поиска минимума: -arange 0:10:0.5
  -brange ОТ:ДО:ШАГ  значения B; буква без диапазона стоит на своём значении
  -treg Х          время регулирования для поиска, с (по корням; у нелинейной
                   системы нужно задать)
  -threads N       потоков счёта, 1…256 (по числу ядер); числа не меняются
  -force           заменять существующие файлы; без ключа это отказ. Файл
                   варианта не заменяется никогда
  -append          дописать таблицы в конец файла -tab; другой файл — отказ
  -dos             буквы таблиц -tab в кодировке CP866
  -date ТЕКСТ      дата в файле -tab: 2026-12-31 23:59:59 (местное время)
  -help, -h, -?    эта справка

CSV: разделитель «;», десятичная точка, UTF-8 без BOM. Числа записаны так, что
читаются обратно без потери. Пустое поле — значения нет, причина — в столбце
code: pole, zeroModulus, undetermined, overflow. Коды phaseUnreliable и
modulusUnreliable стоят у чисел, которым нельзя верить.

Поиск минимума: не больше 1000000 вариантов и 10001 значения буквы. У
пропущенного варианта поля пусты, причина — в столбце code: unstable,
degenerateLoop, notCounted (счёт прерван) и другие, словами — в -minreport.

Excel: «Данные» → «Из текста/CSV», десятичный разделитель — точка. Иначе русский
Excel может принять 1.5 за дату.

PowerShell: значение — через пробел (-A 2.5), а не через «=». Захват вывода:
[Console]::OutputEncoding = [Text.Encoding]::UTF8. Для скриптов — ключ -log.

Коды возврата: 0 — готово; 1 — неверные аргументы; 2 — вариант не прочитан;
3 — система не собирается или расчёт не удался; 4 — файл не записан. Ошибок
несколько — возвращается первый код.

Программа консольная: скрипт дожидается её конца и получает код возврата.
Ctrl+C останавливает счёт; готовые файлы остаются.";

#[cfg(test)]
mod tests {
    use tay4_core::freq::{Cause, Gap};

    use super::*;

    /// У каждой причины есть слова, и причины друг друга не повторяют. «Не
    /// установился» — одно сообщение на три признака, как в CONTROL 2.
    #[test]
    fn every_reason_has_words() {
        let words: std::collections::HashSet<_> = Missing::ALL.map(missing).into();
        assert_eq!(words.len(), Missing::ALL.len() - 2);
        let all = [
            Absence::NotFound,
            Absence::BelowUnity,
            Absence::AboveUnity,
            Absence::OnlyInJump,
            Absence::Untrusted,
            Absence::ZeroAtOrigin,
            Absence::PoleAtOrigin,
            Absence::Unbounded,
        ];
        let words: std::collections::HashSet<_> = all.map(absence).into();
        assert_eq!(words.len(), all.len());
        let codes = [PointCode::Pole, PointCode::ZeroModulus, PointCode::Undetermined];
        let codes = codes.into_iter().chain([PointCode::Overflow, PointCode::DelayOverflow]);
        assert!(codes.map(point).all(|s| !s.is_empty()));
    }

    #[test]
    fn step_notes_in_words() {
        let sensitive = |error| step_note(&StepNote::Sensitive { from: 1.5, error });
        assert_eq!(
            sensitive(Some(0.25)),
            "Кривая гарантирована до t = 1.5 с. Дальше второй, более точный расчёт расходится с \
             ней на 0.25: система усиливает малые ошибки счёта. После этого момента судите о \
             характере процесса, а не о числах."
        );
        assert!(sensitive(None).starts_with("Кривая проверена до t = 1.5 с."));
        let pulses = StepNote::ShortPulses(vec![Position::InF, Position::InZ]);
        assert_eq!(step_note(&pulses), "импульсы короче шага счёта: f, z");
        assert!(step_note(&StepNote::DefaultDuration).contains("10 с"));
        assert!(step_note(&StepNote::StepUnchecked).contains("ошибкой шага"));
    }

    /// Неполный поиск назван рядом с ответом, совпадение на участке — тоже.
    #[test]
    fn search_answers() {
        let text = |found, gaps| {
            let mut s = Section::new("Р");
            s.search("Срез", &Search { found, gaps }, |s, x: &f64| s.put("ωс", Ok(show(*x))));
            s.0
        };
        assert_eq!(text(Found::At(2.0), vec![]), "Р\nωс = 2\n");
        let gap = Gap { from: 1.0, to: 3.0, cause: Cause::Unresolved };
        let partial = "Р\nωс = 2\n  поиск неполный, не проверено: 1…3\n";
        assert_eq!(text(Found::At(2.0), vec![gap]), partial);
        let interval = Found::Interval { from: 0.5, to: 4.0 };
        assert_eq!(text(interval, vec![]), "Р\nСрез: любая частота от 0.5 до 4\n");
        assert_eq!(text(Found::None(Absence::NotFound), vec![]), "Р\nСрез: нет в диапазоне\n");
    }
}
