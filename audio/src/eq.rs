//! Состояние эквалайзера: параметры полос и их публикация для RT-пути.
//!
//! Параметры — в дБ: это и есть параметр фильтра. Нормализация в долю —
//! забота интерфейса (`docs/02-ui-spec.md`, §3).
//!
//! DSP — в M3-1: биквады в `biquad`, каскад и сглаживание — в `processor`.

pub mod biquad;

/// Число полос эквалайзера.
pub const BAND_COUNT: usize = 10;

/// Диапазон полосы, дБ.
pub const BAND_RANGE_DB: f32 = 20.0;

/// Диапазон preamp, дБ.
pub const PREAMP_RANGE_DB: f32 = 20.0;

/// Частоты полос, Гц (сетка исходного Winamp).
pub const BAND_FREQUENCIES: [f32; BAND_COUNT] = [
    60.0, 170.0, 310.0, 600.0, 1000.0, 3000.0, 6000.0, 12000.0, 14000.0, 16000.0,
];

/// Состояние эквалайзера.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqBands {
    /// Включён ли эквалайзер.
    pub enabled: bool,
    /// Preamp, дБ, диапазон ±20.
    pub preamp_db: f32,
    /// Усиление полос, дБ, диапазон ±20. Частоты фиксированы:
    /// 60, 170, 310, 600, 1000, 3000, 6000, 12000, 14000, 16000 Гц.
    pub bands: [f32; BAND_COUNT],
}

impl Default for EqBands {
    fn default() -> Self {
        Self {
            enabled: false,
            preamp_db: 0.0,
            bands: [0.0; BAND_COUNT],
        }
    }
}
