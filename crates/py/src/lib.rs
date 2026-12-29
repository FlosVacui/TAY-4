//! Модуль Python `tay4`: вариант из файла или из кода, корни, Раус, частотные
//! характеристики, процесс, показатели.
//!
//! Числа считает тот же [`tay4_control::tables::Session`], что и командная
//! строка: они совпадают до бита. Ряды — `array.array('d')`: их без копии берёт
//! `numpy.asarray`. Значения, которого нет, — `nan` в ряду и код причины рядом
//! или `None` и причина в `missing`. Отказ — исключение [`Error`] с номером
//! сообщения.

mod minimum;
mod quality;

use core::ffi::CStr;
use core::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use pyo3::exceptions::{PyKeyboardInterrupt, PyMemoryError, PyUserWarning, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyComplex, PyDict, PyList};
use tay4_api::problem::{MsgCode, Problem, ReasonCode};
use tay4_api::{text, translate};
use tay4_control::files;
use tay4_control::tables::number::shortest;
use tay4_control::tables::{Nodes, PointNote, Session, Setup, StepNote, StepPlan, TableError};
use tay4_control::value::MAX_VALUE_LEN;
use tay4_control::variant::MAX_PARAMS;
use tay4_control::{
    BlockOrder, Letter, LetterValues, Mode, NumberText, Opening, Position, Scalar, Value,
};
use tay4_core::cancel::Cancel;
use tay4_core::freq::Range;
use tay4_core::pade::PadeOrder;
use tay4_core::poly::RBig;
use tay4_core::quality::Band;
use tay4_core::roots::Roots;

pyo3::create_exception!(
    tay4,
    Error,
    pyo3::exceptions::PyException,
    "Отказ расчёта. msg — номер сообщения каталога («MSG-007») или None, reason — код причины \
     или None; текст — str(e)."
);

/// Отказ с кодами в полях исключения.
fn raise(py: Python<'_>, problem: &Problem) -> PyErr {
    raise_text(py, problem, text::line(problem))
}

/// То же со своим текстом.
fn raise_text(py: Python<'_>, problem: &Problem, line: String) -> PyErr {
    let e = Error::new_err(line);
    let value = e.value(py);
    let set = value
        .setattr("msg", problem.msg.map(MsgCode::text))
        .and_then(|()| value.setattr("reason", problem.reason.map(ReasonCode::text)));
    set.err().unwrap_or(e)
}

fn refuse(py: Python<'_>, e: &TableError) -> PyErr {
    raise(py, &translate::table(e))
}

/// Предупреждение `UserWarning` в строке вызова. Настройка «предупреждение — это
/// ошибка» даёт исключение.
fn warn(py: Python<'_>, words: &str) -> PyResult<()> {
    let words = format!("{words}\0");
    let words = CStr::from_bytes_until_nul(words.as_bytes()).unwrap_or_default();
    PyErr::warn(py, &py.get_type::<PyUserWarning>(), words, 1)
}

/// Отмена по Ctrl+C. Python спрашивают не на каждом шаге: вопрос дороже шага.
#[derive(Default)]
struct Signals {
    stopped: AtomicBool,
    asked: AtomicU32,
    /// Исключение обработчика сигнала: обычно `KeyboardInterrupt`, но обработчик
    /// может бросить и своё.
    raised: Mutex<Option<PyErr>>,
}

impl Cancel for Signals {
    fn is_cancelled(&self) -> bool {
        if self.stopped.load(Ordering::Relaxed) {
            return true;
        }
        if !self.asked.fetch_add(1, Ordering::Relaxed).is_multiple_of(256) {
            return false;
        }
        // В чужих потоках ответ всегда «нет»: сигнал увидит главный
        let raised = Python::attach(|py| py.check_signals().err());
        let stopped = raised.is_some();
        if let (Some(e), Ok(mut place)) = (raised, self.raised.lock()) {
            *place = Some(e);
        }
        self.stopped.fetch_or(stopped, Ordering::Relaxed) || stopped
    }
}

/// Счёт без блокировки интерпретатора: другие потоки Python работают.
fn detached<T: Send>(
    py: Python<'_>,
    work: impl FnOnce(&Signals) -> Result<T, TableError> + Send,
) -> PyResult<T> {
    let signals = Signals::default();
    let done = py.detach(|| work(&signals));
    // Сигнал уже принят: Python о нём больше не напомнит, даже если счёт успел
    if let Some(e) = signals.raised.into_inner().unwrap_or_default() {
        return Err(e);
    }
    done.map_err(
        |e| {
            if e.is_cancelled() { PyKeyboardInterrupt::new_err(()) } else { refuse(py, &e) }
        },
    )
}

/// Ряд чисел — `array.array('d')`; `nan` там, где значения нет.
fn array<'py>(
    py: Python<'py>,
    numbers: impl IntoIterator<Item = Option<f64>>,
) -> PyResult<Bound<'py, PyAny>> {
    let bytes: Vec<u8> =
        numbers.into_iter().flat_map(|x| x.unwrap_or(f64::NAN).to_ne_bytes()).collect();
    py.import("array")?.getattr("array")?.call1(("d", PyBytes::new(py, &bytes)))
}

fn codes<'py>(
    py: Python<'py>,
    notes: impl IntoIterator<Item = Option<PointNote>>,
) -> PyResult<Bound<'py, PyList>> {
    let all: Vec<_> = notes.into_iter().map(|n| n.map(PointNote::code)).collect();
    PyList::new(py, all)
}

/// Текст значения варианта: строка — как есть, число — кратчайшая запись. Больше
/// 16 знаков — отказ: поле варианта короче, а обрезанное число было бы другим.
fn value_text(x: &Bound<'_, PyAny>) -> PyResult<String> {
    if let Ok(s) = x.extract::<String>() {
        return Ok(s);
    }
    let x: f64 = x.extract()?;
    let text = shortest(x).filter(|t| t.len() <= MAX_VALUE_LEN);
    text.ok_or_else(|| {
        let what = if x.is_finite() {
            format!("число не помещается в {MAX_VALUE_LEN} знаков, округлите: round(x, 10)")
        } else {
            "нужно конечное число".to_owned()
        };
        PyValueError::new_err(format!("{x}: {what}"))
    })
}

/// Число для счёта — та дробь, которую печатает Python, любой длины: 0.1 и '0.1' —
/// одно и то же, 1/10.
fn scalar(name: &str, x: &Bound<'_, PyAny>) -> PyResult<Scalar> {
    let bad = |what: String| PyValueError::new_err(format!("{name} = {what}: нужно число"));
    if let Ok(s) = x.extract::<String>() {
        return Ok(NumberText::parse(&s).map_err(|_| bad(format!("{s:?}")))?.number());
    }
    let x: f64 = x.extract()?;
    Scalar::printed(x).map_err(|_| bad(x.to_string()))
}

/// Число точек или шагов: пределы — как у ключей командной строки. Больше не
/// поместилось бы в память, и Python завершился бы вместе с программой.
fn count(name: &str, n: i128, limits: RangeInclusive<usize>) -> PyResult<usize> {
    usize::try_from(n).ok().filter(|n| limits.contains(n)).ok_or_else(|| {
        let (from, to) = limits.into_inner();
        PyValueError::new_err(format!("{name} = {n}: нужно от {from} до {to}"))
    })
}

/// Список частот любой длины, для которой хватает памяти.
fn frequencies(omega: &Bound<'_, PyAny>) -> PyResult<Vec<f64>> {
    /// Байт на частоту вместе с рядами ответа, с запасом.
    const ROOM: usize = 256;
    let no_memory = || PyMemoryError::new_err("omega: список не помещается в память");
    let length = omega.len()?;
    let room = length.checked_mul(ROOM).ok_or_else(no_memory)?;
    Vec::<u8>::new().try_reserve_exact(room).map_err(|_| no_memory())?;
    let mut all = Vec::new();
    all.try_reserve_exact(length).map_err(|_| no_memory())?;
    for x in omega.try_iter()? {
        if all.len() % 65536 == 0 {
            omega.py().check_signals()?;
        }
        all.push(x?.extract()?);
    }
    Ok(all)
}

fn position(name: &str) -> PyResult<Position> {
    let mut chars = name.chars();
    let found = chars.next().and_then(Position::from_letter).filter(|_| chars.next().is_none());
    found.ok_or_else(|| PyValueError::new_err(format!("позиция {name:?} не из WRHGNfgvz")))
}

fn letter(name: &str) -> PyResult<Letter> {
    Letter::from_text(name)
        .ok_or_else(|| PyValueError::new_err(format!("буква {name:?} не из ABCD")))
}

fn order(name: &str) -> PyResult<BlockOrder> {
    match name {
        "R" => Ok(BlockOrder::RN),
        "N" => Ok(BlockOrder::NR),
        _ => Err(PyValueError::new_err(format!("порядок {name:?}: нужно 'R' или 'N'"))),
    }
}

/// Отказ модели варианта: код причины файла.
fn model_error(e: tay4_control::variant::VariantError) -> PyErr {
    PyValueError::new_err(e.code())
}

/// Вариант CONTROL: девять позиций схемы, буквы A–D, порядок R и N, зерно.
///
/// Variant() — вариант по умолчанию; Variant.load(путь) и Variant.loads(байты,
/// имя) — из файла .json или .vrt.
#[pyclass(module = "tay4", eq)]
#[derive(Clone, Debug, PartialEq)]
struct Variant {
    inner: tay4_control::Variant,
    /// Предупреждения чтения файла.
    #[pyo3(get)]
    warnings: Vec<String>,
}

#[pymethods]
impl Variant {
    #[new]
    fn new() -> Self {
        Self { inner: tay4_control::Variant::default(), warnings: Vec::new() }
    }

    /// Прочитать файл варианта любого из трёх форматов.
    #[staticmethod]
    fn load(py: Python<'_>, path: PathBuf) -> PyResult<Self> {
        // Файл читает Python: его ошибка — обычный OSError
        let file = py.import("io")?.getattr("open")?.call1((&path, "rb"))?;
        let data = file.call_method1("read", (files::MAX_FILE_SIZE + 1,));
        file.call_method0("close")?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        Self::loads(py, &data?.extract::<Vec<u8>>()?, &name)
    }

    /// Прочитать вариант из байтов; от имени нужно только расширение.
    #[staticmethod]
    #[pyo3(signature = (data, name = "x.json"))]
    fn loads(py: Python<'_>, data: &[u8], name: &str) -> PyResult<Self> {
        let loaded = files::read(data, name)
            .map_err(|e| raise(py, &Problem { msg: Some(MsgCode::M027), ..translate::file(&e) }))?;
        let warnings = loaded.warnings.iter();
        let warnings = warnings.map(|w| text::line(&translate::file_warning(w))).collect();
        Ok(Self { inner: loaded.variant, warnings })
    }

    /// Байты файла: format — 'v3', 'control2' или 'vrt'.
    ///
    /// Старые форматы хранят не всё: названия, порядка, букв и зерна в них нет.
    /// Есть что терять — предупреждение UserWarning; заранее скажет losses().
    /// Вариант не помещается вовсе — исключение.
    #[pyo3(signature = (format = "v3"))]
    fn dumps<'py>(&self, py: Python<'py>, format: &str) -> PyResult<Bound<'py, PyBytes>> {
        let (data, losses) = self.export(py, format)?;
        if !losses.is_empty() {
            let title = text::line(&Problem::new(MsgCode::M059));
            warn(py, &format!("{title} Не сохранится: {}.", losses.join("; ")))?;
        }
        Ok(PyBytes::new(py, &data))
    }

    /// Что потеряется при записи в этот формат: список строк, пустой — ничего.
    fn losses(&self, py: Python<'_>, format: &str) -> PyResult<Vec<String>> {
        Ok(self.export(py, format)?.1)
    }

    /// Выбрать тип звена и задать его параметры: строки ('A', '0.73') или числа.
    /// Незаданные параметры — пустые, то есть 0.
    #[pyo3(signature = (position, kind, params = None))]
    fn set(&mut self, position: &str, kind: u8, params: Option<Bound<'_, PyAny>>) -> PyResult<()> {
        let p = self::position(position)?;
        let params = match params {
            Some(x) if x.len()? > MAX_PARAMS => {
                return Err(PyValueError::new_err(format!("параметров больше {MAX_PARAMS}")));
            }
            Some(x) => x.extract::<Vec<Bound<'_, PyAny>>>()?,
            None => Vec::new(),
        };
        let read = |x: &Bound<'_, PyAny>| {
            let t = value_text(x)?;
            Value::parse(&t).map_err(|_| PyValueError::new_err(format!("параметр {t:?} не число")))
        };
        let values = params.iter().map(read).collect::<PyResult<Vec<_>>>()?;
        // Вариант меняется, только если подошло всё
        let mut v = self.inner.clone();
        v.select(p, kind).map_err(model_error)?;
        let old = v.selected(p).params().len();
        for i in 0..old.max(values.len()) {
            let value = values.get(i).cloned().unwrap_or_default();
            v.set_param(p, kind, i, value).map_err(model_error)?;
        }
        self.inner = v;
        Ok(())
    }

    /// Звено формулой от p: 'exp(-0.3p)/(p+1)'.
    fn set_formula(&mut self, py: Python<'_>, position: &str, formula: &str) -> PyResult<()> {
        let p = self::position(position)?;
        tay4_control::Formula::parse(formula).map_err(|e| {
            raise(
                py,
                &Problem { msg: Some(MsgCode::M012), ..translate::formula(&e) }
                    .text("position", p.to_string()),
            )
        })?;
        let mut v = self.inner.clone();
        v.set_formula(p, formula).map_err(model_error)?;
        v.select(p, tay4_control::scheme::FORMULA_TYPE).map_err(model_error)?;
        self.inner = v;
        Ok(())
    }

    /// Выбранное звено позиции: (тип, параметры, формула).
    fn get(&self, position: &str) -> PyResult<(u8, Vec<String>, String)> {
        let r = self.inner.selected(self::position(position)?);
        let params = r.params().iter().map(|v| v.text().to_owned()).collect();
        Ok((r.kind(), params, r.formula().to_owned()))
    }

    /// Значение буквы A–D: строка или число до 16 знаков, как в файле. Для
    /// перебора чисел вроде 1/3 — System(v, letters={"A": 1/3}).
    fn set_letter(&mut self, name: &str, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let letter = letter(name)?;
        let t = value_text(value)?;
        let number = NumberText::parse(&t)
            .map_err(|_| PyValueError::new_err(format!("значение {t:?} не число")))?;
        self.inner.letters.set(letter, number);
        Ok(())
    }

    /// Значения букв текстом.
    #[getter]
    fn letters<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        for l in Letter::ALL {
            d.set_item(l.text(), self.inner.letters.get(l).text())?;
        }
        Ok(d)
    }

    /// Порядок блоков: 'R', 'N' или None — не задан, действует 'R'.
    #[getter]
    fn order(&self) -> Option<&'static str> {
        self.inner.order().map(|o| if o == BlockOrder::RN { "R" } else { "N" })
    }

    #[setter]
    fn set_order(&mut self, value: Option<&str>) -> PyResult<()> {
        self.inner.set_order(value.map(order).transpose()?);
        Ok(())
    }

    /// Название.
    #[getter]
    fn title(&self) -> &str {
        self.inner.title()
    }

    #[setter]
    fn set_title(&mut self, value: &str) -> PyResult<()> {
        self.inner.set_title(value).map_err(model_error)
    }

    /// Зерно случайного воздействия.
    #[getter]
    fn seed(&self) -> u32 {
        self.inner.random_seed.unwrap_or(0)
    }

    #[setter]
    fn set_seed(&mut self, value: u32) {
        self.inner.random_seed = Some(value);
    }

    fn __repr__(&self) -> String {
        let one = |p: Position| format!("{p}{}", self.inner.selected(p).kind());
        format!("<tay4.Variant {}>", Position::ALL.map(one).join(" "))
    }
}

impl Variant {
    /// Байты файла и чего в нём не будет.
    fn export(&self, py: Python<'_>, format: &str) -> PyResult<(Vec<u8>, Vec<String>)> {
        let old = match format {
            "v3" => {
                let data = files::to_v3(&self.inner);
                let data = data.map_err(|e| PyValueError::new_err(e.reason.code()))?;
                return Ok((data, Vec::new()));
            }
            "control2" => files::to_control2(&self.inner),
            "vrt" => {
                files::to_vrt(&self.inner).map_err(|_| raise(py, &Problem::new(MsgCode::M029)))?
            }
            _ => {
                let why = format!("формат {format:?}: нужно 'v3', 'control2' или 'vrt'");
                return Err(PyValueError::new_err(why));
            }
        };
        let words = |l| text::line(&translate::file_loss(l)).trim_end_matches('.').to_owned();
        Ok((old.data, old.losses.iter().map(words).collect()))
    }
}

/// Собранная система: вариант, порядок Паде, точка размыкания, режим.
///
/// letters — значения букв для этого расчёта вместо значений варианта: числа
/// любой длины, например {"A": 1/3}, или строки. 0.1 и '0.1' — одно и то же.
///
/// Поздние правки варианта на неё не влияют.
#[pyclass(module = "tay4", frozen)]
struct System {
    session: Session,
}

/// Частоты: список ω или равномерный по lg ω ряд, как у командной строки.
fn nodes(
    py: Python<'_>,
    omega: Option<Bound<'_, PyAny>>,
    (from, to): (f64, f64),
    points: i128,
) -> PyResult<Nodes> {
    match omega {
        Some(list) => Nodes::list(&frequencies(&list)?),
        None => Nodes::new(from, to, count("points", points, 2..=1_000_000)?),
    }
    .map_err(|e| refuse(py, &e.into()))
}

fn complex<'py>(py: Python<'py>, roots: &Roots) -> PyResult<Bound<'py, PyList>> {
    let all = roots.as_slice().iter().map(|r| PyComplex::from_doubles(py, r.z.re, r.z.im));
    PyList::new(py, all.collect::<Vec<_>>())
}

#[pymethods]
impl System {
    #[new]
    #[pyo3(signature = (variant, *, openpt = "h", pade = 4, mode = "main", letters = None))]
    fn new(
        py: Python<'_>,
        variant: PyRef<'_, Variant>,
        openpt: &str,
        pade: u32,
        mode: &str,
        letters: Option<Bound<'_, PyDict>>,
    ) -> PyResult<Self> {
        let bad = |what: String| PyValueError::new_err(what);
        let opening = match openpt {
            "h" => Opening::H,
            "x" => Opening::X,
            _ => return Err(bad(format!("точка размыкания {openpt:?}: нужно 'h' или 'x'"))),
        };
        let mode = match mode {
            "main" => Mode::Main,
            "1.1" => Mode::Compat11,
            _ => return Err(bad(format!("режим {mode:?}: нужно 'main' или '1.1'"))),
        };
        let pade = PadeOrder::try_from(pade)
            .ok()
            .filter(|p| mode.pade_orders().contains(p))
            .ok_or_else(|| bad(format!("порядок Паде {pade}: такого в этом режиме нет")))?;
        let mut values = LetterValues::from(&variant.inner.letters);
        for (name, x) in letters.iter().flatten() {
            let name: String = name.extract()?;
            let x = scalar(&name, &x)?;
            match letter(&name)? {
                Letter::A => values.a = x,
                Letter::B => values.b = x,
                Letter::C => values.c = x,
                Letter::D => values.d = x,
            }
        }
        let setup = Setup { mode, pade, opening };
        let session = Session::with_letters(&variant.inner, &values, setup)
            .map_err(|e| raise(py, &translate::build(&e)))?;
        Ok(Self { session })
    }

    /// Порядок системы вместе с дробями Паде.
    #[getter]
    fn order(&self) -> usize {
        self.session.linear().order()
    }

    /// Характеристический многочлен D(p), коэффициенты по убыванию степеней.
    #[getter]
    fn characteristic<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let d = self.session.linear().characteristic();
        array(py, d.poly().coeffs().iter().map(|c| Some(c.to_f64())))
    }

    /// Корни: {'closed': [...], 'open_pole': [...], 'open_zero': [...]}.
    fn roots<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let r = detached(py, |stop| self.session.roots(stop))?;
        let d = PyDict::new(py);
        d.set_item("closed", complex(py, &r.closed)?)?;
        d.set_item("open_pole", complex(py, &r.poles)?)?;
        d.set_item("open_zero", complex(py, &r.zeros)?)?;
        Ok(d)
    }

    /// Критерий Рауса: число корней D справа от мнимой оси и на ней.
    fn routh(&self, py: Python<'_>) -> PyResult<(usize, usize)> {
        let d = self.session.linear().characteristic();
        let r = detached(py, |stop| Ok(tay4_core::routh::routh(d, stop)?))?;
        Ok((r.count.right, r.count.axis))
    }

    /// ЛАЧХ и ЛФЧХ: ряды lg_w, w, L_dB, phi_deg и коды точек code.
    #[pyo3(signature = (omega = None, *, wmin = 0.01, wmax = 100.0, points = 400))]
    fn bode<'py>(
        &self,
        py: Python<'py>,
        omega: Option<Bound<'py, PyAny>>,
        wmin: f64,
        wmax: f64,
        points: i128,
    ) -> PyResult<Bound<'py, PyDict>> {
        let nodes = nodes(py, omega, (wmin, wmax), points)?;
        let rows = detached(py, |stop| self.session.bode(&nodes, stop))?;
        let d = PyDict::new(py);
        d.set_item("lg_w", array(py, rows.iter().map(|r| Some(r.lg)))?)?;
        d.set_item("w", array(py, rows.iter().map(|r| Some(r.omega)))?)?;
        d.set_item("L_dB", array(py, rows.iter().map(|r| r.level))?)?;
        d.set_item("phi_deg", array(py, rows.iter().map(|r| r.phase))?)?;
        d.set_item("code", codes(py, rows.iter().map(|r| r.note))?)?;
        Ok(d)
    }

    /// АФХ разомкнутой системы: ряды w, re, im и коды точек code.
    #[pyo3(signature = (omega = None, *, wmin = 0.01, wmax = 100.0, points = 400))]
    fn nyquist<'py>(
        &self,
        py: Python<'py>,
        omega: Option<Bound<'py, PyAny>>,
        wmin: f64,
        wmax: f64,
        points: i128,
    ) -> PyResult<Bound<'py, PyDict>> {
        let nodes = nodes(py, omega, (wmin, wmax), points)?;
        let rows = detached(py, |stop| self.session.nyquist(&nodes, stop))?;
        let d = PyDict::new(py);
        d.set_item("w", array(py, rows.iter().map(|r| Some(r.omega)))?)?;
        d.set_item("re", array(py, rows.iter().map(|r| r.at.map(|z| z.0)))?)?;
        d.set_item("im", array(py, rows.iter().map(|r| r.at.map(|z| z.1)))?)?;
        d.set_item("code", codes(py, rows.iter().map(|r| r.note))?)?;
        Ok(d)
    }

    /// АЧХ замкнутой системы: ряды w, A и коды точек code.
    ///
    /// Счёт идёт в нескольких потоках, а Ctrl+C видит только главный: он
    /// сработает после счёта. При 10⁶ точек это доли секунды, у очень длинного
    /// списка omega — дольше.
    #[pyo3(signature = (omega = None, *, wmin = 0.01, wmax = 100.0, points = 400))]
    fn ach<'py>(
        &self,
        py: Python<'py>,
        omega: Option<Bound<'py, PyAny>>,
        wmin: f64,
        wmax: f64,
        points: i128,
    ) -> PyResult<Bound<'py, PyDict>> {
        let nodes = nodes(py, omega, (wmin, wmax), points)?;
        let rows = detached(py, |stop| self.session.magnitude(&nodes, stop))?;
        let d = PyDict::new(py);
        d.set_item("w", array(py, rows.iter().map(|r| Some(r.omega)))?)?;
        d.set_item("A", array(py, rows.iter().map(|r| r.value))?)?;
        d.set_item("code", codes(py, rows.iter().map(|r| r.note))?)?;
        Ok(d)
    }

    /// Процесс от нулевого состояния: ряды t, y, dy_dt; stop — почему счёт
    /// остановился раньше конца окна (Error) или None; notes — оговорки.
    ///
    /// «sensitive after t=… apart=…» — кривая чувствительна к точности счёта: после
    /// этого момента два расчёта расходятся на столько. «unverified after t=…» —
    /// дальше кривая не проверена.
    ///
    /// tmax — число или строка, 0.1 и '0.1' — одно и то же; без него длина окна —
    /// как в программе.
    /// tpoints — от 10 до 2 000 000.
    #[pyo3(signature = (tmax = None, tpoints = 2000))]
    fn step<'py>(
        &self,
        py: Python<'py>,
        tmax: Option<Bound<'py, PyAny>>,
        tpoints: i128,
    ) -> PyResult<Bound<'py, PyDict>> {
        let plan = plan(tmax, tpoints)?;
        let s = detached(py, |stop| self.session.step(&plan, stop))?;
        let d = PyDict::new(py);
        for (name, column) in [("t", &s.t), ("y", &s.y), ("dy_dt", &s.rate)] {
            d.set_item(name, array(py, column.iter().map(|&x| Some(x)))?)?;
        }
        let stop = s.stop.as_ref().map(|e| raise(py, &translate::process(e)).into_value(py));
        d.set_item("stop", stop)?;
        d.set_item("notes", s.notes.iter().map(note).collect::<Vec<_>>())?;
        Ok(d)
    }

    /// Показатели качества: значения по именам. Нет значения — None, а почему —
    /// в словаре missing.
    #[pyo3(signature = (*, band = 5.0, wmin = 1e-4, wmax = 1e4, tmax = None, tpoints = 2000))]
    fn quality<'py>(
        &self,
        py: Python<'py>,
        band: f64,
        wmin: f64,
        wmax: f64,
        tmax: Option<Bound<'py, PyAny>>,
        tpoints: i128,
    ) -> PyResult<Bound<'py, PyDict>> {
        if !(band > 0.0 && band < 100.0) {
            return Err(PyValueError::new_err("band: процент от 0 до 100"));
        }
        let range = Range::new(wmin, wmax).map_err(|e| refuse(py, &e.into()))?;
        let plan = plan(tmax, tpoints)?;
        let band = Band::new(band / 100.0);
        let q = detached(py, |stop| {
            // Процесс не начался — частоты и корни всё равно есть
            let step = self.session.step(&plan, stop);
            match step {
                Err(e) if e.is_cancelled() => Err(e),
                _ => self.session.quality(step.as_ref().map_err(Clone::clone), range, band, stop),
            }
        })?;
        quality::dict(py, &q)
    }

    /// Поиск минимума: процесс во всех узлах сетки A × B, лучшие по I1 = ∫|e|dt,
    /// I2 = ∫e²dt и времени регулирования.
    ///
    /// a, b — (от, до, шаг); буква без диапазона стоит на своём значении. settling —
    /// время регулирования; без него оно берётся по корням каждого варианта, а у
    /// нелинейной системы его нужно задать. threads — число потоков, на числа оно не
    /// влияет.
    ///
    /// Ответ: ряды A, B, I1, I2, treg, T и коды code по порядку обхода (при каждом B
    /// — все A), best — лучшие по критериям, skipped — пропуски по причинам,
    /// only_among_counted — среди непосчитанных мог быть лучший, slowest — вариант,
    /// который задал общий отрезок T, curves — кривые e(t) лучших, если curves=True,
    /// stop — почему посчитано не всё или ничего (Error) или None.
    ///
    /// Ctrl+C прерывает счёт сразу, ответа тогда нет.
    #[pyo3(signature = (a = None, b = None, settling = None, *, curves = false, threads = None))]
    fn minimum<'py>(
        &self,
        py: Python<'py>,
        a: Option<Bound<'py, PyAny>>,
        b: Option<Bound<'py, PyAny>>,
        settling: Option<Bound<'py, PyAny>>,
        curves: bool,
        threads: Option<i128>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let fields = minimum::fields(a.as_ref(), b.as_ref(), settling.as_ref(), curves)?;
        minimum::dict(py, &minimum::run(py, &self.session, &fields, threads)?, &fields)
    }
}

fn plan(tmax: Option<Bound<'_, PyAny>>, tpoints: i128) -> PyResult<StepPlan> {
    let to = tmax.map(|x| scalar("tmax", &x)).transpose()?.map(|x| x.exact());
    if to.as_ref().is_some_and(|t| *t <= RBig::ZERO) {
        return Err(PyValueError::new_err("tmax: нужно число больше нуля"));
    }
    Ok(StepPlan { to, intervals: count("tpoints", tpoints, 10..=2_000_000)? })
}

/// До какого момента кривая гарантирована: код и числа.
fn doubt(from: f64, error: Option<f64>) -> String {
    match error {
        Some(e) => format!("sensitive after t={from} apart={e}"),
        None => format!("unverified after t={from}"),
    }
}

/// Оговорка к процессу: код и числа.
fn note(n: &StepNote) -> String {
    match n {
        StepNote::Sensitive { from, error } => doubt(*from, *error),
        StepNote::DefaultDuration => "defaultDuration".into(),
        StepNote::StepUnchecked => "stepUnchecked".into(),
        StepNote::ShortPulses(list) => {
            let list: Vec<_> = list.iter().map(ToString::to_string).collect();
            format!("shortPulses {}", list.join(" "))
        }
        _ => "note".into(),
    }
}

/// Расчёты CONTROL (ТАУ-4) над тем же ядром, что у программы.
#[pymodule]
fn tay4(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add("Error", m.py().get_type::<Error>())?;
    m.add_class::<Variant>()?;
    m.add_class::<System>()
}
