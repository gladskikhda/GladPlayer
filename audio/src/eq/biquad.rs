//! Биквад: коэффициенты по cookbook RBJ и состояние фильтра.
//!
//! Формулы — `docs/04-audio.md` §7 и спека вехи M3-1 (§2, D10). Коэффициенты
//! нормированы на `a0`; [`Coefficients::IDENTITY`] — единичный фильтр.

/// Коэффициенты биквада, нормированные на `a0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefficients {
    /// Коэффициент числителя при `x[n]`.
    pub b0: f32,
    /// Коэффициент числителя при `x[n-1]`.
    pub b1: f32,
    /// Коэффициент числителя при `x[n-2]`.
    pub b2: f32,
    /// Коэффициент знаменателя при `y[n-1]`.
    pub a1: f32,
    /// Коэффициент знаменателя при `y[n-2]`.
    pub a2: f32,
}

impl Coefficients {
    /// Единичный фильтр: сигнал не меняется.
    pub const IDENTITY: Self = Self {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };

    /// Пик на частоте `f0` с усилением `gain_db` и добротностью `q`.
    ///
    /// Формула peaking из cookbook RBJ.
    pub fn peaking(f0: f32, gain_db: f32, q: f32, sample_rate: f32) -> Self {
        let amplitude = 10f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * f0 / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let b0 = 1.0 + alpha * amplitude;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * amplitude;
        let a0 = 1.0 + alpha / amplitude;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / amplitude;
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    /// Полка низа: усиление ниже `f0`.
    ///
    /// Формула lowShelf из cookbook RBJ, наклон `S = 1`.
    pub fn low_shelf(f0: f32, gain_db: f32, sample_rate: f32) -> Self {
        let amplitude = 10f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * f0 / sample_rate;
        let cos_w0 = w0.cos();
        // Наклон `S = 1`: член `(1/S − 1)` в формуле равен нулю.
        let alpha = w0.sin() / 2.0 * 2.0f32.sqrt();
        let shelf = 2.0 * amplitude.sqrt() * alpha;
        let b0 = amplitude * ((amplitude + 1.0) - (amplitude - 1.0) * cos_w0 + shelf);
        let b1 = 2.0 * amplitude * ((amplitude - 1.0) - (amplitude + 1.0) * cos_w0);
        let b2 = amplitude * ((amplitude + 1.0) - (amplitude - 1.0) * cos_w0 - shelf);
        let a0 = (amplitude + 1.0) + (amplitude - 1.0) * cos_w0 + shelf;
        let a1 = -2.0 * ((amplitude - 1.0) + (amplitude + 1.0) * cos_w0);
        let a2 = (amplitude + 1.0) + (amplitude - 1.0) * cos_w0 - shelf;
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    /// Полка верха: усиление выше `f0`.
    ///
    /// Формула highShelf из cookbook RBJ, наклон `S = 1`.
    pub fn high_shelf(f0: f32, gain_db: f32, sample_rate: f32) -> Self {
        let amplitude = 10f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * f0 / sample_rate;
        let cos_w0 = w0.cos();
        // Наклон `S = 1`: член `(1/S − 1)` в формуле равен нулю.
        let alpha = w0.sin() / 2.0 * 2.0f32.sqrt();
        let shelf = 2.0 * amplitude.sqrt() * alpha;
        let b0 = amplitude * ((amplitude + 1.0) + (amplitude - 1.0) * cos_w0 + shelf);
        let b1 = -2.0 * amplitude * ((amplitude - 1.0) + (amplitude + 1.0) * cos_w0);
        let b2 = amplitude * ((amplitude + 1.0) + (amplitude - 1.0) * cos_w0 - shelf);
        let a0 = (amplitude + 1.0) - (amplitude - 1.0) * cos_w0 + shelf;
        let a1 = 2.0 * ((amplitude - 1.0) - (amplitude + 1.0) * cos_w0);
        let a2 = (amplitude + 1.0) - (amplitude - 1.0) * cos_w0 - shelf;
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    /// Линейная интерполяция между двумя наборами коэффициентов.
    ///
    /// Так сглаживается смена значения полосы: 50 мс от старых коэффициентов
    /// к новым (`docs/04-audio.md`, §7).
    pub fn lerp(from: &Self, to: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            b0: from.b0 + (to.b0 - from.b0) * t,
            b1: from.b1 + (to.b1 - from.b1) * t,
            b2: from.b2 + (to.b2 - from.b2) * t,
            a1: from.a1 + (to.a1 - from.a1) * t,
            a2: from.a2 + (to.a2 - from.a2) * t,
        }
    }
}

/// Состояние фильтра на один канал: `x[n-1]`, `x[n-2]`, `y[n-1]`, `y[n-2]`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BiquadState {
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl BiquadState {
    /// Обнулить состояние: без «хвоста» после seek или смены трека.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Обработать один сэмпл.
    ///
    /// `y[n] = b0·x[n] + b1·x[n−1] + b2·x[n−2] − a1·y[n−1] − a2·y[n−2]`.
    /// Неконечный вход или переполнение сбрасывают состояние фильтра, чтобы
    /// одиночный битый сэмпл не отравлял весь оставшийся трек.
    pub fn process(&mut self, x: f32, coefficients: &Coefficients) -> f32 {
        let x = if x.is_finite() { x } else { 0.0 };
        let y = coefficients.b0 * x + coefficients.b1 * self.x1 + coefficients.b2 * self.x2
            - coefficients.a1 * self.y1
            - coefficients.a2 * self.y2;
        if !y.is_finite() {
            self.reset();
            return 0.0;
        }
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Частота теста, Гц.
    const RATE: f32 = 48_000.0;

    /// Амплитуда отклика фильтра на частоте `f0`.
    ///
    /// Синус на `f0` подаётся секунду, амплитуда меряется по второй половине:
    /// переходный процесс на старте сюда не попадает.
    fn amplitude_at(f0: f32, coefficients: &Coefficients) -> f32 {
        let mut state = BiquadState::default();
        let frames = RATE as usize;
        let mut peak = 0.0f32;
        for index in 0..frames {
            let x = (2.0 * std::f32::consts::PI * f0 * index as f32 / RATE).sin();
            let y = state.process(x, coefficients);
            if index >= frames / 2 {
                peak = peak.max(y.abs());
            }
        }
        peak
    }

    /// Допуск усиления фильтра от расчётного, дБ (`docs/09-roadmap.md`, M3-1).
    const GAIN_TOLERANCE_DB: f32 = 0.5;

    /// Усиление фильтра на частоте `f0`, дБ.
    ///
    /// Амплитуда меряется RMS по второй половине секунды: на 20 Гц и 20 кГц
    /// в буфер укладывается целое число периодов, поэтому RMS точен. Пик
    /// дискретного синуса зависит от фазы отсчётов и на 20 кГц врёт на
    /// десятые дБ.
    fn gain_db_at(f0: f32, coefficients: &Coefficients) -> f32 {
        let mut state = BiquadState::default();
        let frames = RATE as usize;
        let mut sum = 0.0f32;
        let mut count = 0usize;
        for index in 0..frames {
            let x = (2.0 * std::f32::consts::PI * f0 * index as f32 / RATE).sin();
            let y = state.process(x, coefficients);
            if index >= frames / 2 {
                sum += y * y;
                count += 1;
            }
        }
        // RMS синуса с амплитудой `A` равен `A/√2`.
        let amplitude = (sum / count as f32).sqrt() * std::f32::consts::SQRT_2;
        20.0 * amplitude.log10()
    }

    #[test]
    fn the_peaking_band_raises_its_own_frequency() {
        let coefficients = Coefficients::peaking(1000.0, 6.0, std::f32::consts::SQRT_2, RATE);
        let amplitude = amplitude_at(1000.0, &coefficients);
        let expected = 10f32.powf(6.0 / 20.0);
        assert!(
            (amplitude - expected).abs() / expected < 0.02,
            "усиление на своей частоте: {amplitude}, ожидалось {expected}"
        );
    }

    #[test]
    fn the_shelves_boost_their_own_side() {
        // Полка низа: +6 дБ под её частотой — на 20 Гц.
        let low = gain_db_at(20.0, &Coefficients::low_shelf(60.0, 6.0, RATE));
        assert!(
            (low - 5.92).abs() <= GAIN_TOLERANCE_DB,
            "полка низа на 20 Гц: {low} дБ, ожидалось +5.92 дБ"
        );
        // Полка верха: +6 дБ над её частотой — на 20 кГц.
        let high = gain_db_at(20_000.0, &Coefficients::high_shelf(16_000.0, 6.0, RATE));
        assert!(
            (high - 5.72).abs() <= GAIN_TOLERANCE_DB,
            "полка верха на 20 кГц: {high} дБ, ожидалось +5.72 дБ"
        );
    }

    #[test]
    fn the_zero_gain_is_transparent() {
        let filters = [
            Coefficients::peaking(1000.0, 0.0, std::f32::consts::SQRT_2, RATE),
            Coefficients::low_shelf(60.0, 0.0, RATE),
            Coefficients::high_shelf(16000.0, 0.0, RATE),
        ];
        for coefficients in filters {
            for f0 in [100.0, 1000.0, 10000.0] {
                let amplitude = amplitude_at(f0, &coefficients);
                assert!(
                    (amplitude - 1.0).abs() < 0.02,
                    "нулевое усиление на {f0} Гц: {amplitude}"
                );
            }
        }
    }

    #[test]
    fn the_identity_filter_keeps_the_signal() {
        let mut state = BiquadState::default();
        let y = state.process(0.5, &Coefficients::IDENTITY);
        assert_eq!(y, 0.5);
    }

    #[test]
    fn the_reset_clears_the_state() {
        let coefficients = Coefficients::peaking(1000.0, 6.0, std::f32::consts::SQRT_2, RATE);
        let mut state = BiquadState::default();
        let _ = state.process(1.0, &coefficients);
        state.reset();
        assert_eq!(state, BiquadState::default());
    }
}
