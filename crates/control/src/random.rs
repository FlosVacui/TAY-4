//! Случайные последовательности воздействий типов 5 и 10 (М-F-007).

use tay4_core::poly::RBig;

use crate::error::BadElement;
use crate::scheme::Position;
use crate::signal::Edge;

/// Генератор Delphi `Random` с 32-битным зерном. М-F-007.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DelphiRandom {
    seed: u32,
}

impl DelphiRandom {
    /// Генератор с заданным зерном. FR-PRC-010.
    #[must_use]
    pub const fn new(seed: u32) -> Self {
        Self { seed }
    }

    /// Текущее состояние: с него поток можно продолжить.
    #[must_use]
    pub const fn state(self) -> u32 {
        self.seed
    }

    /// Целое от 0 до `range` − 1: s ← 134775813·s + 1 (mod 2³²),
    /// результат ⌊range·s/2³²⌋. М-F-007.
    pub fn draw(&mut self, range: u32) -> u32 {
        self.seed = self.seed.wrapping_mul(134_775_813).wrapping_add(1);
        ((u64::from(range) * u64::from(self.seed)) >> 32) as u32
    }
}

/// Бит псевдослучайной последовательности типа 10 для интервала `n`:
/// `true` — уровень +a. М-F-007.
#[must_use]
pub fn prbs_bit(seed: i64, n: u64) -> bool {
    let z = seed
        .cast_unsigned()
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(n.wrapping_mul(0xD1B5_4A32_D192_ED03))
        .wrapping_add(0x8CB9_2BA7_2F3D_8DD7);
    let z = z.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
    let z = (z ^ (z >> 33)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 29)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 32)) >> 17) & 1 == 1
}

/// Наибольшее число ступеней во всех каналах: защита от памяти без предела при
/// крошечной длительности ступени.
// В модульных тестах предел меньше: точные дроби в отладке медленны.
pub const MAX_STEPS: usize = if cfg!(test) { 50_000 } else { 1_000_000 };

/// Фронтов воздействия больше [`MAX_STEPS`]: «ресурс шагов» (`f_process.md`,
/// раздел 8). Отказ приходит не при сборке, а во время счёта.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooManySteps {
    /// Вход и параметр длительности, из-за которого фронтов слишком много.
    pub element: BadElement,
}

impl TooManySteps {
    /// Номер сообщения в каталоге: процесс не досчитан, причина — предел шагов.
    #[must_use]
    pub const fn message(self) -> &'static str {
        "MSG-065"
    }
}

/// Ступени одного канала.
#[derive(Clone, Debug)]
struct Track {
    /// Наибольшая длительность ступени τ_s, точно.
    longest: RBig,
    amplitude: f64,
    /// Концы ступеней — ближайшие f64 к точным моментам.
    ends: Vec<f64>,
    levels: Vec<f64>,
    /// Суммы розыгрышей длительности: конец ступени — total·τ_s/100.
    totals: Vec<u64>,
}

impl Track {
    /// Розыгрыш ступени. Нулевая длительность разыгрывается снова в тот же
    /// момент: у нулевой ступени нет площади.
    fn draw(&mut self, random: &mut DelphiRandom) {
        let (level, part) = loop {
            let level = random.draw(100);
            let part = random.draw(100);
            if part > 0 {
                break (level, part);
            }
        };
        let total = self.totals.last().copied().unwrap_or(0) + u64::from(part);
        self.totals.push(total);
        self.ends.push(self.moment(total).time);
        self.levels.push(self.amplitude * ((100.0 - 2.0 * f64::from(level)) / 100.0));
    }

    fn moment(&self, total: u64) -> Edge {
        Edge::new(RBig::from(total) * &self.longest / RBig::from(100))
    }

    fn end(&self) -> f64 {
        self.ends.last().copied().unwrap_or(0.0)
    }
}

/// Календарь случайных ступеней типа 5 для четырёх входов. М-F-007.
///
/// Поток у входов общий. Ступени разыгрываются по времени, при равных моментах
/// — в порядке f, g, v, z. Поэтому сигнал зависит только от зерна: откат шага и
/// запрос графика случайных чисел не расходуют. Копия календаря продолжает его
/// с того же места (О-8).
#[derive(Clone, Debug)]
pub struct RandomSteps {
    random: DelphiRandom,
    tracks: [Option<Track>; 4],
    count: usize,
}

impl RandomSteps {
    /// Календарь: для входов типа 5 — (τ_s, a), τ_s > 0.
    pub(crate) fn new(seed: u32, inputs: [Option<(RBig, f64)>; 4]) -> Self {
        let track = |(longest, amplitude)| Track {
            longest,
            amplitude,
            ends: Vec::new(),
            levels: Vec::new(),
            totals: Vec::new(),
        };
        let tracks = inputs.map(|i| i.map(track));
        Self { random: DelphiRandom::new(seed), tracks, count: 0 }
    }

    /// Доводит все каналы до момента позже `t`.
    pub(crate) fn extend(&mut self, t: f64) -> Result<(), TooManySteps> {
        loop {
            let mut next: Option<(Position, &mut Track)> = None;
            for (position, track) in Position::SIGNALS.into_iter().zip(&mut self.tracks) {
                let Some(track) = track else { continue };
                // при равных моментах остаётся первый по порядку
                if track.end() <= t && next.as_ref().is_none_or(|n| track.end() < n.1.end()) {
                    next = Some((position, track));
                }
            }
            let Some((position, track)) = next else { return Ok(()) };
            if self.count >= MAX_STEPS {
                // отстаёт тот канал, у которого ступени самые короткие
                let element = BadElement { position, kind: 5, param: Some(0) };
                return Err(TooManySteps { element });
            }
            track.draw(&mut self.random);
            self.count += 1;
        }
    }

    /// Уровень входа `input` в момент t ≥ 0; `before` — предел слева.
    pub(crate) fn level(
        &mut self,
        input: usize,
        t: f64,
        before: bool,
    ) -> Result<f64, TooManySteps> {
        self.extend(t)?;
        Ok(self.drawn_level(input, t, before).unwrap_or(0.0))
    }

    /// Уровень по уже разыгранным ступеням; `None` — вход не типа 5 или календарь
    /// до `t` не доведён.
    pub(crate) fn drawn_level(&self, input: usize, t: f64, before: bool) -> Option<f64> {
        let track = self.tracks.get(input)?.as_ref()?;
        let i = track.ends.partition_point(|&end| if before { end < t } else { end <= t });
        track.levels.get(i).copied()
    }

    /// Первый момент смены уровня после `t`.
    pub(crate) fn next_end(&mut self, input: usize, t: f64) -> Result<Option<Edge>, TooManySteps> {
        self.extend(t)?;
        let Some(Some(track)) = self.tracks.get(input) else { return Ok(None) };
        let i = track.ends.partition_point(|&end| end <= t);
        Ok(track.totals.get(i).map(|&total| track.moment(total)))
    }

    /// То же по уже разыгранным ступеням, в f64.
    pub(crate) fn drawn_end(&self, input: usize, t: f64) -> Option<f64> {
        let track = self.tracks.get(input)?.as_ref()?;
        track.ends.get(track.ends.partition_point(|&end| end <= t)).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(seed: u32, inputs: [Option<(u32, f64)>; 4]) -> RandomSteps {
        RandomSteps::new(seed, inputs.map(|i| i.map(|(t, a)| (RBig::from(t), a))))
    }

    #[test]
    fn m_f_007_delphi_generator() {
        let mut r = DelphiRandom::new(0);
        assert_eq!((r.draw(100), r.state()), (0, 1));
        assert_eq!((r.draw(100), r.state()), (3, 134_775_814));
        // Верх диапазона не достигается
        let mut r = DelphiRandom::new(12345);
        assert!((0..10_000).all(|_| r.draw(100) < 100));
        assert_eq!(DelphiRandom::new(7).draw(0), 0);
    }

    #[test]
    fn m_f_007_first_steps() {
        let mut s = steps(0, [Some((1, 2.0)), None, None, None]);
        assert_eq!(s.level(0, 0.0, false), Ok(2.0));
        assert_eq!(s.level(0, 0.029, false), Ok(2.0));
        let end = |s: &mut RandomSteps, t| s.next_end(0, t).unwrap().unwrap().time;
        assert_eq!(end(&mut s, 0.0), 0.03);
        assert_eq!((s.level(0, 0.03, true), s.level(0, 0.03, false)), (Ok(2.0), Ok(-1.44)));
        assert_eq!(end(&mut s, 0.03), 0.23);
        assert_eq!(s.level(0, 0.1, false), Ok(-1.44));
        // Копия продолжает тот же поток, новый календарь начинает сначала (О-8)
        assert_eq!(s.clone().level(0, 0.2, false), Ok(-1.44));
        assert_eq!(steps(0, [Some((1, 2.0)), None, None, None]).level(0, 0.0, false), Ok(2.0));
        // Чужой вход
        assert_eq!((s.level(1, 0.0, false), s.next_end(9, 0.0)), (Ok(0.0), Ok(None)));
    }

    #[test]
    fn m_f_007_queries_do_not_consume_the_stream() {
        let inputs = [Some((1, 1.0)), None, Some((2, 1.0)), Some((1, 3.0))];
        let (mut near, mut far) = (steps(77, inputs), steps(77, inputs));
        far.level(3, 40.0, false).unwrap();
        for i in 0..4000 {
            let t = f64::from(i) * 0.01;
            for input in [3, 0, 2] {
                assert_eq!(near.level(input, t, false), far.level(input, t, false));
                assert_eq!(near.next_end(input, t), far.next_end(input, t));
            }
        }
    }

    #[test]
    fn m_f_007_shared_stream_order() {
        // Независимая запись правила: события по времени, при равенстве f, g, v, z
        let inputs = [Some((1, 1.0)), Some((3, 1.0)), None, Some((2, 1.0))];
        let longest = [1_u64, 3, 0, 2];
        let mut s = steps(5, inputs);
        s.extend(20.0).unwrap();
        let mut r = DelphiRandom::new(5);
        let (mut total, mut got) = ([0_u64; 4], [const { Vec::new() }; 4]);
        for _ in 0..s.count {
            // min_by_key берёт первый из равных
            let i = [0_usize, 1, 3].into_iter().min_by_key(|&k| total[k] * longest[k]).unwrap();
            loop {
                let (level, part) = (r.draw(100), r.draw(100));
                if part > 0 {
                    total[i] += u64::from(part);
                    got[i].push((100.0 - 2.0 * f64::from(level)) / 100.0);
                    break;
                }
            }
        }
        for (track, got) in s.tracks.iter().zip(&got) {
            assert_eq!(track.as_ref().map_or(&[][..], |t| &t.levels), got);
        }
        assert!(got[0].len() > 20);
    }

    /// Статистика уровней и длительностей (FR-PRC-010): 100 равновероятных
    /// значений r, критерий χ² с 99 (98) степенями свободы. Порог — квантиль
    /// 0,9999; зерно закреплено, поэтому тест не случаен.
    #[test]
    fn m_f_007_statistics() {
        let mut s = steps(2026, [Some((1, 50.0)), None, None, None]);
        s.extend(20_000.0).unwrap();
        let track = s.tracks[0].as_ref().unwrap();
        let n = track.levels.len();
        assert!(n > 39_000, "{n}");
        let (mut levels, mut parts) = ([0_u32; 100], [0_u32; 100]);
        let mut start = 0.0;
        for (&level, &end) in track.levels.iter().zip(&track.ends) {
            // level = 50 − r
            assert!(level > -50.0 && level <= 50.0);
            levels[(50.0 - level).round() as usize] += 1;
            parts[((end - start) * 100.0).round() as usize] += 1;
            start = end;
        }
        assert_eq!(parts[0], 0);
        let chi2 = |bins: &[u32]| {
            let e = n as f64 / bins.len() as f64;
            bins.iter().map(|&c| (f64::from(c) - e) * (f64::from(c) - e) / e).sum::<f64>()
        };
        let (a, b) = (chi2(&levels), chi2(&parts[1..]));
        assert!(a < 160.0 && b < 160.0, "χ²: {a}, {b}");
        // Средняя длительность — τ_s/2: r₂ от 1 до 99
        assert!((track.end() / n as f64 - 0.5).abs() < 0.01);
    }

    #[test]
    fn steps_are_limited() {
        let tiny = RBig::from(1) / RBig::from(1_000_000_000);
        // Короткие ступени — у v; запрос к f называет виновника
        let inputs = [Some((RBig::from(1), 1.0)), None, Some((tiny, 1.0)), None];
        let mut s = RandomSteps::new(1, inputs);
        assert!(s.level(0, 1e-6, false).is_ok());
        let element = BadElement { position: Position::InV, kind: 5, param: Some(0) };
        assert_eq!(s.level(0, 50.0, false), Err(TooManySteps { element }));
        assert_eq!(s.next_end(2, 50.0), Err(TooManySteps { element }));
        assert_eq!(TooManySteps { element }.message(), "MSG-065");
    }

    #[test]
    fn m_f_007_prbs_bits() {
        // Биты номеров n₀…n₀ + 63, посчитанные отдельно по формуле М-F-007
        for (seed, start, want) in [
            (0, 0, 0xD1BE_B0A9_2D69_4A87),
            (42, 0, 0x6BE0_065D_21DE_6C8F),
            (-3, 0, 0x8258_7D4F_0D7A_8EEA),
            (7, 1 << 63, 0x3B6A_7276_6E45_AC2D_u64),
        ] {
            let got = (0..64).fold(0, |w, i| w | (u64::from(prbs_bit(seed, start + i)) << i));
            assert_eq!(got, want, "зерно {seed}");
        }
        // Обе стороны: доля единиц — около половины
        let ones = (0..10_000).filter(|&n| prbs_bit(42, n)).count();
        assert!((4800..5200).contains(&ones), "{ones}");
        assert_ne!(
            (0..64).map(|n| prbs_bit(1, n)).collect::<Vec<_>>(),
            (0..64).map(|n| prbs_bit(2, n)).collect::<Vec<_>>()
        );
    }
}
