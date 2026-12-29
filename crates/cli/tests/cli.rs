//! Программа `control-cli` целиком: ключи, файлы, коды возврата, сценарии
//! UC-01…UC-07 командами. Числа — из `docs/requirements/use-cases.md`.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::disallowed_methods,
    clippy::disallowed_types,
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

type Link<'a> = (&'a str, u8, &'a [&'a str], Option<&'a str>);

/// Пример с другими звеньями: место, тип, параметры, формула.
fn with_links(dir: &Path, name: &str, links: &[Link<'_>]) -> PathBuf {
    let text = fs::read_to_string(example(name)).unwrap();
    let mut doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut file = String::new();
    for &(position, kind, params, formula) in links {
        for e in doc["elements"].as_array_mut().unwrap() {
            if e["position"] == position {
                (e["type"], e["params"]) = (kind.into(), params.into());
                if let Some(f) = formula {
                    e["formula"] = f.into();
                }
            }
        }
        file += &format!("{position}{kind}-");
    }
    let path = dir.join(file + name);
    fs::write(&path, doc.to_string()).unwrap();
    path
}

fn with_link(
    dir: &Path,
    name: &str,
    position: &str,
    kind: u8,
    params: &[&str],
    formula: Option<&str>,
) -> PathBuf {
    with_links(dir, name, &[(position, kind, params, formula)])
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
        assert_eq!(b["w"][0], omega.parse::<f64>().unwrap());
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
        (&["-calc", v, "-tab", "t", "-date", "2026-02-29 00:00:00"], "Ключ /date: нужна дата вида"),
        (&["-calc", v, "-tab", "t", "-date", "2026-13-01 00:00:00"], "Ключ /date: нужна дата вида"),
        (&["-calc", v, "-tab", "t", "-date", "2026-12-31 24:00:00"], "Ключ /date: нужна дата вида"),
        (&["-calc", v, "-tab", "t", "-date", "2026-12-31 23:60:00"], "Ключ /date: нужна дата вида"),
        (&["-calc", v, "-tab", "t", "-date", "2026-12-31 23:59:60"], "Ключ /date: нужна дата вида"),
        // Известный ключ вместо значения — значение забыли
        (&["-calc", v, "-bode", "-force"], "У ключа -bode нет значения"),
        (&["-calc", v, "-log", "-force"], "У ключа -log нет значения"),
        (&["-calc", v, "-A", "-b=2"], "У ключа -A нет значения"),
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
    // Файл с именем ключа — через «=» или с «./»; минус числа — не ключ
    let r = calc(&dir, Path::new(v), &["-roots=-force", "-tf", "./-help", "-A", "-1e-3"]);
    assert!(r.out.contains("A = -1e-3"), "{}", r.out);
    assert!(dir.join("-force").exists() && dir.join("-help").exists());
    calc(&dir, Path::new(v), &["-tab", "t", "-date", "2024-02-29 23:59:59"]);
    // Вариант назван после ошибки: программа о нём ещё не знает
    let args = ["-log", v, "-force", "-points", "x", "-calc", v];
    let r: Run = program().current_dir(&dir).args(args).output().unwrap().into();
    assert_eq!((r.code, fs::read(dir.join(v)).unwrap()), (1, whole));
}

/// Неверные ключи: журнал всё равно о них говорит. FR-CLI-014.
#[test]
fn journal_of_bad_arguments() {
    let dir = folder("badlog");
    fs::copy(example("uc-05.json"), dir.join("v.json")).unwrap();
    let start =
        |args: &[&str]| -> Run { program().current_dir(&dir).args(args).output().unwrap().into() };
    // Ключ -log стоит после неверного
    let r = start(&["-foo", "-log", "l.txt"]);
    let first = text(&dir.join("l.txt"));
    assert_eq!(r.code, 1);
    assert!(
        first.contains("Неизвестный ключ: -foo") && first.ends_with("возврата: 1\n"),
        "{first}"
    );
    // Старый журнал без -force цел, с ним — заменён
    let r = start(&["-calc", "v.json", "-log", "l.txt", "-pade", "5"]);
    assert_eq!((r.code, text(&dir.join("l.txt"))), (1, first));
    assert!(r.err.contains("Журнал: не удалось записать файл l.txt: Файл уже есть"), "{}", r.err);
    assert_eq!(start(&["-pade", "5", "-LOG=l.txt", "-force"]).code, 1);
    assert!(text(&dir.join("l.txt")).contains("Ключ /pade: 2, 4, 6, 8 или 10"));
    // Испорченный вариант не узнать, но он назван в -calc
    fs::write(dir.join("bad.json"), "испорчен").unwrap();
    let r = start(&["-x", "-log", "./bad.json", "-force", "-calc", "bad.json"]);
    assert_eq!(r.code, 1);
    let want = "ключ: -x. Журнал не записан: /log и /calc указывают на один файл";
    assert!(r.err.contains(want), "{}", r.err);
    assert_eq!(text(&dir.join("bad.json")), "испорчен");
}

/// Сетевой путь к файлу своего же диска. Только Windows, и скрытая папка диска
/// есть не у всех.
fn network_path(file: &Path, whole: &[u8]) -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    let full = fs::canonicalize(file).unwrap();
    let full = full.to_str().unwrap().trim_start_matches(r"\\?\").replacen(':', "$", 1);
    let network = format!(r"\\localhost\{full}");
    fs::read(&network).is_ok_and(|data| data == whole).then_some(network)
}

/// Вариант не заменяется и не дописывается никогда: ни под другим именем того же
/// файла, ни чужой, ни с -force. FR-CLI-016.
#[test]
fn variant_is_never_overwritten() {
    let dir = folder("alias");
    let v = dir.join("v.json");
    let whole = fs::read(example("uc-05.json")).unwrap();
    fs::write(&v, &whole).unwrap();
    fs::hard_link(&v, dir.join("link.csv")).unwrap();
    let newer = String::from_utf8(whole.clone()).unwrap();
    let newer = newer.replacen("\"version\": 3", "\"version\": 4", 1);
    fs::write(dir.join("newer.txt"), &newer).unwrap();
    fs::write(dir.join("old.tab"), b"*W 1\r\n*R 1\r\n").unwrap();
    let mut targets: Vec<String> = ["link.csv", "newer.txt", "old.tab"].map(String::from).to_vec();
    match network_path(&v, &whole) {
        Some(network) => targets.push(network),
        None => eprintln!("сетевого пути нет: не проверен"),
    }
    for target in &targets {
        let before = fs::read(dir.join(target)).unwrap();
        for args in [
            &["-bode", target, "-force"][..],
            &["-tab", target, "-append"],
            &["-tab", target, "-append", "-force"],
            &["-log", target, "-force"],
            &["-log", target, "-force", "лишний"],
        ] {
            let r: Run = program()
                .current_dir(&dir)
                .args(["-calc", "v.json"])
                .args(args)
                .output()
                .unwrap()
                .into();
            assert_eq!(
                r.code,
                if args.len() == 4 && args[3] == "лишний" { 1 } else { 4 },
                "{args:?}"
            );
            assert!(r.err.contains(&format!("{target}: Это файл варианта")), "{args:?} {}", r.err);
            assert_eq!(fs::read(dir.join(target)).unwrap(), before, "{args:?}");
            assert_eq!(fs::read(&v).unwrap(), whole, "{args:?}");
        }
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
}

/// Дописать можно только в файл таблиц и в пустой. FR-CLI-016.
#[test]
fn tables_are_appended_only_to_tables() {
    let dir = folder("append");
    let v = example("uc-05.json");
    let date = ["-date", "2026-12-24 01:02:03"];
    let put = |name: &str, more: &[&str]| -> Run {
        let args = [&["-tab", name], &date[..], more].concat();
        program().current_dir(&dir).arg("-calc").arg(&v).args(args).output().unwrap().into()
    };
    fs::write(dir.join("o.csv"), "t;y\n0;1\n").unwrap();
    for more in [&["-append"][..], &["-append", "-force"]] {
        let r = put("o.csv", more);
        assert_eq!(r.code, 4, "{}", r.err);
        assert!(r.err.contains("Это не файл таблиц, дописать в него нельзя."), "{}", r.err);
        assert_eq!(fs::read(dir.join("o.csv")).unwrap(), b"t;y\n0;1\n");
    }
    fs::write(dir.join("t.tab"), "").unwrap();
    // -force при этом не превращает «дописать» в «заменить»
    for (n, more) in [&["-append"][..], &["-append"], &["-append", "-force"]].iter().enumerate() {
        assert_eq!(put("t.tab", more).code, 0);
        let data = fs::read(dir.join("t.tab")).unwrap();
        let blocks = data.windows(19).filter(|w| *w == date[1].as_bytes()).count();
        assert_eq!(blocks, 3 * (n + 1), "{more:?}");
    }
    assert_eq!(put("t.tab", &["-force"]).code, 0);
    assert_eq!(put("t.tab", &[]).code, 4);
    assert_eq!(put("new.tab", &["-append"]).code, 0);
    assert_eq!(fs::read(dir.join("t.tab")).unwrap(), fs::read(dir.join("new.tab")).unwrap());
}

/// Замена — новым файлом на место прежнего, а не записью поверх: второе имя
/// прежнего файла хранит прежнее. Ссылка остаётся ссылкой.
#[test]
fn replacement_is_a_new_file_and_links_stay() {
    let dir = folder("replace");
    let v = example("uc-05.json");
    fs::write(dir.join("a.csv"), "старое").unwrap();
    fs::hard_link(dir.join("a.csv"), dir.join("second.csv")).unwrap();
    calc(&dir, &v, &["-roots", "a.csv", "-force"]);
    assert_eq!(text(&dir.join("second.csv")), "старое");
    assert!(text(&dir.join("a.csv")).starts_with("type;n;re;im\n"));
    let link = dir.join("link.csv");
    #[cfg(unix)]
    std::os::unix::fs::symlink("second.csv", &link).unwrap();
    #[cfg(windows)]
    if let Err(e) = std::os::windows::fs::symlink_file("second.csv", &link) {
        eprintln!("ссылки без прав не создать, не проверено: {e}");
        return;
    }
    calc(&dir, &v, &["-roots", "link.csv", "-force"]);
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(text(&dir.join("second.csv")), text(&dir.join("a.csv")));
}

/// Файл открыт в другой программе — так и сказано, прежний цел, временных нет.
#[cfg(windows)]
#[test]
fn file_open_in_another_program() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = folder("busy");
    let v = example("uc-05.json");
    calc(&dir, &v, &["-tab", "o.tab"]);
    let old = fs::read(dir.join("o.tab")).unwrap();
    let busy = "Файл занят другой программой.";
    // Общий доступ другой программы: никакого, чтение (так держит файл Excel),
    // чтение и запись
    let held = "Нет доступа, или файл открыт в другой программе.";
    for (share, more, want) in [
        (0, "-force", busy),
        (0, "-append", busy),
        (1, "-force", busy),
        (1, "-append", busy),
        (3, "-force", held),
    ] {
        let hold = fs::OpenOptions::new().read(true).share_mode(share).open(dir.join("o.tab"));
        let args = ["-tab", "o.tab", more];
        let r: Run =
            program().current_dir(&dir).arg("-calc").arg(&v).args(args).output().unwrap().into();
        drop(hold.unwrap());
        assert_eq!(r.code, 4, "{share} {more}");
        assert!(r.err.contains(want), "{share} {more}: {}", r.err);
        assert_eq!(fs::read(dir.join("o.tab")).unwrap(), old);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }
}

/// Причина отказа диска названа верно.
#[test]
fn wrong_paths_are_named() {
    let dir = folder("paths");
    let v = example("uc-05.json");
    fs::write(dir.join("a.csv"), "мой файл").unwrap();
    fs::create_dir(dir.join("папка")).unwrap();
    let mut cases =
        vec![("a.csv/x/b.csv", "На месте папки a.csv стоит файл."), ("папка", "Это не файл.")];
    if cfg!(windows) {
        cases.push(("a<b.csv", "Недопустимое имя файла."));
    }
    for (name, want) in cases {
        for more in [&[][..], &["-force"]] {
            let r: Run = program()
                .current_dir(&dir)
                .arg("-calc")
                .arg(&v)
                .args(["-roots", name])
                .args(more)
                .output()
                .unwrap()
                .into();
            assert_eq!(r.code, 4, "{name}");
            assert!(r.err.contains(&format!("{name}: {want}")), "{}", r.err);
        }
    }
    assert_eq!(text(&dir.join("a.csv")), "мой файл");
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
        "calc",
        "A Х",
        "order",
        "bode",
        "nyquist",
        "ach",
        "step",
        "roots",
        "quality",
        "tf",
        "tab",
        "log",
        "min",
        "minreport",
        "mincurve",
        "arange",
        "brange",
        "treg",
        "threads",
        "openpt",
        "pade",
        "mode",
        "wmin",
        "wmax",
        "points",
        "tmax",
        "tpoints",
        "band",
        "force",
        "append",
        "dos",
        "date",
        "help",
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

/// Наибольшее число шагов выдачи и на один больше. FR-CLI-010.
#[test]
fn step_count_limit() {
    let dir = folder("limit");
    let v = example("uc-05.json");
    // Сам процесс такой длины считает тест two_million_nodes
    calc(&dir, &v, &["-tpoints", "2000000", "-roots", "r.csv"]);
    let args = ["-tpoints", "2000001", "-step", "s2.csv"];
    let r: Run =
        program().current_dir(&dir).arg("-calc").arg(&v).args(args).output().unwrap().into();
    assert_eq!(r.code, 1);
    assert!(r.err.contains("Ключ /tpoints: от 10 до 2000000"), "{}", r.err);
}

/// Полоса и диапазон доходят до показателей. FR-CLI-006, FR-CLI-012.
#[test]
fn quality_follows_band_and_range() {
    let dir = folder("band");
    let v = example("uc-05.json");
    let common = ["-A", "2.037", "-tmax", "40"];
    calc(&dir, &v, &[&common[..], &["-tpoints", "20000", "-step", "s.csv"]].concat());
    let s = table(&dir.join("s.csv"));
    let end = 2.037 / 3.037;
    for band in ["2", "5", "10"] {
        // Последний выход из полосы — по кривой, независимо от программы
        let half = band.parse::<f64>().unwrap() / 100.0 * end;
        let last = s["y"].iter().rposition(|y| (y - end).abs() > half).unwrap();
        let q = quality(&dir, &v, &[&common[..], &["-band", band]].concat());
        let got = q[&format!("Время регулирования tр (±{band} %)")];
        assert!((s["t"][last]..=s["t"][last + 1] + 1e-3).contains(&got), "{band}: {got}");
    }
    let q = quality(&dir, &v, &common);
    assert!(q.contains_key("Частота среза ωс") && q.contains_key("Критическая частота ω180"));
    // Пять значащих цифр
    let all = text(&dir.join("q.txt"));
    assert!(all.contains("ω от 0.0001 до 10000"), "{all}");
    assert!(all.contains("\nПоказатель колебательности M = 1.3248\n"), "{all}");
    // Срез — около 1, ω180 — около 2,68
    let q = quality(&dir, &v, &[&common[..], &["-wmin", "2", "-wmax", "10"]].concat());
    assert!(text(&dir.join("q.txt")).contains("ω от 2 до 10"));
    assert!(!q.contains_key("Частота среза ωс") && q.contains_key("Критическая частота ω180"));
    let q = quality(&dir, &v, &[&common[..], &["-wmax", "2"]].concat());
    assert!(q.contains_key("Частота среза ωс") && !q.contains_key("Критическая частота ω180"));
}

/// Канал без числителя — свойство схемы: пишется всё, что есть, а о пропущенном —
/// предупреждение. FR-CLI-012.
#[test]
fn channel_without_numerator() {
    let dir = folder("zero");
    // H = 0: нет разомкнутой системы, замкнутая есть
    let r =
        calc(&dir, &example("uc-02.json"), &["-tab", "t.tab", "-roots", "r.csv", "-quality", "q"]);
    for want in [
        "Таблицы Control.tab: нет таблицы «частоты»: MSG-013.",
        "Показатели качества: частота среза и запасы: MSG-013.",
    ] {
        assert!(r.err.contains(&format!("Предупреждение: {want}")), "{want}: {}", r.err);
    }
    let tab = fs::read(dir.join("t.tab")).unwrap();
    assert_eq!(tab.windows(72).filter(|w| w.iter().all(|b| *b == b'-')).count(), 4);
    assert_eq!(table(&dir.join("r.csv"))["re"].len(), 4);
    let r = [&["-nyquist", "n.csv"][..], &["-bode", "b.csv"]].map(|args| -> Run {
        let v = example("uc-02.json");
        program().current_dir(&dir).arg("-calc").arg(&v).args(args).output().unwrap().into()
    });
    assert_eq!(r.map(|r| r.code), [3, 3]);
    // Корни не разделены, частот нет: писать нечего, файла нет
    let product: Vec<_> = (1..=20).map(|i| format!("(p+{i})")).collect();
    let formula = format!("1/({})", product.join("*"));
    let v = with_link(&dir, "uc-02.json", "W", 21, &[], Some(&formula));
    let args = ["-mode", "1.1", "-tab", "none.tab"];
    let r: Run =
        program().current_dir(&dir).arg("-calc").arg(&v).args(args).output().unwrap().into();
    assert_eq!((r.code, dir.join("none.tab").exists()), (3, false), "{}", r.err);
    // R = 0: нет и замкнутой. У /quality остаются корни и процесс, у /tab — корни
    let v = with_link(&dir, "uc-05.json", "R", 1, &["0"], None);
    let r = calc(&dir, &v, &["-quality", "q0"]);
    assert!(r.err.contains("Показатели качества: АЧХ замкнутой системы: MSG-013."), "{}", r.err);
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

/// Осциллятор с кубической силой: ошибка растёт сама и к 40 с доходит до первой
/// цифры. Замечание выводится и тогда, когда процесс потом уходит в бесконечность.
#[test]
fn sensitive_process_is_reported() {
    let dir = folder("sensitive");
    let write = |name: &str, law: &str, kind: u8, f: &str| {
        let element = |position: &str, kind: u8, params: &str| {
            format!(
                r#"{{"position": "{position}", "type": {kind}, "selected": true, "params": [{params}]}}"#
            )
        };
        let elements = [
            element("W", 3, r#""1", "1""#),
            element("R", 1, r#""1""#),
            element("H", 1, r#""0""#),
            r#"{"position": "G", "type": 21, "selected": true, "params": [], "formula": "9/(p^2+0.9p)"}"#
                .to_owned(),
            element("N", 7, law),
            element("f", kind, f),
            element("g", 1, ""),
            element("v", 3, r#""0.5", "3.6""#),
            element("z", 1, ""),
        ];
        let v = dir.join(name);
        let head = r#""format": "TAU-4 CONTROL variant", "version": 3, "order": "N""#;
        fs::write(&v, format!("{{{head}, \"elements\": [{}]}}", elements.join(", "))).unwrap();
        v
    };
    let cubic = r#""-1", "0", "1""#;
    let calm = write("calm.json", cubic, 1, r#""0""#);
    let r = calc(&dir, &calm, &["-tmax", "5", "-tpoints", "50", "-step", "a.csv"]);
    assert!(!r.err.contains("гарантирована"), "{}", r.err);
    // До конца: ступень в 40 с делает кривую большой, а ошибка была раньше
    let jump = write("jump.json", cubic, 6, r#""300", "40""#);
    let r = calc(&dir, &jump, &["-tmax", "41", "-tpoints", "410", "-step", "b.csv"]);
    let note = "Кривая гарантирована до t = 8.";
    assert!(r.err.contains(note), "{}", r.err);
    // Раньше конца: и отказ, и замечание
    let law = r#""-1", "0", "1", "0", "-0.00000001""#;
    let blow = write("blow.json", law, 6, r#""20000", "40""#);
    let r = attempt(&dir, &blow, &["-tmax", "45", "-tpoints", "450", "-step", "c.csv"]);
    assert_eq!(r.code, 3, "{}", r.err);
    assert!(r.err.contains("Процесс не досчитан. Число больше предела."), "{}", r.err);
    assert!(
        r.err.contains(note) && r.err.contains("второй, более точный расчёт расходится с ней на"),
        "{}",
        r.err
    );
}

/// Примеры ревью RV-5.6-bug007-1: ломаная с 74 пересечениями и кусочно-постоянный u.
/// Показатели такой кривой не выводятся, лучший вариант поиска — с замечанием.
#[test]
fn doubtful_numbers_are_not_printed() {
    let dir = folder("doubtful");
    let element = |position: &str, body: &str| {
        format!(r#"{{"position": "{position}", "selected": true, {body}}}"#)
    };
    let list =
        |params: &[&str]| params.iter().map(|p| format!("\"{p}\"")).collect::<Vec<_>>().join(", ");
    let link =
        |kind: u8, params: &[&str]| format!(r#""type": {kind}, "params": [{}]"#, list(params));
    let formula = |f: &str| format!(r#""type": 21, "params": [], "formula": "{f}""#);
    let write = |name: &str, own: [String; 5]| {
        let [w, g, n, f, v] = own;
        let all = [
            element("W", &w),
            element("R", &link(1, &["1"])),
            element("H", &link(1, &["0"])),
            element("G", &g),
            element("N", &n),
            element("f", &f),
            element("g", &link(1, &[])),
            element("v", &v),
            element("z", &link(1, &[])),
        ];
        let path = dir.join(name);
        let head = r#""format": "TAU-4 CONTROL variant", "version": 3, "order": "N", "letters": {"A": "1"}"#;
        fs::write(&path, format!("{{{head}, \"elements\": [{}]}}", all.join(", "))).unwrap();
        path
    };
    let table = [
        "-1952", "-2013", "-781", "486.4", "-0.7536", "0", "0.7536", "0", "781", "-520.1", "1952",
        "2541",
    ];
    let broken = write(
        "broken.json",
        [
            link(3, &["1", "1"]),
            formula("12.81/(p^2+0.861p)"),
            link(12, &table),
            link(1, &["0"]),
            link(3, &["447.1", "3.563"]),
        ],
    );
    let square = write(
        "square.json",
        [
            link(3, &["A", "1"]),
            link(20, &["1", "0.1"]),
            link(7, &["0", "1.9"]),
            link(1, &["1"]),
            link(1, &[]),
        ],
    );
    for (v, to, from) in [(&broken, "30", "8."), (&square, "10", "4.")] {
        let args =
            ["-force", "-tmax", to, "-tpoints", "400", "-quality", "q.txt", "-step", "s.csv"];
        let r = calc(&dir, v, &args);
        let note = format!("Кривая гарантирована до t = {from}");
        assert_eq!(r.err.matches(&note).count(), 1, "{}", r.err);
        let q = text(&dir.join("q.txt"));
        // Те же слова, что в окне, и момент рядом
        let why = format!("σ: кривая гарантирована не до конца окна, а до t = {from}");
        assert!(q.contains(&why), "{q}");
    }
    let args = ["-arange", "0.5:1.5:0.5", "-treg", "10", "-min", "m.csv", "-minreport", "r.txt"];
    let r = calc(&dir, &square, &args);
    let note = "вариант ненадёжен: его кривая гарантирована до t = ";
    assert!(r.err.contains(note), "{}", r.err);
    assert!(text(&dir.join("r.txt")).contains(note));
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

// --- Поиск минимума ---------------------------------------------------------------------

/// Команда в папке; код — любой.
fn attempt(dir: &Path, variant: &Path, args: &[&str]) -> Run {
    program().current_dir(dir).arg("-calc").arg(variant).args(args).output().unwrap().into()
}

/// Файлы поиска — те же числа, что у ядра, до бита, при любом числе потоков.
#[test]
fn minimum_matches_the_core() {
    use tay4_control::minimum::Range;
    use tay4_control::tables::{Fields, Minimum, Setup};
    use tay4_control::{LetterValues, Mode, NumberText, files};
    let dir = folder("minimum");
    let v = example("uc-06.json");
    let number = |t: &str| NumberText::parse(t).unwrap();
    let variant = files::read(&fs::read(&v).unwrap(), "x.json").unwrap().variant;
    for mode in ["main", "1.1"] {
        let fields = Fields {
            a: Some(Range { from: number("0.2"), to: number("4.7"), step: number("0.3") }),
            curves: true,
            ..Fields::default()
        };
        let setup = Setup {
            mode: if mode == "main" { Mode::Main } else { Mode::Compat11 },
            ..Setup::default()
        };
        let letters = LetterValues::from(&variant.letters);
        let mut want = Minimum::new(&variant, &letters, setup, &fields).unwrap();
        assert!(want.run(&(), &()));
        let mut all = Vec::new();
        for threads in ["1", "2", "3", "8", "16"] {
            let args = ["-arange", "0.2:4.7:0.3", "-mode", mode, "-threads", threads, "-force"];
            let out = ["-min", "m.csv", "-minreport", "r.txt", "-mincurve", "c.csv"];
            let r = calc(&dir, &v, &[&args[..], &out].concat());
            assert!(!r.err.contains('\r'), "ход счёта — только на консоль");
            all.push(["m.csv", "r.txt", "c.csv"].map(|f| fs::read(dir.join(f)).unwrap()));
        }
        assert!(all.windows(2).all(|w| w[0] == w[1]));
        let text_ = text(&dir.join("m.csv"));
        assert!(text_.starts_with("n;A;B;I1;I2;treg;T;code\n0;0.2;0;"), "{text_}");
        let got = table(&dir.join("m.csv"));
        let codes: Vec<_> = text_.lines().skip(1).map(|l| l.rsplit(';').next().unwrap()).collect();
        let same = |x: f64, want: Option<f64>| want.map_or(x.is_nan(), |w| w == x);
        let mut skipped = 0;
        for (i, row) in want.rows().enumerate() {
            let s = row.scores();
            assert!(same(got["n"][i], Some(i as f64)) && same(got["A"][i], row.letters[0]));
            for (k, name) in ["I1", "I2", "treg"].into_iter().enumerate() {
                assert!(same(got[name][i], s.map(|s| s.values[k])), "{i} {name}");
            }
            assert!(same(got["T"][i], s.map(|s| s.horizon)));
            assert_eq!(codes[i], row.code());
            skipped += usize::from(s.is_none());
        }
        assert_eq!((got["n"].len(), codes.len()), (16, 16));
        assert!((1..16).contains(&skipped), "{skipped}");
        let curves = text(&dir.join("c.csv"));
        let mut lines = curves.lines();
        assert_eq!(lines.next(), Some("criterion;n;t;e"));
        let best = want.report().best;
        for ((curve, best), name) in want.best_curves().iter().zip(best).zip(["I1", "I2", "treg"]) {
            let (curve, n) = (curve.unwrap(), best.unwrap().number);
            for (t, e) in curve.t.iter().zip(curve.column(0)) {
                let row: Vec<_> = lines.next().unwrap().split(';').collect();
                assert_eq!(row[..2], [name, &n.to_string()]);
                assert_eq!([row[2], row[3]].map(|x| x.parse::<f64>().unwrap()), [*t, *e]);
            }
        }
        assert_eq!(lines.next(), None);
        let report = text(&dir.join("r.txt"));
        let best = best[0].unwrap();
        for want in [
            "Качество процесса оценивается по трём критериям\n",
            "3. Время регулирования tрег\n",
            "\nA от 0.2 до 4.7 с шагом 0.3\n",
            &format!("\nПросчитано вариантов: {} из 16\n", 16 - skipped),
            &format!(
                "\n  unstable: неустойчив или затухает медленнее 0.03 1/с — {skipped}, первый n = {}\n",
                16 - skipped
            ),
            &format!("\nЛучший по I1: n = {}, A = {}, I1 = ", best.number, best.letters[0]),
        ] {
            assert!(report.contains(want), "{want}: {report}");
        }
        for (k, name) in ["I1", "I2", "treg"].into_iter().enumerate() {
            let best = want.report().best[k].unwrap();
            let start = format!(
                "Лучший по {name}: n = {}, A = {}, {name} = ",
                best.number, best.letters[0]
            );
            let line = report.lines().find_map(|l| l.strip_prefix(&start)).unwrap();
            assert!((line.parse::<f64>().unwrap() / best.scores.values[k] - 1.0).abs() < 1e-4);
        }
        let common = report.contains("I1 и I2 всех вариантов посчитаны на отрезке [0; ");
        let own = report.contains("I1 и I2 каждого варианта посчитаны на своём отрезке [0; T]");
        assert_eq!((common, own), (mode == "main", mode == "1.1"));
    }
    // Q-033: в режиме 1.1 — предупреждение в вывод ошибок; при заданном tрег его нет
    let args = ["-arange", "0.2:3:0.4", "-mode", "1.1", "-min", "m.csv", "-force"];
    let r = calc(&dir, &v, &args);
    assert!(
        r.err.contains("Предупреждение: Поиск минимума: I1 и I2 каждого варианта"),
        "{}",
        r.err
    );
    let r = calc(&dir, &v, &[&args[..], &["-treg", "12", "-minreport", "r.txt"]].concat());
    assert_eq!(r.err, "");
    let report = text(&dir.join("r.txt"));
    assert!(report.contains("по двум критериям") && report.contains("задано: 12 с"), "{report}");
    assert!(!report.contains("Лучший по treg"));
    // Больше 50 с не бывает: FR-MIN-004
    let r = calc(&dir, &v, &["-arange", "1:2:1", "-treg", "80", "-minreport", "r.txt", "-force"]);
    let want = "время регулирования 80 с заменено на 50 с";
    assert!(r.err.contains(want) && text(&dir.join("r.txt")).contains(want), "{}", r.err);
}

/// Поля поняты не буквально — об этом сказано; иначе предупреждений нет.
#[test]
fn minimum_field_warnings() {
    let dir = folder("minimum7");
    let v = example("uc-05.json");
    let start = |args: &[&str]| {
        let r =
            calc(&dir, &v, &[&["-force", "-min", "m.csv", "-minreport", "r.txt"], args].concat());
        (r.err, text(&dir.join("r.txt")), table(&dir.join("m.csv")))
    };
    let (err, report, m) = start(&["-arange", "0.2:3:0.4", "-treg", "50"]);
    assert_eq!((err.as_str(), *m["A"].last().unwrap()), ("", 3.0));
    assert!(!report.contains("заменено") && !report.contains("последнее A"), "{report}");
    for (range, end) in [("0.1:3:0.4", 2.9), ("0.2:1.3:0.4", 1.4)] {
        let (err, report, m) = start(&["-arange", range, "-treg", "5"]);
        let to = range.split(':').nth(1).unwrap();
        let want = format!("шаг не укладывается в диапазон: последнее A — {end}, а не {to}\n");
        assert!(err.contains(&format!("Предупреждение: Поиск минимума: {want}")), "{err}");
        assert!(report.contains(&want), "{report}");
        assert_eq!(m["A"].last(), Some(&end));
    }
    // T — десятичное число без хвоста
    for (settling, want) in [("0.7", 0.7), ("0.35", 0.35), ("4.52", 4.55)] {
        let (_, _, m) = start(&["-arange", "1:2:1", "-treg", settling]);
        assert_eq!(m["T"], [want; 2]);
    }
    // Отрицательное значение буквы в строке лучшего и число потоков
    for threads in ["2", "5"] {
        let args = ["-force", "-arange", "-0.5:-0.1:0.2", "-treg", "5", "-min", "m.csv"];
        let r = calc(&dir, &v, &[&args[..], &["-threads", threads]].concat());
        assert!(r.out.contains(&format!("Потоков счёта: {threads}\n")), "{}", r.out);
        assert!(r.out.contains("Лучший по I1: n = 2, A = -0.1, I1 = "), "{}", r.out);
    }
}

/// Две буквы, буква без диапазона, порядок обхода.
#[test]
fn minimum_over_two_letters() {
    let dir = folder("minimum2");
    let v = with_link(&dir, "uc-05.json", "R", 6, &["1", "B"], None);
    let r = calc(&dir, &v, &["-arange", "1:2:1", "-brange", "0.5:1.5:0.5", "-min", "m.csv"]);
    let m = table(&dir.join("m.csv"));
    assert_eq!(m["A"], [1.0, 2.0, 1.0, 2.0, 1.0, 2.0]);
    assert_eq!(m["B"], [0.5, 0.5, 1.0, 1.0, 1.5, 1.5]);
    assert!(r.out.contains("Просчитано вариантов: 6 из 6"), "{}", r.out);
    assert!(r.out.contains(", B = "), "{}", r.out);
    // B без диапазона — на своём значении: те же числа, что у строк с B = 1
    let args = ["-B", "1", "-arange", "1:2:1", "-treg", "10"];
    calc(&dir, &v, &[&args[..], &["-min", "one.csv", "-minreport", "r.txt"]].concat());
    assert!(text(&dir.join("r.txt")).contains("\nB = 1\n"));
    let both = ["-arange", "1:2:1", "-brange", "1:1:0", "-treg", "10", "-min", "both.csv"];
    calc(&dir, &v, &both);
    assert_eq!(fs::read(dir.join("one.csv")).unwrap(), fs::read(dir.join("both.csv")).unwrap());
}

/// Пропуски: лучший — среди посчитанных; причины — кодом и словами.
#[test]
fn minimum_with_uncounted_variants() {
    let dir = folder("minimum3");
    // Квантователь в скольжении: контрольное число М-G-011
    let w = ("W", 21, &[][..], Some("A/(0.5p+1)"));
    let v = with_links(&dir, "uc-01.json", &[w, ("N", 10, &["0.25"], None)]);
    let args =
        ["-arange", "0.5:5:0.5", "-treg", "8", "-force", "-min", "m.csv", "-minreport", "r.txt"];
    let r = calc(&dir, &v, &args);
    assert!(
        r.err.contains("Предупреждение: Поиск минимума: Лучшие — среди посчитанных"),
        "{}",
        r.err
    );
    assert!(r.err.contains("Скользящий режим: посчитайте в режиме совместимости (-mode 1.1)"));
    assert!(r.out.contains("Лучший по I1: n = 6, A = 3.5, I1 = "), "{}", r.out);
    assert_eq!(text(&dir.join("m.csv")).matches(";;;;;slidingMode\n").count(), 5);
    let report = text(&dir.join("r.txt"));
    assert!(
        report.contains(
            "Пропущено 5: не посчитаны — 5\n  slidingMode: скользящий режим — 5, первый n = "
        ),
        "{report}"
    );
    let r = calc(&dir, &v, &[&args[..], &["-mode", "1.1"]].concat());
    assert!(
        r.out.contains("Просчитано вариантов: 10 из 10") && r.out.contains("A = 5, I1"),
        "{}",
        r.out
    );
}

/// Итог называет то, чему нельзя верить до конца: край диапазона, почти равный
/// вариант, короткий импульс.
#[test]
fn minimum_report_names_doubts() {
    let dir = folder("minimum6");
    let v = example("uc-05.json");
    let args = ["-mode", "1.1", "-arange", "0.5:12:0.5", "-minreport", "r.txt", "-force"];
    calc(&dir, &v, &args);
    let report = text(&dir.join("r.txt"));
    let part = |name: &str| {
        let start = report.find(&format!("Лучший по {name}: ")).unwrap();
        report[start..].split("\n\n").next().unwrap().to_owned()
    };
    // Соседи 4 и 4,5 по I2 различаются меньше ошибки прямоугольников
    assert!(part("I2").contains("\n  Вариант n = 7 не хуже в пределах ошибки счёта"), "{report}");
    assert!(!part("I1").contains("диапазона"), "{report}");
    let edge = "\n  A — в начале диапазона: минимум может лежать за ним";
    assert!(part("treg").contains(edge), "{report}");
    calc(&dir, &v, &["-arange", "0.5:3:0.5", "-minreport", "r.txt", "-force"]);
    let edge = "A — в конце диапазона: минимум может лежать за ним";
    assert!(text(&dir.join("r.txt")).contains(edge));
    let v = with_link(&dir, "uc-05.json", "f", 9, &["1", "0.0001", "0"], None);
    let r = calc(&dir, &v, &[&args[..], &["-treg", "5"]].concat());
    let want = "вариантов с оговоркой «импульс воздействия короче шага счёта»: 24";
    assert!(r.err.contains(want), "{}", r.err);
    assert!(text(&dir.join("r.txt")).contains(want));
}

/// Перебор не начался, прерван ошибкой или пуст. FR-MIN-009, FR-MIN-012.
#[test]
fn minimum_refusals() {
    let dir = folder("minimum4");
    let start = |v: &Path, args: &[&str], code: i32, want: &str| {
        let r = attempt(&dir, v, args);
        assert_eq!(r.code, code, "{args:?} {}", r.err);
        assert!(r.err.contains(want), "{args:?}: {}", r.err);
        r
    };
    let v = example("uc-05.json");
    for (args, want) in [
        (&["-min", "m.csv"][..], "Поиску минимума нужен ключ /arange или /brange"),
        (&["-minreport", "m.csv", "-treg", "5"], "Поиску минимума нужен ключ /arange или /brange"),
        (&["-arange", "0:1:0.1"], "Ключ /arange действует только вместе с /min, /minreport"),
        (&["-treg", "5", "-step", "s.csv"], "Ключ /treg действует только вместе с /min"),
        (&["-min", "m.csv", "-arange", "0:1"], "Ключ /arange: нужно ОТ:ДО:ШАГ"),
        (&["-min", "m.csv", "-arange", "0:1:0.1:2"], "Ключ /arange: нужно ОТ:ДО:ШАГ"),
        (&["-min", "m.csv", "-arange", "0::0.1"], "Неверное число у ключа /arange"),
        (&["-min", "m.csv", "-arange", "0:1:x"], "Неверное число у ключа /arange: x"),
        (&["-min", "m.csv", "-arange", "0:1:0"], "Диапазон A: шаг равен нулю"),
        (
            &["-min", "m.csv", "-brange", "1:0:1"],
            "Диапазон B: от 1 до 0 шаг должен быть отрицательным, -1",
        ),
        (&["-min", "m.csv", "-arange", "0:1:1e-5"], "Диапазон A: значений больше 10001"),
        (
            &["-min", "m.csv", "-arange", "1:2:1e-11"],
            "Диапазон A: шаг слишком мал, нужно больше 1e-10",
        ),
        (
            &["-min", "m.csv", "-arange", "3:0.5:0.5"],
            "Диапазон A: от 3 до 0.5 шаг должен быть отрицательным, -0.5",
        ),
        (
            &["-min", "m.csv", "-arange", "0.5:3:-0.5"],
            "Диапазон A: от 0.5 до 3 шаг должен быть положительным, 0.5",
        ),
        (
            &["-min", "m.csv", "-arange", "0:1000:1", "-brange", "0:1000:1"],
            "Вариантов 1002001, а можно не больше 1000000",
        ),
        (&["-min", "m.csv", "-arange", "0:1:1", "-treg", "0"], "нужно положительное число"),
        (&["-min", "m.csv", "-arange", "0:1:1", "-threads", "0"], "Ключ /threads: от 1 до 256"),
        (&["-min", "m.csv", "-arange", "0:1:1", "-minreport", "m.csv"], "указывают на один файл"),
        (&["-min", "-arange", "0:1:1"], "У ключа -min нет значения"),
    ] {
        start(&v, args, 1, want);
    }
    let range = ["-min", "m.csv", "-arange", "0:1:0.5"];
    start(&example("uc-01.json"), &range, 3, "MSG-006. Нет буквенных параметров.");
    start(
        &v,
        &["-min", "m.csv", "-brange", "0:1:1"],
        3,
        "Диапазон B задан, а буквы B в схеме нет.",
    );
    let why = "MSG-015. Ни один вариант не просчитан. Система нелинейна: время регулирования";
    start(&example("uc-07.json"), &range, 3, why);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    // Все неустойчивы: файлы есть, лучших нет, код 3
    let args = ["-min", "m.csv", "-minreport", "r.txt", "-mincurve", "c.csv", "-arange", "20:30:5"];
    let r = start(&v, &args, 3, "MSG-015. Ни один вариант не просчитан.");
    assert_eq!(r.err.matches("MSG-015").count(), 1);
    assert_eq!(text(&dir.join("m.csv")).matches(";;;;unstable\n").count(), 3);
    assert_eq!(text(&dir.join("c.csv")), "criterion;n;t;e\n");
    let report = text(&dir.join("r.txt"));
    assert!(report.contains("MSG-015") && !report.contains("Лучший"), "{report}");
    assert!(!report.contains("Счёт прерван"), "{report}");
    // Все узлы пропущены из-за запаздывания в G: режим 1.1, MSG-072
    let late = [
        ("W", 21, &[][..], Some("1/(p+1)")),
        ("N", 8, &["1", "10"], None),
        ("G", 20, &["0.5", "A"], None),
    ];
    let late = with_links(&dir, "uc-01.json", &late);
    let args = ["-mode", "1.1", "-treg", "10", "-arange", "0.001:0.002:0.001", "-min", "l.csv"];
    let r = start(&late, &args, 3, "Поиск минимума: MSG-072.");
    assert!(!r.err.contains("MSG-015"), "{}", r.err);
    assert_eq!(text(&dir.join("l.csv")).matches(";;;;delayBelowStep\n").count(), 2);
    // Ошибка на третьем варианте: два первых записаны
    let bad = with_link(&dir, "uc-05.json", "f", 8, &["1", "A"], None);
    let args =
        ["-force", "-treg", "5", "-min", "m.csv", "-minreport", "r.txt", "-arange", "2:-3:-1"];
    start(&bad, &args, 3, "Поиск минимума: счёт прерван на варианте n = 2: MSG-007.");
    let m = text(&dir.join("m.csv"));
    assert_eq!((m.lines().count(), m.matches(";;;;notCounted\n").count()), (7, 4), "{m}");
    let report = text(&dir.join("r.txt"));
    for want in [
        "Последний посчитанный вариант: 1 по A, 0 по B",
        "Лучшие — среди посчитанных",
        "Лучший по I1",
    ] {
        assert!(report.contains(want), "{want}: {report}");
    }
}

/// Поиск собирает свои системы: значения A в варианте могут и не годиться. Прочие
/// файлы от поиска не зависят. Правила о файлах — общие.
#[test]
fn minimum_among_other_files() {
    let dir = folder("minimum5");
    // T3 = A = 0 у интегратора: система по варианту не собирается
    let v = with_link(&dir, "uc-05.json", "W", 21, &[], Some("1/(A*(p+1))"));
    let range = ["-A", "0", "-arange", "1:2:1"];
    let r = calc(&dir, &v, &[&range[..], &["-min", "m.csv"]].concat());
    assert!(r.out.contains("Просчитано вариантов: 2 из 2"), "{}", r.out);
    let both = [&range[..], &["-min", "m2.csv", "-bode", "b.csv"]].concat();
    let r = attempt(&dir, &v, &both);
    assert_eq!((r.code, dir.join("b.csv").exists()), (3, false), "{}", r.err);
    assert_eq!(fs::read(dir.join("m.csv")).unwrap(), fs::read(dir.join("m2.csv")).unwrap());
    // Занятое имя и вариант под именем результата
    let whole = fs::read(&v).unwrap();
    let name = v.file_name().unwrap().to_str().unwrap();
    fs::copy(&v, dir.join("other.json")).unwrap();
    let args = [&range[..], &["-min", "m.csv", "-minreport", "r.txt"]].concat();
    let r = attempt(&dir, &v, &args);
    assert_eq!((r.code, dir.join("r.txt").exists()), (4, true), "{}", r.err);
    let r = attempt(&dir, &v, &[&range[..], &["-force", "-mincurve", "other.json"]].concat());
    assert_eq!(r.code, 4);
    assert!(r.err.contains("Это файл варианта"), "{}", r.err);
    let r = attempt(&dir, &v, &[&range[..], &["-force", "-min", name]].concat());
    assert_eq!(r.code, 1, "{}", r.err);
    assert_eq!(
        (fs::read(&v).unwrap(), fs::read(dir.join("other.json")).unwrap()),
        (whole.clone(), whole)
    );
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
