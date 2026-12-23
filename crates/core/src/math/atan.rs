//! Арктангенс с ошибкой не больше 0,5 ULP + 2⁻⁴⁰ через double-double.
//!
//! Метод. Отношение t = min(|y|, |x|)/max(|y|, |x|) приводится к узлу i/32:
//! arctg t = arctg(i/32) + arctg r, r = (n − (i/32)·d)/(d + (i/32)·n), |r| ≤ 1/64.
//!
//! Два прохода (приём Зива). Быстрый считает поправку ряда в f64 и знает свою
//! ошибку — не больше 2⁻⁶¹ результата. Если такая ошибка не может сменить
//! округление (так почти всегда), ответ готов. Иначе точный проход считает ряд
//! до r¹⁷ в double-double: остаток меньше 2⁻¹¹²·|r|.

use super::{exponent, ldexp};
use crate::dd::{Dd, quick_two_sum, two_prod, two_sum};

/// arctg(i/32), i = 0…32.
const ATAN: [Dd; 33] = [
    Dd::raw(0.0, 0.0),
    Dd::raw(0.031_239_833_430_268_277, -1.188_442_711_587_748e-18),
    Dd::raw(0.062_418_809_995_957_35, -1.549_075_630_829_504_6e-18),
    Dd::raw(0.093_476_781_158_589_47, -6.284_472_599_542_095_4e-18),
    Dd::raw(0.124_354_994_546_761_44, -3.125_324_142_453_938_3e-18),
    Dd::raw(0.154_996_741_923_940_97, 9.585_415_594_114_324e-18),
    Dd::raw(0.185_347_949_995_694_76, 4.180_692_268_843_079e-18),
    Dd::raw(0.215_357_699_697_738_05, 4.738_160_130_078_733e-19),
    Dd::raw(0.244_978_663_126_864_14, 1.069_875_561_873_445_1e-17),
    Dd::raw(0.274_167_451_119_658_8, 8.261_353_575_163_773e-18),
    Dd::raw(0.302_884_868_374_971_4, -1.101_082_790_300_136_9e-17),
    Dd::raw(0.331_096_076_704_132_1, -7.952_610_375_793_799e-18),
    Dd::raw(0.358_770_670_270_572_25, -2.462_381_558_263_863_5e-17),
    Dd::raw(0.385_882_669_398_073_75, 2.378_822_732_491_941e-17),
    Dd::raw(0.412_410_441_597_387_3, -1.587_652_227_770_689e-17),
    Dd::raw(0.438_336_559_857_957_83, -2.494_277_030_626_541e-17),
    Dd::raw(0.463_647_609_000_806_1, 2.269_877_745_296_168_7e-17),
    Dd::raw(0.488_333_951_056_405_54, -1.137_323_618_932_958_5e-17),
    Dd::raw(0.512_389_460_310_737_7, -2.546_278_147_285_580_4e-17),
    Dd::raw(0.535_811_237_960_463_7, -4.063_795_683_482_557_5e-18),
    Dd::raw(0.558_599_315_343_562_4, -5.455_630_548_591_626_4e-18),
    Dd::raw(0.580_756_353_567_670_4, -1.441_464_378_193_067e-17),
    Dd::raw(0.602_287_346_134_964_2, 2.950_430_737_228_402e-17),
    Dd::raw(0.623_199_329_934_065_9, 2.672_403_885_140_095e-17),
    Dd::raw(0.643_501_108_793_284_4, 1.583_478_505_144_428_6e-17),
    Dd::raw(0.663_202_992_706_093_3, -3.076_054_864_429_649e-17),
    Dd::raw(0.682_316_554_874_748_1, 6.943_223_671_560_008e-18),
    Dd::raw(0.700_854_407_884_450_2, -1.987_626_234_335_816e-17),
    Dd::raw(0.718_829_999_621_624_5, -2.147_838_844_445_698_3e-17),
    Dd::raw(0.736_257_428_981_428_1, 3.473_937_648_299_457e-17),
    Dd::raw(0.753_151_280_962_194_4, -2.425_693_465_918_206_8e-17),
    Dd::raw(0.769_526_480_405_658_3, -3.704_991_905_602_721e-17),
    Dd::raw(core::f64::consts::FRAC_PI_4, 3.061_616_997_868_383e-17),
];

/// 1/3, 1/5, 1/7, 1/9 — коэффициенты ряда, которым нужна двойная точность.
const THIRD: Dd = Dd::raw(0.333_333_333_333_333_3, 1.850_371_707_708_594e-17);
const FIFTH: Dd = Dd::raw(0.2, -1.110_223_024_625_156_6e-17);
const SEVENTH: Dd = Dd::raw(0.142_857_142_857_142_85, 7.930_164_461_608_26e-18);
const NINTH: Dd = Dd::raw(0.111_111_111_111_111_1, 6.167_905_692_361_980_4e-18);

const PI: Dd = Dd::raw(core::f64::consts::PI, 1.224_646_799_147_353_2e-16);
const HALF_PI: Dd = Dd::raw(core::f64::consts::FRAC_PI_2, 6.123_233_995_736_766e-17);

/// Ниже этого двоичного порядка отношения arctg t = t с ошибкой меньше 2⁻¹¹⁹.
const TINY_EXPONENT: i32 = -60;

/// Арктангенс, результат в [−π/2; π/2]. Точность — как у [`atan2`].
#[must_use]
pub fn atan(x: f64) -> f64 {
    atan2(x, 1.0)
}

/// Угол точки (x, y) в радианах, результат в [−π; π]. ADR-0002, правило 1.
///
/// Ошибка меньше 0,5 ULP + 2⁻⁴⁰, то есть почти всегда верное округление.
/// Нули, бесконечности и NaN — по IEEE 754: `atan2(±0, −1) = ±π`,
/// `atan2(±0, +0) = ±0`, `atan2(∞, ∞) = π/4`.
#[must_use]
pub fn atan2(y: f64, x: f64) -> f64 {
    if y.is_nan() || x.is_nan() {
        return f64::NAN;
    }
    let left = x.is_sign_negative();
    let (ay, ax) = (y.abs(), x.abs());
    let r = match (exponent(ay), exponent(ax)) {
        (Some(ky), Some(kx)) => finite(ay, ky, ax, kx, left),
        _ => special(ay, ax, left),
    };
    r.copysign(y)
}

/// Случаи, где хотя бы один аргумент — ноль или бесконечность.
fn special(ay: f64, ax: f64, left: bool) -> f64 {
    let acute = if ay == ax && ay.is_infinite() {
        ATAN[32]
    } else if ay == 0.0 || ax.is_infinite() {
        Dd::ZERO
    } else {
        // x = 0 или y = ∞
        HALF_PI
    };
    if left { (PI - acute).to_f64() } else { acute.to_f64() }
}

/// Оба аргумента конечны и не равны нулю; `k…` — их двоичные порядки.
fn finite(ay: f64, ky: i32, ax: f64, kx: i32, left: bool) -> f64 {
    let steep = ay > ax;
    let (my, mx) = (ldexp(ay, -ky), ldexp(ax, -kx));
    let (n, d, k) = if steep { (mx, my, kx - ky) } else { (my, mx, ky - kx) };
    let place = |acute: Dd| match (steep, left) {
        (true, true) => HALF_PI + acute,
        (true, false) => HALF_PI - acute,
        (false, true) => PI - acute,
        (false, false) => acute,
    };
    if k < TINY_EXPONENT {
        if !steep && !left {
            return tiny(n, d, k);
        }
        // Угол меньше 2⁻⁵⁹ — 1/128 единицы младшего разряда π/2, а младшие слова
        // π и π/2 отстоят от половины разряда на 0,2: округление не меняется.
        return place(Dd::ZERO).to_f64();
    }
    let r = Reduced::new(ldexp(n, k), d);
    let v = place(r.quick());
    if rounding_is_settled(v) { v.to_f64() } else { place(r.accurate()).to_f64() }
}

/// Граница относительной ошибки быстрого прохода, 2⁻⁶¹.
const QUICK_ERROR: f64 = f64::EPSILON / 512.0;

/// Ошибка быстрого прохода не может сменить округление до f64; v > 0.
fn rounding_is_settled(v: Dd) -> bool {
    let e = v.hi() * QUICK_ERROR;
    v.hi() + (v.lo() - e) == v.hi() + (v.lo() + e)
}

/// Отношение n/d, приведённое к узлу таблицы.
struct Reduced {
    node: Dd,
    num: Dd,
    den: Dd,
}

impl Reduced {
    /// 0 < n ≤ d.
    fn new(n: f64, d: f64) -> Self {
        // Номер ближайшего узла, от 0 до 32; отбрасывание дроби — округление.
        let i = (n / d * 32.0 + 0.5) as usize;
        let c = i as f64 / 32.0;
        let (cd, cd_low) = two_prod(c, d);
        let (cn, cn_low) = two_prod(c, n);
        Self {
            node: ATAN[i],
            num: Dd::from_sum(n, -cd) + -cd_low,
            den: Dd::from_sum(d, cn) + cn_low,
        }
    }

    /// Старшие слова точны, поправка ряда — в f64.
    fn quick(&self) -> Dd {
        let r = self.num.hi() / self.den.hi();
        let (p, e) = two_prod(r, self.den.hi());
        let rest = ((self.num.hi() - p) - e) + (self.num.lo() - r * self.den.lo());
        let q = r * r;
        let cubic = r * q * (1.0 / 3.0 - q * (1.0 / 5.0 - q * (1.0 / 7.0 - q * tail(q))));
        let (s, e) = two_sum(self.node.hi(), r);
        let (hi, lo) = quick_two_sum(s, e + (self.node.lo() + (rest / self.den.hi() - cubic)));
        Dd::raw(hi, lo)
    }

    fn accurate(&self) -> Dd {
        self.node + series(self.num / self.den)
    }
}

/// Хвост ряда 1/9 − q/11 + q²/13 − q³/15 + q⁴/17 в f64.
fn tail(q: f64) -> f64 {
    1.0 / 9.0 - q * tail_from_11(q)
}

fn tail_from_11(q: f64) -> f64 {
    1.0 / 11.0 - q * (1.0 / 13.0 - q * (1.0 / 15.0 - q * (1.0 / 17.0)))
}

/// Ряд arctg r при |r| ≤ 1/64.
fn series(r: Dd) -> Dd {
    let q = r * r;
    // Старшим членам хватает f64: их вклад меньше 2⁻⁶⁰ от r.
    let s = NINTH + -(q.to_f64() * tail_from_11(q.to_f64()));
    let s = SEVENTH - q * s;
    let s = FIFTH - q * s;
    let s = THIRD - q * s;
    r - r * (q * s)
}

/// Малый угол в правой полуплоскости: arctg t чуть меньше t = (n/d)·2^k.
/// Результат может быть субнормальным, поэтому округление — одно и своё.
fn tiny(n: f64, d: f64, k: i32) -> f64 {
    let q = Dd::from(n) / Dd::from(d);
    // Знак поправки −t³/3 решает только ничью «ровно половина».
    let (hi, below) = (q.hi(), q.lo() <= 0.0);
    let subnormal = exponent(hi).is_none_or(|e| e + k < -1022);
    if !subnormal {
        return ldexp(hi, k);
    }
    // Значение в единицах 2⁻¹⁰⁷⁴; меньше 2⁵², поэтому целая часть точна.
    let v = ldexp(hi, k + 1074);
    let whole = v.floor();
    let half = v - whole;
    let up = half > 0.5 || (half == 0.5 && !below);
    f64::from_bits(whole as u64 + u64::from(up))
}

#[cfg(test)]
mod tests {
    use core::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI as PI64};

    use super::*;
    use crate::poly::{Poly, RBig};

    /// Точки, трудные для округления, и худшая точка libm (отчёт 2.3).
    const HARD: [(f64, f64, u64); 13] = [
        (0.138_012_585_227_513_58, 0.724_438_653_600_759_1, 0x3FC8_18B3_9EDF_54AF),
        (0.025_675_084_499_691_47, 0.832_925_972_240_137_8, 0x3F9F_8E13_4C1F_121B),
        (0.049_197_340_611_601_08, 0.500_314_496_747_272_4, 0x3FB9_17B0_6FE5_04DE),
        (0.041_788_438_315_999_765, 0.910_576_495_980_674_6, 0x3FA7_7AF9_F2C5_A0C2),
        (0.003_249_922_184_510_811_7, 0.861_953_813_995_939_1, 0x3F6E_E317_AC25_7BCB),
        (0.004_125_255_253_420_779, 0.759_162_101_038_540_3, 0x3F76_41DC_BC75_7D92),
        (0.180_338_995_242_766_2, 0.513_887_726_229_411, 0x3FD5_99A9_468E_8308),
        (0.004_850_082_257_341_626, 0.699_631_883_676_015_9, 0x3F7C_64F6_919A_AFAC),
        (0.003_063_128_349_188_426_5, 0.603_819_929_873_747_6, 0x3F74_C74B_1711_771D),
        (0.011_019_885_957_783_693, 0.746_322_203_824_262_5, 0x3F8E_3CDB_A09C_BBE4),
        (0.317_657_426_366_416_25, 0.739_162_044_587_688_3, 0x3FD9_FA19_D614_C0ED),
        (0.043_034_230_800_633_844, 0.830_994_888_914_319, 0x3FAA_7DB0_3DD4_B7A2),
        (1.154_937_066_448_749, 4.573_205_526_707_261, 0x3FCF_A9E1_B52E_E658),
    ];

    #[test]
    fn special_values() {
        let inf = f64::INFINITY;
        let cases = [
            (0.0, 1.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, -0.0, PI64),
            (0.0, -1.0, PI64),
            (0.0, inf, 0.0),
            (0.0, -inf, PI64),
            (1.0, 0.0, FRAC_PI_2),
            (1.0, -0.0, FRAC_PI_2),
            (1.0, inf, 0.0),
            (1.0, -inf, PI64),
            (inf, 1.0, FRAC_PI_2),
            (inf, -1.0, FRAC_PI_2),
            (inf, 0.0, FRAC_PI_2),
            (inf, inf, FRAC_PI_4),
            (inf, -inf, 2.356_194_490_192_345),
            (1.0, 1.0, FRAC_PI_4),
            (1.0, -1.0, 2.356_194_490_192_345),
            (2.0, 2.0, FRAC_PI_4),
        ];
        for (y, x, r) in cases {
            assert_eq!(atan2(y, x).to_bits(), r.to_bits(), "atan2({y}, {x})");
            assert_eq!(atan2(-y, x).to_bits(), (-r).to_bits(), "atan2(-{y}, {x})");
        }
        assert!(atan2(f64::NAN, 1.0).is_nan());
        assert!(atan2(1.0, f64::NAN).is_nan());
        assert_eq!(atan(1.0), FRAC_PI_4);
        assert_eq!(atan(-inf), -FRAC_PI_2);
    }

    /// Ближайшая пара double-double к точной дроби.
    fn pair(x: RBig) -> Dd {
        Poly::new(vec![x]).unwrap().to_dd().unwrap().coeffs()[0]
    }

    #[test]
    fn tables_are_the_nearest_pairs() {
        // Опечатка в младшем слове меняет ответ меньше чем на 1 ULP, поэтому
        // таблица сверяется отдельно. arctg(i/32) — сумма разностей
        // arctg(32/(1024 + i(i − 1))), каждая — ряд Тейлора в точных дробях.
        let ratio = |a: u32, b: u32| RBig::from_parts(a.into(), b.into());
        let mut angle = RBig::ZERO;
        for (i, &node) in (0_u32..).zip(&ATAN) {
            if i > 0 {
                let t = ratio(32, 1024 + i * (i - 1));
                let q = -(&t * &t);
                let mut power = t;
                for k in 0..14 {
                    angle += &power * ratio(1, 2 * k + 1);
                    power *= &q;
                }
            }
            if i > 0 {
                assert_eq!(node, pair(angle.clone()), "узел {i}");
            }
        }
        assert_eq!(ATAN[0], Dd::ZERO);
        assert_eq!((HALF_PI, PI), (ATAN[32].ldexp(1), ATAN[32].ldexp(2)));
        for (c, n) in [(THIRD, 3), (FIFTH, 5), (SEVENTH, 7), (NINTH, 9)] {
            assert_eq!(c, pair(ratio(1, n)), "1/{n}");
        }
    }

    #[test]
    fn quick_pass_keeps_its_error_bound() {
        // Сетка отношений вокруг каждого узла: быстрый проход против точного.
        let mut worst = 0.0_f64;
        for i in 1..=20_000 {
            let d = 1.0 + f64::from(i % 97) / 97.0;
            let r = Reduced::new(d * f64::from(i) / 20_000.0, d);
            let exact = r.accurate();
            worst = worst.max((r.quick() - exact).abs().to_f64() / exact.to_f64());
        }
        assert!(worst > 0.0 && worst < QUICK_ERROR / 2.0, "{worst:e}");
    }

    #[test]
    fn quick_pass_knows_when_to_give_up() {
        assert_eq!(QUICK_ERROR, ldexp(1.0, -61));
        // Половина разряда над единицей — 2⁻⁵³, под ней — 2⁻⁵⁴.
        let settled = |lo: f64| rounding_is_settled(Dd::raw(1.0, lo));
        let (up, down) = (ldexp(1.0, -53), -ldexp(1.0, -54));
        for (lo, gap, expected) in [
            (0.0, 0.0, true),
            (up, 2.0, true),
            (up, 0.5, false),
            (up, 0.0, false),
            (down, -2.0, true),
            (down, -0.5, false),
        ] {
            assert_eq!(settled(lo - gap * QUICK_ERROR), expected, "{lo:e} {gap}");
        }
        assert!(rounding_is_settled(Dd::raw(0.25, ldexp(up, -2) - ldexp(1.0, -62))));
    }

    #[test]
    fn accurate_pass_against_exact_series() {
        // У нулевого узла arctg t — ряд Тейлора в точных дробях.
        let q = |x: f64| RBig::try_from(x).unwrap();
        for i in 1..=40 {
            // до самого края |r| ≤ 1/64: там виден последний член ряда
            let d = 1.0 + f64::from(i % 7) / 9.0;
            let n = d * f64::from(i) / 2561.0;
            let t = q(n) / q(d);
            let square = -(&t * &t);
            let mut power = t;
            let mut exact = RBig::ZERO;
            for k in 0..14_u32 {
                exact += &power / RBig::from(2 * k + 1);
                power *= &square;
            }
            let got = Reduced::new(n, d).accurate();
            let error = (q(got.hi()) + q(got.lo()) - &exact) / exact;
            assert!(error.to_f64().value().abs() < ldexp(1.0, -102), "{i}: {error}");
        }
    }

    #[test]
    fn hard_to_round_points() {
        // y/x — подходящие дроби к tg(m), m — середина между соседними f64:
        // быстрый проход не решает. Угол отстоит от середины на ~2⁻¹⁰⁶, поэтому
        // законен любой из двух соседей: ошибка 0,5 ULP + 10⁻¹⁶. Верное
        // округление — mpmath, 300 бит; подготовка — scripts/ulp_check.py.
        for (y, x, bits) in HARD {
            assert!(atan2(y, x).to_bits().abs_diff(bits) <= 1, "{y:e} {x:e}");
        }
    }

    #[test]
    fn tiny_angles_round_once() {
        let min = f64::from_bits(1);
        // Отношение точно и нормально: arctg t округляется в t.
        assert_eq!(atan2(1e-300, 1.0), 1e-300);
        assert_eq!(atan2(ldexp(3.0, -900), 4.0), ldexp(3.0, -902));
        // Ровно половина младшего субнормального: arctg t < t, значит вниз.
        assert_eq!(atan2(min, 2.0), 0.0);
        assert_eq!(atan2(ldexp(3.0, -1074), 2.0), min);
        assert_eq!(atan2(ldexp(5.0, -1074), 2.0), ldexp(2.0, -1074));
        // Больше половины — вверх.
        assert_eq!(atan2(ldexp(3.0, -1074), 4.0), min);
        assert_eq!(atan2(ldexp(2.0, -1074), 3.0), min);
        assert_eq!(atan2(min, 3.0), 0.0);
        assert_eq!(atan2(min, f64::MAX), 0.0);
        // Перенос из субнормальных в нормальные.
        assert_eq!(atan2(ldexp(1.0, -1022).next_down(), 1.0), ldexp(1.0, -1022).next_down());
        assert_eq!(atan2(ldexp(2.0, -1022).next_down(), 2.0), ldexp(1.0, -1022).next_down());
        // Малый угол у осей x < 0 и x = 0.
        assert_eq!(atan2(1e-300, -1.0), PI64);
        assert_eq!(atan2(1.0, 1e-300), FRAC_PI_2);
        assert_eq!(atan2(1.0, -1e-300), FRAC_PI_2);
    }
}
