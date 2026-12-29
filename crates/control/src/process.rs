//! Сборка «звенья»: всё, что нужно процессу и поиску минимума
//! (М-B-014, М-B-030…М-B-034; М-F-003…М-F-009), и сам процесс.
//!
//! | Что | Где |
//! |---|---|
//! | Система: звенья, N, воздействия, порядок блоков | [`ProcessModel`] |
//! | Корни, длительность, окно, сетка выдачи | [`window`]: [`poles()`], [`duration`], [`Grid`] |
//! | Счёт, отмена, «Продолжить», I₁ и I₂ | [`Process`], [`Settings`] |
//! | Окно целиком с кривой в допуске | [`settle`] |
//! | Переходная и весовая, фазовый портрет | [`study`] |
//! | Готовая кривая со скачками | [`Curve`] |
//! | y и ẏ между узлами, моменты шагов | [`Dense`] |
//! | Отказы с номером сообщения | [`ProcessError`] |
//!
//! Основной режим — Дорман–Принс с точным запаздыванием и событиями, режим 1.1 —
//! РК4 с постоянным шагом; они отдельные (ADR-0002, правило 5).

pub mod curve;
pub mod dense;
mod drive;
pub mod error;
mod flow;
mod net;
pub mod run;
mod sampled;
pub mod study;
pub mod twin;
pub mod window;

/// Событие самой нелинейности: переход на другую ветвь закона. Скачки воздействий и
/// нули ошибки, по которым делится шаг, сюда не входят.
#[must_use]
pub fn is_switch(event: &tay4_core::ode::Event) -> bool {
    use tay4_core::ode::Kind;
    match event.kind {
        Kind::Cross(surface) => surface.id != tay4_core::ode::WithIntegrals::<flow::Flow>::ZERO,
        Kind::Sampled => true,
        Kind::Start | Kind::Jump => false,
    }
}

pub use curve::Curve;
pub use dense::Dense;
pub use error::{Halt, ProcessError};
pub use run::{Process, Quantity, Settings, Settled, StepCheck, settle};
pub use twin::Sensitivity;
pub use window::{Grid, Pole, duration, poles};

use tay4_core::nonlin::Nonlinearity;
use tay4_core::poly::RBig;
use tay4_core::{Dd, ETA, Tf};

use crate::error::{BuildError, LoopReason, Result};
use crate::link::{
    Links, Substitution, direct_loop, exact_delay, is_degenerate, params, system_order,
};
use crate::scheme::{BlockOrder, Position};
use crate::signal::{Signal, Signals};
use crate::value::Scalar;
use crate::variant::{LetterValues, Variant};

/// Система для счёта во времени. Запаздывание точное, без Паде. М-B-052.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessModel {
    links: [Tf; 4],
    direct: [Dd; 4],
    k_loop: Dd,
    nonlinearity: Nonlinearity,
    signals: [Signal; 4],
    delays: [RBig; 4],
    order: BlockOrder,
    seed: u32,
}

impl ProcessModel {
    /// Сборка. Подставляются все буквы A–D у всех девяти позиций (М-B-014).
    /// `default_order` — порядок блоков из настройки программы: он действует,
    /// если в варианте порядок не записан.
    ///
    /// Недопустимые параметры воздействия (нулевой период и подобные) — тоже
    /// MSG-007, с буквой входа (`f_process.md`, раздел 8).
    ///
    /// # Errors
    /// MSG-007…MSG-012, MSG-042.
    pub fn build(
        variant: &Variant,
        letters: &LetterValues,
        default_order: BlockOrder,
    ) -> Result<Self> {
        let mode = Substitution::Process;
        let mut links = Links::build(variant, letters, mode, None)?;

        let record = variant.selected(Position::N);
        let values = params(record, letters, mode).map(|p| p.number.value());
        let nonlinearity = Nonlinearity::new(record.kind(), values);
        if let Err(e) = nonlinearity {
            links.reject(record, e.param);
        }
        let signals = Position::SIGNALS.map(|input| {
            let record = variant.selected(input);
            let p = params(record, letters, mode);
            let mut first = [Scalar::ZERO; 9];
            first.iter_mut().zip(&p).for_each(|(to, from)| *to = from.number);
            let signal = Signal::new(record.kind(), &first);
            if let Err(e) = signal {
                links.reject(record, e.param);
            }
            signal
        });
        let (Ok(nonlinearity), [Ok(f), Ok(g), Ok(v), Ok(z)]) = (nonlinearity, signals) else {
            return Err(links.refusal());
        };
        let links = links.finish()?;

        system_order([0, 1, 2, 3].map(|i: usize| links[i].order()))?;
        let (direct, k_loop) = direct_loop(variant, links.each_ref())?;
        if is_degenerate(k_loop) {
            return Err(BuildError::DirectLoop(LoopReason::DegenerateLoopLinks));
        }
        // При τ_G ≥ η прямой член G задержан: мгновенной петли через N нет.
        let instant = links[3].delay() == 0.0 && k_loop.abs() > ETA.into();
        if !nonlinearity.is_linear() && instant {
            return Err(BuildError::DirectLoop(LoopReason::NonlinearLoop));
        }
        let delays = [0, 1, 2, 3].map(|i: usize| {
            let record = variant.selected(Position::LINKS[i]);
            exact_delay(record, letters, mode, &links[i])
        });
        Ok(Self {
            delays,
            links,
            direct,
            k_loop,
            nonlinearity,
            signals: [f, g, v, z],
            order: variant.order().unwrap_or(default_order),
            seed: variant.random_seed.unwrap_or(0),
        })
    }

    /// Звенья W, R, H, G.
    #[must_use]
    pub fn links(&self) -> &[Tf; 4] {
        &self.links
    }

    /// Запаздывания звеньев W, R, H, G точно, с: по десятичному тексту
    /// параметров и формул; у R — ноль. М-F-012.
    ///
    /// Число узлов d = [τ/h] к ближайшему чётному считают по ним:
    /// `tay4_core::ode::compat::delay_steps(&model.delays()[i], h)`.
    /// [`Tf::delay`] — уже округлённое f64, и половина τ/h у него теряется:
    /// 0,0125/0,005 даёт 3 вместо 2.
    #[must_use]
    pub fn delays(&self) -> &[RBig; 4] {
        &self.delays
    }

    /// Прямые коэффициенты K∞ звеньев W, R, H, G; у W — ноль. М-B-033.
    #[must_use]
    pub fn direct(&self) -> &[Dd; 4] {
        &self.direct
    }

    /// Прямой коэффициент петли K = K∞_R·K∞_G. М-B-034.
    #[must_use]
    pub fn loop_gain(&self) -> Dd {
        self.k_loop
    }

    /// Порядок системы N_c без дробей Паде — число состояний. М-B-032.
    #[must_use]
    pub fn order(&self) -> usize {
        self.links.iter().map(Tf::order).sum()
    }

    /// Нелинейность N.
    #[must_use]
    pub fn nonlinearity(&self) -> &Nonlinearity {
        &self.nonlinearity
    }

    /// Порядок блоков R и N. FR-SCH-004.
    #[must_use]
    pub fn block_order(&self) -> BlockOrder {
        self.order
    }

    /// Закон воздействия входа: тип, параметры, моменты ограничения. `None` —
    /// позиция не вход. М-F-006.
    #[must_use]
    pub fn signal(&self, input: Position) -> Option<&Signal> {
        Position::SIGNALS.iter().zip(&self.signals).find(|(p, _)| **p == input).map(|(_, s)| s)
    }

    /// Воздействия f, g, v, z от начала опыта: случайные ступени — с исходного
    /// зерна. Для счёта, который читает их по общей ссылке, —
    /// [`Signals::timeline`]. М-F-006, М-F-007.
    #[must_use]
    pub fn signals(&self) -> Signals {
        Signals::new(&self.signals, self.seed)
    }

    /// Та же система с единичной ступенькой на входе f и нулями на остальных
    /// входах: переходная и весовая функции. Исходная модель не меняется.
    /// М-K-080.
    #[must_use]
    pub fn with_unit_step(&self) -> Self {
        Self { signals: Signal::unit_step(), ..self.clone() }
    }
}

#[cfg(test)]
mod tests;
