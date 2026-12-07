//! Состояние эквалайзера. В M1 значения только хранятся, DSP — в M3.

/// Состояние эквалайзера.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqBands {
    /// Включён ли эквалайзер.
    pub enabled: bool,
    /// Preamp, дБ, диапазон ±20.
    pub preamp_db: f32,
    /// Усиление полос, дБ, диапазон ±20. Частоты фиксированы:
    /// 60, 170, 310, 600, 1000, 3000, 6000, 12000, 14000, 16000 Гц.
    pub bands: [f32; 10],
}

impl Default for EqBands {
    fn default() -> Self {
        Self {
            enabled: false,
            preamp_db: 0.0,
            bands: [0.0; 10],
        }
    }
}
