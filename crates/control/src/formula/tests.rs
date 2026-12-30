use super::*;
use crate::testing::{close, f, number};
use FormulaReason as Why;

/// N, D, τ при A = 2, B = 0,25.
fn eval(text: &str) -> Result<(Vec<f64>, Vec<f64>, f64), FormulaError> {
    let v = Formula::parse(text)?.eval(number("2"), number("0.25"))?;
    Ok((f(v.num.coeffs()), f(v.den.coeffs()), v.tau))
}

#[test]
fn m_b_015_values() {
    let cases: [(&str, &[f64], &[f64], f64); 65] = [
        ("2*(p+1)/(p^2+3*p+2)*exp(-0.5*p)", &[2.0, 2.0], &[1.0, 3.0, 2.0], 0.5),
        ("p/(p(p+1))", &[1.0], &[1.0, 1.0], 0.0),
        // (1/2)·p: масштаб не приводится, поэтому не [0,5; 0]/[1]
        ("1/2p", &[1.0, 0.0], &[2.0], 0.0),
        ("(1-p)/(1-2p)", &[1.0, -1.0], &[2.0, -1.0], 0.0),
        ("(0.1+0.2-0.3)*p^2+p+1", &[1.0, 1.0], &[1.0], 0.0),
        ("(0-1)/(p+1)", &[-1.0], &[1.0, 1.0], 0.0),
        ("exp(-0.5*p)", &[1.0], &[1.0], 0.5),
        ("exp(0)", &[1.0], &[1.0], 0.0),
        // Числа
        ("2", &[2.0], &[1.0], 0.0),
        ("0.5", &[0.5], &[1.0], 0.0),
        (".5", &[0.5], &[1.0], 0.0),
        ("3.", &[3.0], &[1.0], 0.0),
        ("1e-3", &[1e-3], &[1.0], 0.0),
        ("2E+5", &[2e5], &[1.0], 0.0),
        ("0,5p", &[0.5, 0.0], &[1.0], 0.0),
        ("3.e1", &[30.0], &[1.0], 0.0),
        // p, буквы, неявное умножение
        ("P", &[1.0, 0.0], &[1.0], 0.0),
        ("2p", &[2.0, 0.0], &[1.0], 0.0),
        ("Ap", &[2.0, 0.0], &[1.0], 0.0),
        ("pAB", &[0.5, 0.0], &[1.0], 0.0),
        ("(p+1)(p+2)", &[1.0, 3.0, 2.0], &[1.0], 0.0),
        ("2(p+1)", &[2.0, 2.0], &[1.0], 0.0),
        ("p(p+1)", &[1.0, 1.0, 0.0], &[1.0], 0.0),
        ("2exp(-p)", &[2.0], &[1.0], 1.0),
        ("1/2(p+1)", &[1.0, 1.0], &[2.0], 0.0),
        ("2/p p", &[2.0], &[1.0], 0.0),
        // Знаки действий
        ("p−1", &[1.0, -1.0], &[1.0], 0.0),
        ("p–1", &[1.0, -1.0], &[1.0], 0.0),
        ("2·p×3÷4", &[6.0, 0.0], &[4.0], 0.0),
        ("-p^2", &[-1.0, 0.0, 0.0], &[1.0], 0.0),
        ("(-p)^2", &[1.0, 0.0, 0.0], &[1.0], 0.0),
        ("--p", &[1.0, 0.0], &[1.0], 0.0),
        ("+-+p", &[-1.0, 0.0], &[1.0], 0.0),
        ("2*-p", &[-2.0, 0.0], &[1.0], 0.0),
        ("1/-p", &[-1.0], &[1.0, 0.0], 0.0),
        ("1-2-3", &[-4.0], &[1.0], 0.0),
        ("8/4/2", &[8.0], &[8.0], 0.0),
        // Степень
        ("p^2", &[1.0, 0.0, 0.0], &[1.0], 0.0),
        ("(p+1)^3", &[1.0, 3.0, 3.0, 1.0], &[1.0], 0.0),
        ("p^( 2 )", &[1.0, 0.0, 0.0], &[1.0], 0.0),
        ("p^0", &[1.0], &[1.0], 0.0),
        ("0^0", &[1.0], &[1.0], 0.0),
        ("p^0002", &[1.0, 0.0, 0.0], &[1.0], 0.0),
        ("2p^2", &[2.0, 0.0, 0.0], &[1.0], 0.0),
        ("p^2p", &[1.0, 0.0, 0.0, 0.0], &[1.0], 0.0),
        ("1^1000", &[1.0], &[1.0], 0.0),
        // Приведение
        ("(p+1)/((p+1)(p+2))", &[1.0, 1.0], &[1.0, 3.0, 2.0], 0.0),
        ("p^3/(p^2(p+1))", &[1.0, 0.0], &[1.0, 1.0], 0.0),
        ("1+0.5/p", &[1.0, 0.5], &[1.0, 0.0], 0.0),
        ("1/(p+1)+1/(p+1)", &[2.0], &[1.0, 1.0], 0.0),
        ("1/(p+1)-1/(p+2)", &[1.0], &[1.0, 3.0, 2.0], 0.0),
        // Нулевой числитель: знаменатель и запаздывание остаются
        ("0/(p+1)", &[0.0], &[1.0, 1.0], 0.0),
        ("0*exp(-2p)/(0-p-2)", &[0.0], &[1.0, 2.0], 2.0),
        ("0*p/(p(p+1))", &[0.0], &[1.0, 1.0], 0.0),
        ("(1/(p+1)-1/(p+1))/(p+2)", &[0.0], &[1.0, 3.0, 2.0], 0.0),
        ("0/(p+1)+0*exp(-p)/(p+2)", &[0.0], &[1.0, 3.0, 2.0], 1.0),
        ("0*p/(p+1)+0/(p+1)", &[0.0], &[1.0, 1.0], 0.0),
        ("(0*p+0*p^2)/p^2", &[0.0], &[1.0, 0.0], 0.0),
        // В сумме с ненулевым и в аргументе exp ноль исчезает вместе с ними
        ("0/(p+1)^150/(p+1)^150+1/(p+2)", &[1.0], &[1.0, 2.0], 0.0),
        ("exp(0/(p+1)*exp(-p))", &[1.0], &[1.0], 0.0),
        // Запаздывание
        ("exp(-p/2)exp(-Bp)", &[1.0], &[1.0], 0.75),
        ("EXP(-(A+1)*p)/exp(-p)", &[1.0], &[1.0], 2.0),
        ("exp(-p)/(p+1)+2exp(-p)", &[2.0, 3.0], &[1.0, 1.0], 1.0),
        ("0-exp(-p)+0", &[-1.0], &[1.0], 1.0),
        (" 1 /\t( p + 1 )\u{a0}", &[1.0], &[1.0, 1.0], 0.0),
    ];
    for (text, num, den, tau) in cases {
        let (n, d, t) = eval(text).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        close(&n, num);
        close(&d, den);
        assert!((t - tau).abs() <= 2.3e-16 * tau, "{text}: τ = {t}");
    }
}

#[test]
fn m_b_015_examples_of_control_2() {
    // Примеры комментария к TFParse.pas: равные записи
    for (a, b) in [
        ("exp(-0.5*p)", "exp(-p/2)"),
        ("exp(-(A+1)*p)", "exp(-3p)"),
        ("exp(-0.5p)", "exp(-(0.5)(p))"),
        ("-p^2", "-(p^2)"),
        ("1/2p", "(1/2)p"),
    ] {
        assert_eq!(eval(a), eval(b), "{a} ≠ {b}");
    }
}

#[test]
fn m_b_022_pade_of_a_formula() {
    let v = Formula::parse("2*(p+1)/(p^2+3*p+2)*exp(-0.5*p)")
        .and_then(|x| x.eval(number("0"), number("0")))
        .unwrap();
    let tf = tay4_core::Tf::new(&v.num, &v.den, v.tau).unwrap();
    let (n, d) = tf.with_pade(tay4_core::pade::PadeOrder::P4).unwrap();
    close(&f(n.poly().coeffs()), &[0.0, 0.125, -4.875, 85.0, -750.0, 2520.0, 3360.0]);
    close(&f(d.poly().coeffs()), &[0.0625, 2.6875, 52.625, 560.0, 3030.0, 5880.0, 3360.0]);
}

#[test]
fn every_reason_with_its_place() {
    let deep = |n: usize| format!("{}p{}", "(".repeat(n), ")".repeat(n));
    let (deep, long) = (deep(65), "p".repeat(401));
    let cases: [(&str, Why, Option<usize>); 65] = [
        ("", Why::Empty, None),
        ("  \t", Why::Empty, None),
        (&long, Why::TooLong, None),
        ("2=3", Why::BadCharacter, Some(2)),
        ("(p=1)", Why::BadCharacter, Some(3)),
        ("#", Why::BadCharacter, Some(1)),
        ("p)", Why::ExtraParenthesis, Some(2)),
        ("(p+1))+1", Why::ExtraParenthesis, Some(6)),
        ("2*(p+1", Why::UnclosedParenthesis, Some(3)),
        ("exp(-p", Why::UnclosedParenthesis, Some(4)),
        ("p^(2", Why::UnclosedParenthesis, Some(3)),
        ("2 3", Why::MissingOperator, Some(3)),
        ("p2", Why::MissingOperator, Some(2)),
        ("(p).5", Why::MissingOperator, Some(4)),
        ("1.2.3", Why::MissingOperator, Some(4)),
        ("()", Why::MissingExpression, Some(2)),
        (")", Why::MissingExpression, Some(1)),
        ("2*", Why::MissingExpression, Some(3)),
        ("2+", Why::MissingExpression, Some(3)),
        ("-", Why::MissingExpression, Some(2)),
        ("2**p", Why::MissingExpression, Some(3)),
        ("/p", Why::MissingExpression, Some(1)),
        ("^2", Why::MissingExpression, Some(1)),
        ("q", Why::UnknownName, Some(1)),
        ("2a", Why::UnknownName, Some(2)),
        ("C", Why::UnknownName, Some(1)),
        ("р+1", Why::UnknownName, Some(1)),
        ("Ё", Why::UnknownName, Some(1)),
        ("_", Why::UnknownName, Some(1)),
        ("2e", Why::UnknownName, Some(2)),
        ("2e+", Why::UnknownName, Some(2)),
        (".", Why::BadNumber, Some(1)),
        ("p+,", Why::BadNumber, Some(3)),
        (".e5", Why::BadNumber, Some(1)),
        ("p^", Why::BadExponent, Some(3)),
        ("p^-1", Why::BadExponent, Some(3)),
        ("p^2.5", Why::BadExponent, Some(3)),
        ("p^A", Why::BadExponent, Some(3)),
        ("p^()", Why::BadExponent, Some(4)),
        ("p^(2+1)", Why::BadExponent, Some(5)),
        ("p^1001", Why::ExponentTooLarge, Some(3)),
        ("p^99999999999", Why::ExponentTooLarge, Some(3)),
        ("p^2^3", Why::PowerOfPower, Some(4)),
        ("exp", Why::ExpWithoutParenthesis, Some(4)),
        ("exp -p", Why::ExpWithoutParenthesis, Some(5)),
        (&deep, Why::TooDeep, Some(65)),
        // Вычисление
        ("1/0", Why::DivisionByZero, Some(2)),
        ("2+1/(p-p)", Why::DivisionByZero, Some(4)),
        ("1/(A-2)", Why::DivisionByZero, Some(2)),
        ("1/(0.1+0.2-0.3)", Why::DivisionByZero, Some(2)),
        ("1e400", Why::NumberTooLarge, Some(1)),
        ("1e300*1e300", Why::NumberTooLarge, Some(6)),
        ("1e308+1e308", Why::NumberTooLarge, Some(6)),
        ("1e-200*1e-200", Why::NumberTooSmall, Some(7)),
        ("(p+1)^61", Why::DegreeTooHigh, None),
        ("1/(p+1)^61", Why::DegreeTooHigh, None),
        ("p^241/p^240", Why::IntermediateDegreeTooHigh, Some(2)),
        ("exp(-exp(-p))", Why::NestedExp, Some(1)),
        ("1+exp(p^2)", Why::BadExpArgument, Some(3)),
        ("1/exp(-0.5*p)", Why::NegativeDelay, None),
        ("exp(-1e-11*p)/exp(-2e-11*p)", Why::NegativeDelay, None),
        ("1+exp(-p)", Why::DelayMismatch, Some(2)),
        // Нулевой числитель отказов не отменяет
        ("0*exp(-p)/exp(-2p)", Why::NegativeDelay, None),
        ("0/(p+1)^61", Why::DegreeTooHigh, None),
        ("0/(p+1)^150/(p+1)^150+0", Why::IntermediateDegreeTooHigh, Some(12)),
    ];
    for (text, reason, position) in cases {
        assert_eq!(eval(text), Err(FormulaError { reason, position }), "{text}");
    }
    for arg in ["p", "1", "-p-1", "-1/p", "-p^2", "-1/(p+1)", "p+1", "-p/(p+1)"] {
        let e = eval(&format!("exp({arg})")).unwrap_err();
        assert_eq!((e.reason, e.position), (Why::BadExpArgument, Some(1)), "{arg}");
    }
}

#[test]
fn limits() {
    // 64 скобки, 400 знаков, степень 1000, степень 60 и промежуточная 240
    assert!(eval(&format!("{}p{}", "(".repeat(64), ")".repeat(64))).is_ok());
    // Счётчик вложенности спадает: скобки подряд не вкладываются
    assert!(eval(&"(1)".repeat(100)).is_ok());
    assert_eq!(MAX_DEPTH, 64);
    let long = format!("p{}", "+1".repeat(199));
    assert_eq!(long.len() + 1, MAX_FORMULA_LEN);
    assert!(eval(&format!("{long} ")).is_ok());
    // Длина — в знаках, а не в байтах
    assert!(eval(&format!("{}1", "1·".repeat(199))).is_ok());
    assert!(eval("(p+1)^60").is_ok());
    assert_eq!(eval("p^240/p^239").unwrap().0, [1.0, 0.0]);
    // 0,5·10⁻¹² — уже ноль, 2·10⁻¹² — ещё запаздывание
    assert_eq!(eval("exp(-0.5e-12p)").unwrap().2, 0.0);
    assert_eq!(eval("exp(-2e-12p)").unwrap().2, 2e-12);
    // Почти равные запаздывания складываются, у суммы τ — первого слагаемого
    assert_eq!(eval("exp(-p)+exp(-1.000000000001p)").unwrap().2, 1.0);
    assert_eq!(eval("exp(-p)+exp(-1.00000000001p)").unwrap_err().reason, Why::DelayMismatch);
}

#[test]
fn delay_thresholds() {
    let reason = |t: &str| eval(t).map(|v| v.2).map_err(|e| e.reason);
    // Порог 10⁻¹²(1 + |τ₁| + |τ₂|): единица важна при малых τ, сумма — при больших
    assert_eq!(reason("exp(-0p)+exp(-5e-13p)"), Ok(0.0));
    assert_eq!(reason("exp(-100p)+exp(-100.00000000015p)"), Ok(100.0));
    assert_eq!(reason("exp(-100p)+exp(-100.000000001p)"), Err(Why::DelayMismatch));
    // Итоговое τ = −10⁻¹² — ещё ноль: порог −10⁻¹²(1 + |τ|)
    assert_eq!(reason("exp(-1e-12p)/exp(-2e-12p)"), Ok(0.0));
    // Внутри exp τ = 10⁻¹² — ещё не вложенное запаздывание
    assert_eq!(reason("exp(-p*exp(-1e-12p))"), Ok(1.0));
    assert_eq!(reason("exp(-p*exp(-1.1e-12p))"), Err(Why::NestedExp));
}

#[test]
fn zero_rule_needs_the_sum_of_moduli() {
    // Шум 9·10⁻¹⁹ при слагаемых 0,007: порог — от суммы модулей
    assert_eq!(eval("(0.07*0.1-0.007)*p+1").unwrap().0, [1.0]);
}

#[test]
fn zero_rule_can_erase_an_exact_result() {
    // `b_scheme.md`, раздел 7, п. 9: порядок сложения важен
    assert_eq!(eval("(1e15+1-1e15)*p+1").unwrap().0, [1.0]);
    assert_eq!(eval("(1e15-1e15+1)*p+1").unwrap().0, [1.0, 1.0]);
}

#[test]
fn syntax_is_older_than_values() {
    // Запись неверна при любых A и B: деление на нуль её не заслоняет
    let e = Formula::parse("1/0+)").unwrap_err();
    assert_eq!((e.reason, e.position), (Why::MissingExpression, Some(5)));
}

#[test]
fn dialog_check_and_letters() {
    let zero = number("0");
    let check = |t: &str| Formula::parse(t).and_then(|x| x.check(zero, zero));
    // Неверна только при текущих A, B — принимается (FR-SCH-017)
    assert_eq!(check("1/(Ap)"), Ok(()));
    assert_eq!(check("exp(-(A-1)p)"), Ok(()));
    assert_eq!(check("B/(p+1)"), Ok(()));
    // Неверна при любых A и B: причина — при текущих
    assert_eq!(check("1/A+1/0").unwrap_err().position, Some(2));
    assert_eq!(check("1/0").unwrap_err().reason, Why::DivisionByZero);
    // Неверна и при текущих, и при A = 1,5, B = 2,5 (R-5.2-1)
    let at = |t: &str, a: &str, b: &str| Formula::parse(t).unwrap().check(number(a), number(b));
    assert_eq!(at("exp(-(A-2)*p)/(p+1)", "0", "0"), Ok(()));
    assert_eq!(at("exp(-(A-B)*p)", "0", "0.5"), Ok(()));
    assert_eq!(at("1/(p+A)/(B-2.5)", "0", "2.5"), Ok(()));
    let e = at("exp(B*p^2)+A", "0", "1").unwrap_err();
    assert_eq!((e.reason, e.position), (Why::BadExpArgument, Some(1)));
    let x = Formula::parse("A/(p+1)").unwrap();
    assert!(x.uses(Letter::A) && !x.uses(Letter::B));
    let used: Vec<_> = Formula::letters_in("B*exp(-A*p)+)A").collect();
    assert_eq!(used, [Letter::B, Letter::A, Letter::A]);
}

#[test]
fn m_f_012_exact_delay_of_a_formula() {
    let number = |t: &str| crate::NumberText::parse(t).unwrap().number();
    let (a, b) = (number("0.1"), number("0.3"));
    let delay = |text: &str| {
        let f = Formula::parse(text).unwrap();
        let near = f.eval(a, b).unwrap().tau;
        let exact = f.exact_delay(a, b);
        if let Some(x) = &exact {
            assert!((x.to_f64().value() - near).abs() <= 1e-15 * near, "{text}");
        }
        exact
    };
    let q = |n: i64, d: u64| Some(RBig::from_parts(n.into(), d.into()));
    for (text, want) in [
        ("1/(p+1)", q(0, 1)),
        ("exp(-0.0125p)", q(1, 80)),
        ("exp(-1.25e-2p)/(p+1)^40", q(1, 80)),
        ("exp(-p*A)*exp(-B*p)", q(2, 5)),
        ("exp(-0.1p)^3", q(3, 10)),
        ("exp(-p)/exp(-0.3p)", q(7, 10)),
        ("exp(-p/3)", q(1, 3)),
        ("exp(-p^2/(2p)*.7)", q(7, 20)),
        ("exp(-((p+1)-1)*0.1)", q(1, 10)),
        ("(p+1)^2-p^2-exp(0p)", q(0, 1)),
        ("0*exp(-2p)+exp(-p)", q(1, 1)),
        ("exp(-p)-0*exp(-2p)", q(1, 1)),
        ("(1+2p)exp(-0.7p)-p*exp(-0.7p)/(p+3)", q(7, 10)),
        ("(p+1)^20*exp(-0.7p)/(p+2)^30+exp(-0.7p)", q(7, 10)),
        // BUG-016: ноль ли слагаемое, решает правило М-B-003 в `eval`, а не точная дробь.
        // Первая строка — находка фаззинга (запуски 52482143736 и 52708408101)
        ("exp(-0p)-0.25^40−1-exp(-1.25p)", q(5, 4)),
        ("1-(1-1e-16)+exp(-0.7p)", q(7, 10)),
        ("(p+1)^9-(p+1)^9+exp(-0.7p)", q(7, 10)),
        ("(p+1)^9/(p+2)-(p+1)^9/(p+2)+exp(-0.7p)", q(7, 10)),
        ("(1000000.1-1000000-0.1)+0*exp(-2p)", q(0, 1)),
        ("exp(-(p^9-p^9+p))", q(1, 1)),
        ("exp(-(p+1+1e-20-1)*0.1)", q(1, 10)),
        ("exp(-p-(0.1*p+1e-20p-0.1*p))", q(1, 1)),
        ("exp(-0.7p)/(1000000.1-1000000-0.1)", q(7, 10)),
    ] {
        assert_eq!(delay(text), want, "{text}");
    }
    // Лишние цифры записи не теряются: f64 у них одно
    let long = "exp(-0.50000000000000000000001p)";
    let x = Formula::parse(long).unwrap().exact_delay(a, b).unwrap();
    assert!(x > RBig::from_parts(1.into(), 2u32.into()));
    // Длинные числа рядом с запаздыванием счёту не мешают
    let huge = "((1.0000001^1000)^1000)^100*exp(-0.0125p)";
    assert_eq!(delay(huge), q(1, 80));
    // Выше восьмой степени точного значения нет
    assert_eq!(Formula::parse("exp(-(p^9+p-p^9))").unwrap().exact_delay(a, b), None);
}
