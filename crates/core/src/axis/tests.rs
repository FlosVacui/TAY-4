use super::compat::{AxisGrid, finish_axes, str2};
use super::*;

/// Предел Int64.
const TWO_63: f64 = 9_223_372_036_854_775_808.0;

fn ticks(a: f64, b: f64, n: u32) -> Ticks {
    nice_ticks(a, b, n).unwrap()
}

fn labels(a: f64, b: f64, n: u32) -> Vec<String> {
    ticks(a, b, n).labels().collect()
}

#[test]
fn m_h_002_control_numbers() {
    // (a, b, MaxTicks) → первое деление, шаг, число делений
    let cases = [
        (0.0, 7.0, 5, 0.0, 2.0, 4),
        (0.0, 10.0, 5, 0.0, 2.0, 6),
        (-3.0, 2.0, 5, -3.0, 1.0, 6),
        (0.0, 50.0, 5, 0.0, 10.0, 6),
        (0.015, 0.065, 5, 0.02, 0.01, 5),
        (0.0, 1.0, 5, 0.0, 0.2, 6),
        (2.0, 3.0, 5, 2.0, 0.2, 6),
        // шаг 5 дал бы одно деление
        (1.3, 9.7, 4, 2.0, 2.0, 4),
        (0.0, 0.3, 3, 0.0, 0.1, 4),
    ];
    for (a, b, n, first, step, count) in cases {
        let t = ticks(a, b, n);
        assert_eq!((t.step(), t.count()), (step, count), "[{a}; {b}] / {n}");
        assert_eq!(t.values().next(), Some(first), "[{a}; {b}] / {n}");
    }
    assert_eq!(labels(0.0, 7.0, 5), ["0", "2", "4", "6"]);
    assert_eq!(labels(0.0, 0.3, 3), ["0", "0.1", "0.2", "0.3"]);
    assert_eq!(ticks(0.0, 0.3, 3).values().collect::<Vec<_>>(), [0.0, 0.1, 0.2, 3.0 * 0.1]);
    assert_eq!(ticks(-3.0, 2.0, 5).first_index(), -3);
}

#[test]
fn m_h_002_tick_on_the_edge() {
    let t = ticks(80_000.0, 80_000.03, 10);
    assert_eq!((t.step(), t.count(), t.first_index()), (0.005, 7, 16_000_000));
    let last = t.values().last().unwrap();
    // Точное деление правее края на 2,3·10⁻¹⁰ шага, но считается лежащим на нём.
    assert!((last - 80_000.03).abs() < 1e-10);
}

#[test]
fn m_h_002_empty_range_is_widened() {
    let t = ticks(1e17, 1e17, 6);
    assert_eq!((t.step(), t.count()), (20_000.0, 5));
    assert_eq!(1e17 + ldexp(1e17, -40) - 1e17, 90_944.0);
    // B ≤ A: B = A + 1
    assert_eq!(ticks(3.0, 3.0, 5), ticks(3.0, 4.0, 5));
    assert_eq!(ticks(3.0, -7.0, 5), ticks(3.0, 4.0, 5));
    assert_eq!(ticks(0.0, 0.0, 0), ticks(0.0, 1.0, 1));
}

#[test]
fn m_h_002_step_is_the_nearest_decimal() {
    // Шаг — ближайшее f64 к 1–2–5·10ⁿ, а не произведение округлённых чисел.
    for (span, n, step) in
        [(1e-5, 2, 5e-6), (1.2e-6, 4, 5e-7), (2.4e23, 4, 1e23), (0.1, 10, 0.01), (1e-7, 1, 1e-7)]
    {
        assert_eq!(ticks(0.0, span, n).step().to_bits(), f64::to_bits(step), "{span:e}");
    }
    // Точно на границах 1, 2, 5 шаг не увеличивается; за допуском 2⁻⁵⁰ — следующий.
    for step in [1.0, 2.0, 5.0, 10.0] {
        let span = 4.0 * step;
        assert_eq!(ticks(0.0, span, 4).step(), step);
        assert!(ticks(0.0, span * (1.0 + 1e-14), 4).step() > step);
        assert_eq!(ticks(0.0, span * (1.0 - 1e-14), 4).step(), step);
    }
}

#[test]
fn m_h_002_rounding_of_the_range_does_not_double_the_step() {
    // Размах в f64 чуть больше 0,3; вдали от нуля ошибка разности больше.
    for (a, b) in [(0.1, 0.4), (100.1, 100.4), (-0.4, -0.1)] {
        let t = ticks(a, b, 3);
        assert_eq!((t.step(), t.count()), (0.1, 4), "[{a}; {b}]");
    }
}

#[test]
fn m_h_002_at_least_two_ticks() {
    let t = ticks(5.4, 9.5, 2);
    assert_eq!((t.step(), t.count(), t.first_index()), (2.0, 2, 3));
    assert_eq!(t.values().collect::<Vec<_>>(), [6.0, 8.0]);
    // MaxTicks = 1: шаг понижается дважды, 10 → 5 → 2
    assert_eq!((ticks(1.3, 9.7, 1).step(), ticks(1.3, 9.7, 1).count()), (2.0, 4));
    // Перебор отрезков [i; j]/10 с любым MaxTicks.
    for i in -60..60 {
        for j in i + 1..=60 {
            for n in 1..=12 {
                let t = ticks(f64::from(i) / 10.0, f64::from(j) / 10.0, n);
                assert!(t.count() >= 2 && t.count() <= n.max(5) as usize + 1, "[{i}; {j}]/10, {n}");
            }
        }
    }
}

#[test]
fn m_h_002_edge_allowance() {
    // Край на 3 ulp левее деления: 2⁻⁵⁰·|B| шага это покрывает, 2⁻⁵² — нет.
    let b = (1e12_f64 + 6.0).next_down().next_down().next_down();
    assert_eq!(ticks(1e12, b, 6).count(), 7);
    // На 10 ulp — уже за краем.
    assert_eq!(ticks(1e12, 1e12 + 6.0 - 10.0 * ldexp(1.0, -13), 6).count(), 6);
}

#[test]
fn m_h_002_refusals() {
    assert_eq!(nice_ticks(f64::NAN, 1.0, 5), Err(Error::NotFinite));
    assert_eq!(nice_ticks(0.0, f64::INFINITY, 5), Err(Error::NotFinite));
    assert_eq!(nice_ticks(-1.7e308, 1.7e308, 5), Err(Error::RangeHigh));
    // Шаг 2·10³⁰⁸ не представим, но предыдущее число ряда годится.
    assert_eq!((ticks(0.0, 1.7e308, 1).step(), ticks(0.0, 1.7e308, 1).count()), (1e308, 2));
    assert_eq!(nice_ticks(0.0, 1e-310, 5), Err(Error::AxisTooNarrow));
    // Низ диапазона проверяется у шага, а не у размаха.
    assert_eq!(nice_ticks(0.0, 2e-300, 100), Err(Error::AxisTooNarrow));
    assert!(nice_ticks(0.0, 2e-300, 2).is_ok());
    assert_eq!(nice_ticks(1.0, 1.0_f64.next_up(), 5), Err(Error::AxisTooNarrow));
    // Наименьший размах Apply (2⁻⁴⁰ от модуля) при 100 делениях — допустим.
    for a in [1.0, 9.99, -7.3e12, 1e300] {
        assert!(nice_ticks(a, a + f64::abs(a) * ldexp(1.0, -40), 100).is_ok(), "{a}");
    }
}

#[test]
fn m_h_001_control_numbers() {
    // (mn, mx) → org, step, верх; сравнение после округления до 0,01 (Д-Т)
    let cases = [
        (0.0, 7.0, 0.0, 1.4, 7.0),
        (0.0, 10.0, 0.0, 2.0, 10.0),
        (0.015, 0.065, 0.01, 0.01, 0.06),
        (-3.0, 2.0, -3.0, 1.0, 2.0),
        (-0.5, 2.0, -0.5, 0.5, 2.0),
        (0.0, 50.0, 0.0, 10.0, 50.0),
        (0.0, 0.04, 0.0, 0.01, 0.05),
        (0.0, 0.0, 0.0, 0.01, 0.05),
        (1.0, 1.04, 1.0, 0.01, 1.05),
        (-2.0, 4.0, -2.68, 1.34, 4.02),
        // порядок концов не важен
        (7.0, 0.0, 0.0, 1.4, 7.0),
        // ноль на верхнем краю
        (-10.0, 0.0, -10.0, 2.0, 0.0),
    ];
    let cents = |v: f64| (100.0 * v).round();
    for (mn, mx, org, step, top) in cases {
        let a = nice_axis(mn, mx).unwrap();
        assert_eq!(
            (cents(a.org), cents(a.step), cents(a.top())),
            (cents(org), cents(step), cents(top)),
            "[{mn}; {mx}]"
        );
    }
    // Окно процесса [0; 10]: h = S·dx/4 = 0,005, 2000 интервалов
    let a = nice_axis(0.0, 10.0).unwrap();
    assert_eq!(5.0 * a.step / (0.01 * a.step / 4.0), 2000.0);
}

#[test]
fn m_h_001_limits() {
    assert_eq!(nice_axis(0.0, 4.6e17).unwrap().step, 9.2e16);
    assert_eq!(nice_axis(0.0, 4.7e17), Err(Error::RangeHigh));
    assert_eq!(nice_axis(-f64::MAX, f64::MAX), Err(Error::RangeHigh));
    // 5·(mx − mn) переполняется, хотя сам размах представим.
    assert_eq!(nice_axis(-1e290, f64::MAX), Err(Error::RangeHigh));
    assert_eq!(nice_axis(-5e306, 4e307), Err(Error::RangeHigh));
    assert_eq!(nice_axis(0.0, 5.0 * TWO_63 / 100.0), Err(Error::RangeHigh));
    assert_eq!(nice_axis(f64::NAN, 1.0), Err(Error::NotFinite));
    assert_eq!(nice_axis(0.0, f64::INFINITY), Err(Error::NotFinite));
    // Размах ровно 0,05 не расширяется, меньше — расширяется.
    assert_eq!(nice_axis(0.0, 0.05).unwrap().max, 0.05);
    assert_eq!(nice_axis(2.5, 2.5).unwrap().max, 2.55);
    assert_eq!(nice_axis(2.0, 1.0).map(|a| (a.min, a.max)), Ok((1.0, 2.0)));
}

#[test]
fn m_h_001_exact_thresholds() {
    // Входы, у которых сравнение 1.1 попадает ровно на порог: оно строгое.
    // org и step — после округления до 0,01 (Д-Т).
    let cents = |v: f64| (100.0 * v).round() / 100.0;
    let axis = |mn, mx| nice_axis(mn, mx).map(|a| (cents(a.org), cents(a.step))).unwrap();
    assert_eq!(axis(0.0, 0.050_005), (0.0, 0.01));
    assert_eq!(axis(-7.8, 2.599_999), (-7.8, 2.6));
    assert_eq!(axis(-15.840_000_999_999_999, 17.250_001).1, 7.92);
    assert_eq!(axis(-38.470_000_999_999_996, 28.120_001_000_000_002).1, 14.06);
    // Добавка 10⁻⁶ сама: t = 0,0100005 ещё не увеличивает шаг.
    assert_eq!(axis(0.0, 0.050_002_5), (0.0, 0.01));
}

#[test]
fn m_h_001_degenerate_branch_is_literal() {
    // k = Trunc(−4,99999991 − 10⁻⁶) = −5, s₂ < 0, шаг усекается до нуля: так
    // выходит и в точных дробях. Оси ТАУ-4 этой веткой не строятся.
    let a = nice_axis(-534_771.852_735_172_5, 0.010_052_192_369_927_085).unwrap();
    assert_eq!((a.org, a.step), (0.0, 0.0));
    // Слева от нуля почти ничего, mx > 40 000: ось не покрывает данные.
    let a = nice_axis(-0.001, 1e6).unwrap();
    assert_eq!(((100.0 * a.step).round(), (100.0 * a.top()).round()), (1_000_001.0, 5_000_005.0));
    // Справа от нуля нет клеток: шаг заменяется на 10⁴, даже если он мал.
    let a = nice_axis(-49_000.0, 2000.0).unwrap();
    assert_eq!(((100.0 * a.org).round(), (100.0 * a.step).round()), (-5_000_005.0, 1_000_001.0));
    // Поровну с двух сторон: остаётся разбиение 2 + 3.
    let a = nice_axis(-2.0, 2.0).unwrap();
    assert_eq!((a.org, a.step, a.top()), (-2.0, 1.0, 3.0));
    // Соседняя ветка без вырождения.
    let a = nice_axis(-10.0, 0.5).unwrap();
    assert_eq!(((100.0 * a.org).round(), (100.0 * a.step).round()), (-1000.0, 250.0));
}

#[test]
fn m_h_003_labels() {
    let cases = [
        (0.0, 1.0, "0", "0.00"),
        (1.4, 2.0, "1", "1.40"),
        (0.06, 0.01, "0.06", "0.06"),
        (2.5, 0.5, "2.5", "2.50"),
        (31.62, 0.01, "31.62", "31.62"),
        (100.0, 1.0, "100", "100.00"),
        (-1e-17, 1.0, "0", "-0.00"),
        (1e6, 1.0, "1E6", "1000000"),
        (1e7, 1.0, "1E7", "1000000"),
        (9.999e-5, 1.0, "9.999E-5", "0.00"),
        (-0.0, 0.01, "0", "-0.00"),
        // половина — от нуля, а не к чётному
        (2.5, 1.0, "3", "2.50"),
        (-0.125, 0.01, "-0.13", "-0.13"),
        (-1234.5, 0.1, "-1234.5", "-1234.5"),
        (-2e6, 1e6, "-2E6", "-200000"),
        (1e-4, 1e-4, "0.0001", "0.00"),
        // хвостовые нули фиксированной записи остаются
        (3.0, 0.1, "3.0", "3.00"),
        // нижний порог нуля: |v| < 10⁻⁶ шага
        (1e-6, 1.0, "1E-6", "0.00"),
        (0.99e-6, 1.0, "0", "0.00"),
    ];
    for (v, step, fmt, str2_text) in cases {
        assert_eq!(tick_label(v, step).as_deref(), Ok(fmt), "Fmt({v}, {step})");
        assert_eq!(str2(v).as_deref(), Ok(str2_text), "Str2({v})");
    }
    // Семнадцать значащих цифр — предел.
    let v = 1_234_567.123_456_789_1;
    assert_eq!(tick_label(v, 1e-10).as_deref(), Ok("1.2345671234567892E6"));
    assert_eq!(tick_label(v, 1e-14).as_deref(), Ok("1.2345671234567892E6"));
    assert_eq!(tick_label(1.0, 0.0), Err(Error::AxisStep));
    assert_eq!(tick_label(1.0, -1.0), Err(Error::AxisStep));
    assert_eq!(tick_label(f64::NAN, 1.0), Err(Error::NotFinite));
    assert_eq!(tick_label(1.0, f64::INFINITY), Err(Error::NotFinite));
    assert_eq!(str2(f64::NAN), Err(Error::NotFinite));
}

#[test]
fn m_h_003_narrow_and_large_ranges() {
    assert_eq!(
        labels(1e6, 1e6 + 10.0, 6),
        ["1E6", "1.000002E6", "1.000004E6", "1.000006E6", "1.000008E6", "1.00001E6"]
    );
    let l = labels(1_234_500.0, 1_234_600.0, 6);
    assert_eq!((l[0].as_str(), l[1].as_str()), ("1.2345E6", "1.23452E6"));
    assert_eq!(l.last().unwrap(), "1.2346E6");
    let l = labels(1.0, 1.0 + 1e-9, 6);
    assert_eq!((l[0].as_str(), l[1].as_str()), ("1.0000000000", "1.0000000002"));
    assert_eq!(l.last().unwrap(), "1.0000000010");
    let l = labels(1e-5, 1.001e-5, 6);
    assert_eq!((l[0].as_str(), l[1].as_str()), ("1E-5", "1.0002E-5"));
    assert_eq!(l.last().unwrap(), "1.001E-5");
}

#[test]
fn m_h_003_carry() {
    // 10⁻⁶ в f64 чуть меньше десятичного: перенос даёт «1E-6», а не «1E-7».
    assert_eq!(labels(0.0, 5e-6, 6), ["0", "1E-6", "2E-6", "3E-6", "4E-6", "5E-6"]);
    assert_eq!(labels(0.0, 5e-7, 6), ["0", "1E-7", "2E-7", "3E-7", "4E-7", "5E-7"]);
    assert_eq!(labels(0.0, 5e-12, 6), ["0", "1E-12", "2E-12", "3E-12", "4E-12", "5E-12"]);
    assert_eq!(tick_label(9_999_999.0, 1e4).as_deref(), Ok("1E7"));
}

#[test]
fn m_h_003_exhaustive_range() {
    // [0; c·10ᵏ], MaxTicks 2…100: соседние подписи различны, перенос разряда
    // виден по порядку в подписи.
    let (mut total, mut carried) = (0, 0);
    for k in (-20..=-4).chain(5..=19) {
        for (digits, shift) in [(1, 0), (2, 0), (25, 1), (3, 0), (5, 0), (7, 0), (9, 0), (95, 1)] {
            let b = decimal10(digits, k - shift);
            for n in 2..=100 {
                let t = ticks(0.0, b, n);
                let mut last = String::new();
                for (v, l) in t.values().zip(t.labels()) {
                    assert_ne!(l, last, "[0; {b:e}] / {n}");
                    if let Some((_, e)) = l.split_once('E') {
                        carried += usize::from(e != decimal::decimal_exponent(v).to_string());
                    }
                    last = l;
                    total += 1;
                }
            }
        }
    }
    assert_eq!((total, carried), (907_296, 9907));
}

#[test]
fn label_extremes() {
    assert_eq!(tick_label(f64::MAX, 1e308).as_deref(), Ok("1.798E308"));
    assert_eq!(tick_label(-f64::MAX, 1e308).as_deref(), Ok("-1.798E308"));
    assert_eq!(tick_label(f64::from_bits(1), 1e-320).as_deref(), Ok("4.941E-324"));
    assert_eq!(tick_label(f64::MIN_POSITIVE, 1e-308).as_deref(), Ok("2.225E-308"));
}

#[test]
fn m_h_006_equal_scale() {
    let g = |org, step| AxisGrid { org, step };
    let (x, y) = finish_axes(g(-3.0, 1.0), g(-0.5, 0.5), true).unwrap();
    assert_eq!((x.org, x.step, x.max, x.digits), (-3.0, 1.0, 2.0, 2));
    assert_eq!((y.org, y.step, y.max, y.digits), (-1.0, 1.0, 4.0, 2));
    // Без равного масштаба меняются только верхние границы.
    let (x, y) = finish_axes(g(-3.0, 1.0), g(-0.5, 0.5), false).unwrap();
    assert_eq!((x.org, x.step, x.max), (-3.0, 1.0, 2.0));
    assert_eq!((y.org, y.step, y.max), (-0.5, 0.5, 2.0));
    // Зеркальный случай: шаг x меньше.
    let (x, y) = finish_axes(g(-0.5, 0.5), g(-3.0, 1.0), true).unwrap();
    assert_eq!((x.org, x.step, y.org, y.step), (-1.0, 1.0, -3.0, 1.0));
    // Раздел 8, п. 11: X0 = 0; −2,5 (Round банковский); −5·dX.
    for (org, want) in [(0.0, 0.0), (-2.5, -4.0), (-5.0, -10.0), (-6.0, -6.0), (2.0, 2.0)] {
        let (x, _) = finish_axes(g(org, 1.0), g(0.0, 2.0), true).unwrap();
        assert_eq!((x.org, x.step), (want, 2.0), "X0 = {org}");
    }
    // Равные шаги не меняются.
    let (x, y) = finish_axes(g(-2.2, 1.0), g(-1.3, 1.0), true).unwrap();
    assert_eq!((x.org, y.org), (-2.2, -1.3));
}

#[test]
fn m_h_003_cursor_digits() {
    let digits = |org, step| {
        let g = AxisGrid { org, step };
        finish_axes(g, g, false).unwrap().0.digits
    };
    let cases = [
        (-3.0, 1.0, 2),
        (0.5, 0.05, 3),
        (100.0, 0.05, 2),
        (-2.5, 0.5, 2),
        (0.0, 1.2, 2),
        // границы строгие
        (99.0, 0.05, 2),
        (-98.99, 0.05, 3),
        (0.0, 0.0999, 2),
        (0.0, 0.0998, 3),
    ];
    for (org, step, d) in cases {
        assert_eq!(digits(org, step), d, "{org}, {step}");
    }
}

#[test]
fn m_h_006_refusals() {
    let g = |org, step| AxisGrid { org, step };
    let ok = g(0.0, 1.0);
    assert_eq!(finish_axes(g(f64::NAN, 1.0), ok, true), Err(Error::NotFinite));
    assert_eq!(finish_axes(ok, g(0.0, f64::INFINITY), true), Err(Error::NotFinite));
    assert_eq!(finish_axes(g(0.0, 0.0), ok, true), Err(Error::AxisStep));
    assert_eq!(finish_axes(ok, g(0.0, -1.0), true), Err(Error::AxisStep));
}
