//! Программа `control-cli` целиком: ключи, файлы, коды возврата, сценарии
//! UC-01…UC-07 командами. Числа — из `docs/requirements/use-cases.md`.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::disallowed_methods,
    clippy::approx_constant,
    missing_docs
)]

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Run {
    code: i32,
    out: String,
    err: String,
}

impl From<Output> for Run {
    fn from(o: Output) -> Self {
        let text = |b| String::from_utf8(b).unwrap();
        Self { code: o.status.code().unwrap(), out: text(o.stdout), err: text(o.stderr) }
    }
}

fn program() -> Command {
    Command::new(env!("CARGO_BIN_EXE_control-cli"))
}

fn run<S: AsRef<OsStr>>(args: impl IntoIterator<Item = S>) -> Run {
    program().args(args).output().unwrap().into()
}

/// Пустая папка теста.
fn folder(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/examples").join(name)
}

/// Файл текстом; у текстовых — BOM, он снимается.
fn text(path: &Path) -> String {
    let s = fs::read_to_string(path).unwrap();
    s.strip_prefix('\u{FEFF}').unwrap_or(&s).to_owned()
}

/// Столбцы CSV по именам; пустое поле — NaN.
fn table(path: &Path) -> HashMap<String, Vec<f64>> {
    let s = text(path);
    let mut lines = s.lines().map(|l| l.split(';').collect::<Vec<_>>());
    let head = lines.next().unwrap();
    let rows: Vec<_> = lines.collect();
    let column = |i: usize| rows.iter().map(|r| r[i].parse().unwrap_or(f64::NAN)).collect();
    head.iter().enumerate().map(|(i, name)| ((*name).to_owned(), column(i))).collect()
}

/// Показатели файла `/quality`: первое число после «название =».
fn indicators(path: &Path) -> HashMap<String, f64> {
    let first = |s: &str| {
        let end = s.find([' ', '°']).unwrap_or(s.len());
        s[..end].parse().ok()
    };
    text(path)
        .lines()
        .filter_map(|l| l.split_once(" = "))
        .filter_map(|(name, v)| Some((name.to_owned(), first(v)?)))
        .collect()
}

/// Число сценария дано с `digits` значащими цифрами.
fn close(got: f64, want: f64, digits: i32) {
    let unit = 10f64.powi(want.abs().log10().floor() as i32 + 1 - digits);
    assert!((got - want).abs() <= 0.51 * unit, "{got} вместо {want}");
}

/// `control-cli -calc вариант …` в папке `dir`; код обязан быть нулём.
fn calc(dir: &Path, variant: &Path, args: &[&str]) -> Run {
    let r: Run =
        program().current_dir(dir).arg("-calc").arg(variant).args(args).output().unwrap().into();
    assert_eq!(r.code, 0, "{}", r.err);
    r
}

fn quality(dir: &Path, variant: &Path, args: &[&str]) -> HashMap<String, f64> {
    calc(dir, variant, &[&["-force", "-quality", "q.txt"], args].concat());
    indicators(&dir.join("q.txt"))
}

/// Пример, где у звена H вместо 0 стоит `h`.
fn with_h(dir: &Path, name: &str, old: &str, new: &str) -> PathBuf {
    let s = fs::read_to_string(example(name)).unwrap().replace("\r\n", "\n");
    let at = s.find("\"position\": \"H\"").unwrap();
    let (head, tail) = s.split_at(at);
    let path = dir.join(format!("h{new}-{name}"));
    fs::write(
        &path,
        head.to_owned() + &tail.replacen(&format!("\"{old}\""), &format!("\"{new}\""), 1),
    )
    .unwrap();
    path
}

// --- Сценарии ---------------------------------------------------------------------------

#[test]
fn uc_01_frequency_points() {
    let dir = folder("uc01");
    let v = example("uc-01.json");
    // Первая строка таблицы стоит ровно на -wmin
    for (period, a, phi, l, re, im) in [
        (153.26, 2.0086, -2.006, 6.058, 2.0073, -0.0703),
        (21.287, 2.5370, -18.558, 8.086, 2.4051, -0.8074),
        (13.966, 3.5531, -42.793, 11.012, 2.6073, -2.4138),
        (11.313, 4.1346, -77.415, 12.329, 0.9009, -4.0353),
        (9.163, 2.9116, -121.95, 9.283, -1.5408, -2.4705),
        (6.012, 0.8538, -157.71, -1.373, -0.7900, -0.3238),
        (3.195, 0.1932, -170.71, -14.279, -0.1907, -0.0312),
        (1.375, 0.0335, -176.27, -29.492, -0.0335, -0.0022),
    ] {
        let omega = format!("{:.12}", std::f64::consts::TAU / period);
        let args = ["-force", "-points", "2", "-wmin", &omega, "-wmax", "100"];
        calc(&dir, &v, &[&args[..], &["-bode", "b.csv", "-nyquist", "n.csv"]].concat());
        let (b, n) = (table(&dir.join("b.csv")), table(&dir.join("n.csv")));
        assert_eq!(b["w"][0], omega.parse().unwrap());
        let near = |x: f64, want: f64, t: f64| assert!((x - want).abs() <= t, "{x} {want}");
        // Период в таблице — с пятью цифрами: у резонанса это видно в пятой цифре фазы
        near(b["phi_deg"][0], phi, 0.02);
        near(b["L_dB"][0], l, 0.006);
        near(n["re"][0], re, 0.001);
        near(n["im"][0], im, 0.001);
        near(n["re"][0].hypot(n["im"][0]), a, 0.0005);
    }
    let q = quality(&dir, &v, &[]);
    close(q["Частота среза ωс"], 0.98544, 5);
    close(q["Запас по фазе"], 24.76, 4);
    assert!(text(&dir.join("q.txt")).contains("Критическая частота: нет"));
    // АЧХ самого звена: H = 0
    let q = quality(&dir, &with_h(&dir, "uc-01.json", "1", "0"), &[]);
    close(q["Наибольший модуль АЧХ"], 4.1378, 5);
    close(q["Показатель колебательности M"], 2.0689, 5);
    close(q["Резонансная частота ωр"], 0.54943, 5);
}

#[test]
fn uc_02_family() {
    let dir = folder("uc02");
    let v = example("uc-02.json");
    let loop_ = with_h(&dir, "uc-02.json", "0", "1");
    for (xi, peak, m, sigma, t_max, h_max, t_r, eta, mu, cut, margin) in [
        ("0.2", 0.79931, 2.5516, 52.662, 3.8476, 6.4118, 16.49, 0.16667, 4.8990, 1.8822, 12.42),
        ("0,35", 0.72409, 1.5250, 30.919, 4.0245, 5.4986, 9.455, 0.29167, 2.6764, 1.8453, 21.66),
        ("0.55", 0.52374, 1.0885, 12.632, 4.5140, 4.7306, 6.351, 0.45833, 1.5185, 1.7664, 33.72),
        ("0.8", 0.0, 1.0, 1.5165, 6.2832, 4.2637, 4.062, 0.66667, 0.75, 1.6263, 48.03),
    ] {
        let q = quality(&dir, &v, &["-A", xi, "-tmax", "50"]);
        if peak > 0.0 {
            close(q["Резонансная частота ωр"], peak, 5);
        }
        close(q["Показатель колебательности M"], m, 5);
        close(q["Перерегулирование σ"], sigma, 5);
        close(q["Время первого максимума tм"], t_max, 5);
        close(q["Максимальное значение yмакс"], h_max, 5);
        close(q["Время регулирования tр (±5 %)"], t_r, 4);
        close(q["Степень устойчивости η"], eta, 5);
        close(q["Колебательность μ"], mu, 5);
        let q = quality(&dir, &loop_, &["-A", xi]);
        close(q["Частота среза ωс"], cut, 5);
        close(q["Запас по фазе"], margin, 4);
    }
}

#[test]
fn uc_03_critical_gain() {
    let dir = folder("uc03");
    for (name, gain, omega, re) in
        [("uc-03a.json", 10.1849, 2.6801, -0.098185), ("uc-03b.json", 4.0726, 1.9241, -0.24555)]
    {
        let q = quality(&dir, &example(name), &["-A", "1"]);
        close(q["Критическая частота ω180"], omega, 5);
        // Kкр = 1/|Re W(jω₁)|; ω₁ — с пятью цифрами, Re здесь не чувствителен
        let w = omega.to_string();
        let args = ["-force", "-A", "1", "-points", "2", "-wmin", &w, "-nyquist", "n.csv"];
        calc(&dir, &example(name), &args);
        let n = table(&dir.join("n.csv"));
        assert!((n["re"][0] - re).abs() < 5e-5, "{}", n["re"][0]);
        assert!((-1.0 / n["re"][0] - gain).abs() < 2e-3);
        // На границе пара корней выходит на ось, за ней — вправо
        for (a, right) in [(gain - 0.001, 0), (gain + 0.001, 2)] {
            let a = format!("{a:.4}");
            calc(&dir, &example(name), &["-force", "-A", &a, "-roots", "r.csv"]);
            let r = table(&dir.join("r.csv"));
            let closed: Vec<_> = r["re"].iter().take(3).collect();
            assert_eq!(closed.iter().filter(|x| ***x > 0.0).count(), right, "{name} {a}");
            let top = r["im"].iter().take(3).fold(0.0, |m: f64, x| m.max(*x));
            assert!((top - omega).abs() < 1e-3);
        }
    }
}

#[test]
fn uc_04_delay_margins() {
    let dir = folder("uc04");
    let v = example("uc-04.json");
    for (tau, exact, pade2) in [
        ("0", 34.688, 34.688),
        ("0.1755", 17.882, 17.882),
        ("0.3510", 1.0752, 1.0806),
        ("0.5265", -15.731, -15.691),
        ("0.7020", -32.538, -32.375),
    ] {
        let q = quality(&dir, &v, &["-A", tau]);
        close(q["Частота среза ωс"], 1.6714, 5);
        close(q["Запас по фазе"], exact, 5);
        if tau == "0" {
            close(q["Критическая частота ω180"], 2.6801, 5);
            close(q["Запас по амплитуде"], 7.9588, 5);
        }
        let old = quality(&dir, &v, &["-A", tau, "-mode", "1.1", "-pade", "4"]);
        close(old["Запас по фазе"], exact, 5);
        let old = quality(&dir, &v, &["-A", tau, "-mode", "1.1", "-pade", "2"]);
        close(old["Запас по фазе"], pade2, 5);
    }
    // Около границы колебания затухают медленно, за ней растут
    let top = |tau: &str| {
        calc(&dir, &v, &["-force", "-A", tau, "-tmax", "50", "-step", "s.csv"]);
        let s = table(&dir.join("s.csv"));
        s["y"][1900..].iter().fold(0.0, |m: f64, y| m.max(y.abs()))
    };
    assert!(top("0.1755") < 0.81 && top("0.5265") > 30.0);
}

#[test]
fn uc_05_table_of_seven_gains() {
    let dir = folder("uc05");
    // Kкр без округления: столбцы сценария посчитаны от точного K
    let (t1, t2, t3) = (1.17, 0.73, 0.37);
    let critical = (t1 + t2) * (t1 + t3) * (t2 + t3) / (t1 * t2 * t3);
    for (share, y, m, e, sigma, t_r, eta, mu) in [
        (0.10, 0.50458, 1.0400, 49.542, 10.112, 4.1156, 0.78707, 1.4405),
        (0.15, 0.60439, 1.1631, 39.561, 17.391, 3.7880, 0.69591, 1.9161),
        (0.20, 0.67073, 1.3248, 32.927, 24.206, 4.9975, 0.62073, 2.4014),
        (0.25, 0.71801, 1.5164, 28.199, 30.481, 4.8709, 0.55590, 2.9184),
        (0.30, 0.75342, 1.7386, 24.658, 36.255, 6.0353, 0.49843, 3.4846),
        (0.35, 0.78093, 1.9960, 21.907, 41.587, 5.9511, 0.44651, 4.1181),
        (0.40, 0.80292, 2.2963, 19.708, 46.531, 7.1383, 0.39896, 4.8403),
    ] {
        let a = format!("{:.12}", critical * share);
        // На 10 с процесс успевает установиться только у последней строки (М-K-095)
        for window in if share == 0.40 { &["40", "10"][..] } else { &["40"] } {
            let q = quality(&dir, &example("uc-05.json"), &["-A", &a, "-tmax", window]);
            close(q["Установившееся значение y∞"], y, 5);
            close(q["Показатель колебательности M"], m, 5);
            close(q["Установившаяся ошибка ε"], e, 5);
            close(q["Перерегулирование σ"], sigma, 5);
            close(q["Время регулирования tр (±5 %)"], t_r, 5);
            close(q["Степень устойчивости η"], eta, 5);
            close(q["Колебательность μ"], mu, 5);
        }
    }
}

#[test]
fn uc_06_integrating_controller() {
    let dir = folder("uc06");
    let q = quality(&dir, &example("uc-06.json"), &["-tmax", "40"]);
    close(q["Показатель колебательности M"], 1.3248, 5);
    close(q["Установившееся значение y∞"], 1.0, 5);
    assert_eq!(q["Установившаяся ошибка ε"], 0.0);
    close(q["Перерегулирование σ"], 24.142, 5);
    close(q["Время первого максимума tм"], 3.6876, 5);
    close(q["Время регулирования tр (±5 %)"], 7.704, 4);
    close(q["Степень устойчивости η"], 0.40771, 5);
    close(q["Колебательность μ"], 2.3011, 5);
    close(q["Резонансная частота ωр"], 0.82947, 5);
}

#[test]
fn uc_07_relay_oscillations() {
    let dir = folder("uc07");
    // Амплитуда цикла, отличие амплитуды окна от неё в процентах, период
    for (tau, cycle, off, period) in [
        ("1", 4.014, 0.04, 5.278),
        ("1.6", 4.468, 0.07, 6.289),
        ("2.15", 4.451, 0.21, 6.939),
        ("3", 4.151, 0.06, 7.657),
        ("4", 3.677, -0.42, 8.248),
    ] {
        let args = ["-force", "-A", tau, "-tmax", "50", "-tpoints", "5000", "-step", "s.csv"];
        calc(&dir, &example("uc-07.json"), &args);
        let s = table(&dir.join("s.csv"));
        let (t, y) = (&s["t"], &s["y"]);
        assert_eq!((t.len(), t[0], t[5000]), (5001, 0.0, 50.0));
        let top = y[4000..].iter().fold(f64::MIN, |m, y| m.max(*y));
        assert!((top / cycle - 1.0 - off / 100.0).abs() < 3e-4, "{tau}: {top}");
        let up: Vec<f64> = (1..=5000)
            .filter(|&i| y[i - 1] < 0.0 && y[i] >= 0.0)
            .map(|i| t[i] - 0.01 * y[i] / (y[i] - y[i - 1]))
            .collect();
        let last = up[up.len() - 1] - up[up.len() - 2];
        assert!((last / period - 1.0).abs() < 5e-3, "{tau}: {last}");
    }
    calc(&dir, &example("uc-07.json"), &["-force", "-A", "0.35", "-tmax", "50", "-step", "s.csv"]);
    let y = &table(&dir.join("s.csv"))["y"];
    let rest = y[1200..].iter().fold(0.0, |m: f64, y| m.max(y.abs()));
    assert!((rest - 0.19).abs() < 0.01, "{rest}");
}

// --- Ключи и коды возврата --------------------------------------------------------------

#[test]
fn bad_arguments_give_code_1() {
    let dir = folder("args");
    let v = "v.json";
    let whole = fs::read(example("uc-05.json")).unwrap();
    fs::write(dir.join(v), &whole).unwrap();
    for (args, want) in [
        (&[][..], "Не задан обязательный ключ /calc"),
        (&["-calc", v, "лишний"], "Лишний аргумент: лишний"),
        (&["-calc", v, "-bodi", "x"], "Неизвестный ключ: -bodi"),
        (&["-calc", v, "-"], "Неизвестный ключ: -"),
        (&["-calc"], "У ключа -calc нет значения"),
        (&["-calc", v, "-bode="], "У ключа /bode пустое имя файла"),
        (&["-calc", v, "-bode", " "], "У ключа /bode пустое имя файла"),
        (&["-calc", v, "-A", "abc"], "Неверное число у ключа /a: abc"),
        (&["-calc", v, "-A", "B"], "Неверное число у ключа /a: B"),
        (&["-calc", v, "-A", ""], "Неверное число у ключа /a: "),
        // 17 знаков поле ввода обрезало бы до другого числа
        (&["-calc", v, "-A", "1.234567890123456"], "Неверное число у ключа /a"),
        (&["-calc", v, "-A", "1e400"], "Неверное число у ключа /a: 1e400"),
        (&["-calc", v, "-A", "1", "--a=2"], "Ключ /a задан дважды"),
        (&["-calc", v, "-openpt", "y"], "Ключ /openpt: h или x, получено y"),
        (&["-calc", v, "-order", "H"], "Ключ /order: R или N, получено H"),
        (&["-calc", v, "-pade", "3"], "Ключ /pade: 2, 4, 6, 8 или 10, получено 3"),
        (&["-calc", v, "-mode", "1.1", "-pade", "6"], "Ключ /pade: в режиме 1.1 — 2 или 4"),
        (&["-calc", v, "-mode", "2"], "Ключ /mode: main или 1.1, получено 2"),
        (&["-calc", v, "-wmin", "0"], "Ключ /wmin: нужно положительное число, получено 0"),
        (&["-calc", v, "-wmin", "100"], "/wmax должно быть больше /wmin"),
        (&["-calc", v, "-points", "1"], "Ключ /points: от 2 до 1000000"),
        (&["-calc", v, "-points", "1e3"], "Ключ /points: нужно целое число, получено 1e3"),
        (&["-calc", v, "-tpoints", "9"], "Ключ /tpoints: от 10 до 2000000"),
        (&["-calc", v, "-tmax", "-1"], "Ключ /tmax: нужно положительное число, получено -1"),
        (&["-calc", v, "-band", "100"], "Ключ /band: процент от 0 до 100, получено 100"),
        (&["-calc", v, "-force=1"], "У ключа /force значения не бывает"),
        (&["-calc", v, "-append"], "Ключ /append действует только вместе с /tab"),
        (&["-calc", v, "-tab", "t", "-date", "24.12.2026"], "Ключ /date: нужна дата вида"),
        (&["-calc", v, "-bode", "x", "-step", "./X"], "/bode и /step указывают на один файл"),
        (&["-calc", v, "-force", "-log", "./V.json"], "/calc и /log указывают на один файл"),
        // Отказ раньше проверки имён: журнал всё равно не должен затереть вариант
        (&["-calc", v, "-force", "-log", v, "-points", "x"], "нужно целое число"),
        (&["-force", "-log", v, "-calc", v, "лишний"], "Лишний аргумент"),
    ] {
        let r: Run = program().current_dir(&dir).args(args).output().unwrap().into();
        assert_eq!(r.code, 1, "{args:?}");
        assert!(r.err.starts_with("MSG-044. Ошибка командной строки. "), "{}", r.err);
        assert_eq!(fs::read(dir.join(v)).unwrap(), whole, "{args:?}");
        assert!(r.err.contains(want), "{args:?}: {}", r.err);
        assert_eq!(r.out, "Справка: control-cli -help\n");
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    assert_eq!(fs::read(dir.join(v)).unwrap(), whole);
    // Вариант назван после ошибки: программа о нём ещё не знает
    let args = ["-log", v, "-force", "-points", "x", "-calc", v];
    let r: Run = program().current_dir(&dir).args(args).output().unwrap().into();
    assert_eq!((r.code, fs::read(dir.join(v)).unwrap()), (1, whole));
}

/// «/» — ключ на Windows и начало пути в других ОС. FR-CLI-001, FR-CLI-002.
#[test]
fn slash_is_a_key_only_on_windows() {
    let r = run(["/help"]);
    if cfg!(windows) {
        assert_eq!(r.code, 0);
        for args in [["/?"], ["/H"], ["--Help"], ["-h"]] {
            assert_eq!(run(args).out, r.out);
        }
    } else {
        assert_eq!(r.code, 1);
        assert!(r.err.contains("Лишний аргумент: /help"), "{}", r.err);
    }
    let help = run(["-help"]);
    assert_eq!((help.code, help.err.as_str()), (0, ""));
    for key in [
        "calc", "A Х", "order", "bode", "nyquist", "ach", "step", "roots", "quality", "tf", "tab",
        "log", "openpt", "pade", "mode", "wmin", "wmax", "points", "tmax", "tpoints", "band",
        "force", "append", "dos", "date", "help",
    ] {
        assert!(help.out.contains(&format!("-{key}")), "{key}");
    }
}

#[test]
fn bad_variant_gives_code_2() {
    let dir = folder("variant");
    let r = run([OsStr::new("-calc"), dir.join("нет.json").as_os_str()]);
    assert_eq!(r.code, 2);
    assert!(r.err.contains("MSG-027") && r.err.contains("Файл или папка не найдены"), "{}", r.err);
    let file = dir.join("новый.json");
    let good = fs::read_to_string(example("uc-05.json")).unwrap();
    fs::write(&file, good.replacen("\"version\": 3", "\"version\": 4", 1)).unwrap();
    let r = run([OsStr::new("-calc"), file.as_os_str()]);
    assert_eq!(r.code, 2);
    assert!(r.err.contains("Строка 3, знак 14, поле /version"), "{}", r.err);
    let file = dir.join("x.vrt");
    fs::write(&file, b"*W 1\r\n\xCD\xCD 1\r\n").unwrap();
    let r = run([OsStr::new("-calc"), file.as_os_str()]);
    assert_eq!(r.code, 2);
    assert!(r.err.contains("похоже на русскую «Н»"), "{}", r.err);
    assert_eq!(run([OsStr::new("-calc"), dir.as_os_str()]).code, 2);
}

#[test]
fn unbuildable_system_gives_code_3() {
    let dir = folder("system");
    let log = dir.join("log.txt");
    let args = [OsStr::new("-calc"), example("default.json").as_os_str()].map(OsStr::to_owned);
    let r = run(args.iter().cloned().chain(["-log".into(), log.clone().into()]));
    assert_eq!((r.code, r.out.as_str()), (3, ""));
    assert!(r.err.starts_with("MSG-007. Неверно задан элемент системы. Звено: W."), "{}", r.err);
    assert!(fs::read(&log).unwrap().starts_with(b"\xEF\xBB\xBF"));
    let log = text(&log);
    assert!(log.contains("A = 0, B = 0, C = 0, D = 0\nMSG-007."), "{log}");
    assert!(log.ends_with("\nКод возврата: 3\n"), "{log}");
}

/// Один результат не удался — остальные пишутся, код — первый ненулевой.
/// FR-CLI-016.
#[test]
fn one_failure_does_not_stop_the_rest() {
    let dir = folder("partial");
    // H = 0: у разомкнутой системы нет числителя
    let v = example("uc-02.json");
    let args = ["-bode", "b.csv", "-ach", "a.csv", "-step", "", "-roots", "r.csv"];
    let args: Vec<_> =
        args.iter().map(|a| if a.is_empty() { "новая/папка/s.csv" } else { a }).collect();
    let r: Run =
        program().current_dir(&dir).arg("-calc").arg(&v).args(&args).output().unwrap().into();
    assert_eq!(r.code, 3);
    assert!(r.err.contains("ЛАЧХ и ЛФЧХ: MSG-013."), "{}", r.err);
    assert!(!dir.join("b.csv").exists());
    assert_eq!(table(&dir.join("a.csv"))["w"].len(), 400);
    assert_eq!(table(&dir.join("новая/папка/s.csv"))["t"].len(), 2001);
    // Файл уже есть: без -force он цел, код — 4
    let r: Run = program()
        .current_dir(&dir)
        .arg("-calc")
        .arg(&v)
        .args(["-ach", "a.csv", "-roots", "r2.csv", "-points", "7"])
        .output()
        .unwrap()
        .into();
    assert_eq!(r.code, 4);
    assert!(r.err.contains("Файл уже есть; для замены нужен ключ -force."), "{}", r.err);
    assert_eq!(table(&dir.join("a.csv"))["w"].len(), 400);
    assert!(dir.join("r2.csv").exists());
    calc(&dir, &v, &["-ach", "a.csv", "-points", "7", "-force"]);
    assert_eq!(table(&dir.join("a.csv"))["w"].len(), 7);
    let left: Vec<_> = fs::read_dir(&dir).unwrap().map(|f| f.unwrap().file_name()).collect();
    assert!(left.iter().all(|f| !f.to_string_lossy().ends_with(".tmp")), "{left:?}");
    // Папка вместо файла и журнал, который нельзя записать
    let args = ["-roots", "новая", "-log", "a.csv"];
    let r: Run =
        program().current_dir(&dir).arg("-calc").arg(&v).args(args).output().unwrap().into();
    assert_eq!(r.code, 4);
    assert!(r.err.contains("Журнал: не удалось записать файл a.csv"), "{}", r.err);
    assert!(r.out.contains("Вариант: "), "ход работы не пропал: {}", r.out);
}

#[test]
fn read_only_file_is_not_replaced() {
    let dir = folder("readonly");
    let file = dir.join("r.csv");
    fs::write(&file, "мой файл").unwrap();
    let mut rights = fs::metadata(&file).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(&file, rights.clone()).unwrap();
    let v = example("uc-05.json");
    let args = ["-roots", "r.csv", "-force"];
    let r: Run =
        program().current_dir(&dir).arg("-calc").arg(&v).args(args).output().unwrap().into();
    let kept = fs::read_to_string(&file).unwrap();
    #[allow(clippy::permissions_set_readonly_false)]
    rights.set_readonly(false);
    fs::set_permissions(&file, rights).unwrap();
    assert_eq!((r.code, kept.as_str()), (4, "мой файл"));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
}

// --- Содержание файлов ------------------------------------------------------------------

#[test]
fn letters_order_and_opening_come_from_keys_then_file() {
    let dir = folder("keys");
    let v = example("uc-07.json");
    let r = calc(&dir, &v, &["-A=1,5", "--ORDER", "r", "-OpenPt=2"]);
    assert!(r.out.contains("A = 1.5, B = 0, C = 0, D = 0"), "{}", r.out);
    assert!(r.out.contains("размыкание в точке x"), "{}", r.out);
    assert!(r.out.contains("Система нелинейна"), "{}", r.out);
    // Порядок блоков меняет процесс (FR-SCH-004): без ключа — из файла, N
    let step = |key: &[&str]| {
        calc(&dir, &v, &[&["-force", "-step", "s.csv"], key].concat());
        text(&dir.join("s.csv"))
    };
    assert_eq!(step(&[]), step(&["-order", "N"]));
    assert_ne!(step(&[]), step(&["-order", "R"]));
}

#[test]
fn frequency_table_has_exact_ends_and_reasons() {
    let dir = folder("points");
    // Полюс точно на ω = 1: W = 1/(p² + 1)
    let good = fs::read_to_string(example("uc-01.json")).unwrap();
    let v = dir.join("pole.json");
    fs::write(&v, good.replace("\"2.9\"", "\"1\"").replace("\"0.85\"", "\"0\"")).unwrap();
    let args = ["-wmin", "0.01", "-wmax", "100", "-points", "5", "-bode", "b.csv"];
    let r = calc(&dir, &v, &[&args[..], &["-nyquist", "n.csv", "-ach", "a.csv"]].concat());
    let b = text(&dir.join("b.csv"));
    let rows: Vec<_> = b.lines().collect();
    assert_eq!(rows[0], "lg_w;w;L_dB;phi_deg;code");
    assert_eq!(rows[3], "0;1;;;pole");
    assert!(rows[1].starts_with("-2;0.01;") && rows[5].starts_with("2;100;"), "{b}");
    assert!(text(&dir.join("n.csv")).lines().any(|l| l == "1;;;pole"));
    assert!(text(&dir.join("a.csv")).starts_with("w;A;code\n0.01;"));
    assert!(r.err.contains("точек с кодом pole: 1, первая при w = 1"), "{}", r.err);
    assert!(!b.contains('\r') && b.ends_with('\n'));
}

/// Процесс остановился раньше: готовая часть в файле, код возврата 3.
#[test]
fn stopped_process_is_written_and_reported() {
    let dir = folder("stopped");
    // y'' = 100·y растёт как e^(10t): к t ≈ 71 число больше предела f64
    let good = fs::read_to_string(example("uc-01.json")).unwrap();
    let v = dir.join("up.json");
    fs::write(&v, good.replace("\"2.9\"", "\"-0.01\"").replace("\"0.85\"", "\"0\"")).unwrap();
    let args = ["-tmax", "100", "-tpoints", "100", "-step", "s.csv", "-quality", "q.txt"];
    let r: Run =
        program().current_dir(&dir).arg("-calc").arg(&v).args(args).output().unwrap().into();
    assert_eq!(r.code, 3, "{}", r.err);
    assert!(r.err.contains("MSG-065. Процесс не досчитан. Число больше предела."), "{}", r.err);
    assert_eq!(r.err.matches("MSG-065").count(), 1, "{}", r.err);
    let s = table(&dir.join("s.csv"));
    assert!((40..100).contains(&s["t"].len()) && s["y"].iter().all(|y| y.is_finite()));
    let q = text(&dir.join("q.txt"));
    assert!(q.contains("y∞: процесс не досчитан") && q.contains("Система неустойчива"), "{q}");
}

#[test]
fn control_tab_blocks() {
    let dir = folder("tab");
    let v = example("uc-05.json");
    let date = "2026-12-24 01:02:03";
    calc(&dir, &v, &["-tab", "Control.tab", "-date", date]);
    let one = fs::read(dir.join("Control.tab")).unwrap();
    let rule = "-".repeat(72);
    let head = format!("{date}\r\n{rule}\r\n");
    assert!(one.starts_with(head.as_bytes()));
    assert_eq!(one.windows(19).filter(|w| *w == date.as_bytes()).count(), 3);
    assert!(one.ends_with(format!("{rule}\r\n").as_bytes()));
    // «Знаменатель» в 1251 и CP866
    let win = [0xC7, 0xED, 0xE0, 0xEC, 0xE5, 0xED, 0xE0, 0xF2, 0xE5, 0xEB, 0xFC];
    let dos = [0x87, 0xAD, 0xA0, 0xAC, 0xA5, 0xAD, 0xA0, 0xE2, 0xA5, 0xAB, 0xEC];
    let has = |data: &[u8], word: &[u8]| data.windows(word.len()).any(|w| w == word);
    assert!(has(&one, &win) && !has(&one, &dos));
    // «Дописать»: прежнее содержимое цело, блоки идут подряд
    calc(&dir, &v, &["-tab", "Control.tab", "-date", date, "-append", "-dos"]);
    let two = fs::read(dir.join("Control.tab")).unwrap();
    assert_eq!((&two[..one.len()], two.len()), (&one[..], 2 * one.len()));
    assert!(has(&two[one.len()..], &dos));
    // Без ключа -date — местное время по шаблону
    calc(&dir, &v, &["-tab", "now.tab"]);
    let now = fs::read(dir.join("now.tab")).unwrap();
    assert_eq!((now.len(), now[4], now[10], now[13]), (one.len(), b'-', b' ', b':'));
    let same = one.iter().zip(&now).filter(|(a, b)| a == b).count();
    assert!(one.len() - same <= 3 * 19);
}

/// Одни байты при любом числе потоков и в повторном запуске.
#[test]
fn bytes_do_not_depend_on_threads() {
    let dir = folder("threads");
    let mut all = Vec::new();
    for threads in ["1", "3", "16"] {
        let sub = dir.join(threads);
        let v = example("uc-04.json");
        let o = |name: &str| sub.join(name).into_os_string();
        let r = program()
            .env("RAYON_NUM_THREADS", threads)
            .arg("-calc")
            .arg(&v)
            .args(["-points", "3000", "-date", "2026-12-24 00:00:00", "-bode"])
            .arg(o("b"))
            .args(["-nyquist".into(), o("n"), "-ach".into(), o("a"), "-step".into(), o("s")])
            .args(["-roots".into(), o("r"), "-quality".into(), o("q"), "-tf".into(), o("f")])
            .args(["-tab".into(), o("t")])
            .output()
            .unwrap();
        assert!(r.status.success());
        all.push(["b", "n", "a", "s", "r", "q", "f", "t"].map(|n| fs::read(o(n)).unwrap()));
    }
    assert!(all[0] == all[1] && all[1] == all[2]);
}
