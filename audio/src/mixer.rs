//! Громкость, лимитер и сведение каналов (docs/04-audio.md, §6).

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::ring::MAX_CHANNELS;

/// Порог мягкого лимитера.
pub const LIMIT: f32 = 0.98;

/// Микшер: перемеженные кадры → f32 для устройства.
///
/// Громкость и mute хранятся в атомиках: микшер общий для декодера и
/// колбэка, а блокировка в колбэке запрещена (INV-3,
/// `docs/03-architecture.md` §5).
#[derive(Debug)]
pub struct Mixer {
    volume: AtomicU32,
    muted: AtomicBool,
    device_channels: usize,
}

impl Mixer {
    /// Новый микшер для устройства с `device_channels` каналами (1 или 2).
    ///
    /// Больше двух каналов не бывает: устройство с многоканальной раскладкой
    /// открывается в стерео, сведение выполняет драйвер
    /// (`docs/04-audio.md` §4). Столько же каналов умеет кольцо
    /// ([`MAX_CHANNELS`]).
    ///
    /// # Panics
    ///
    /// Если каналов не 1 и не 2 — это нарушение инварианта, а не ошибка
    /// вызывающего (`docs/04-audio.md` §4).
    pub fn new(device_channels: usize) -> Self {
        assert!(
            (1..=MAX_CHANNELS).contains(&device_channels),
            "микшер умеет от 1 до {MAX_CHANNELS} каналов"
        );
        Self {
            volume: AtomicU32::new(1.0_f32.to_bits()),
            muted: AtomicBool::new(false),
            device_channels,
        }
    }

    /// Громкость 0.0..=1.0 (линейная шкала UI).
    ///
    /// Неконечные значения (`NaN`, `±Inf`) трактуются как тишина `0.0`, чтобы
    /// в RT-путь и драйвер не попадал `NaN`.
    pub fn set_volume(&self, volume: f32) {
        let safe = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.volume.store(safe.to_bits(), Ordering::Relaxed);
    }

    /// Текущая громкость.
    pub fn volume(&self) -> f32 {
        let value = f32::from_bits(self.volume.load(Ordering::Relaxed));
        if value.is_finite() { value } else { 0.0 }
    }

    /// Флаг mute: значение громкости сохраняется, выход умножается на ноль.
    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
    }

    /// Текущее состояние флага mute.
    pub fn muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
    }

    /// Свести перемеженные стерео-кадры в буфер устройства.
    ///
    /// `interleaved` — `frames * 2` сэмплов (на кадр: левый, затем правый).
    /// `out` — `frames * device_channels` сэмплов; недостающие кадры — тишина.
    ///
    /// Размеры буферов не проверяются паникой: ошибка вызывающего не должна
    /// ронять RT-поток — паника в колбэке невозможна по построению
    /// (`docs/03-architecture.md` §7). Если буфер короче заявленного,
    /// обрабатывается столько кадров, сколько реально помещается в оба
    /// буфера, а необработанный хвост — тишина.
    pub fn mix(&self, interleaved: &[f32], frames: usize, out: &mut [f32]) {
        // Сколько кадров реально можно обработать: вход и выход режутся по
        // минимуму, поэтому за границы буферов не выходим ни в debug, ни в
        // release.
        let frames = frames
            .min(interleaved.len() / 2)
            .min(out.len() / self.device_channels);
        let gain = if self.muted.load(Ordering::Relaxed) {
            0.0
        } else {
            self.volume().powi(3)
        };
        for frame in 0..frames {
            let left = interleaved[frame * 2] * gain;
            let right = interleaved[frame * 2 + 1] * gain;
            match self.device_channels {
                1 => out[frame] = limit((left + right) * 0.5),
                _ => {
                    out[frame * 2] = limit(left);
                    out[frame * 2 + 1] = limit(right);
                }
            }
        }
        // Хвост — тишина.
        for sample in &mut out[frames * self.device_channels..] {
            *sample = 0.0;
        }
    }
}

/// Мягкий лимитер: tanh-предел на ±0.98.
///
/// Неконечные сэмплы (`NaN`/`±Inf`) обнуляются, чтобы не попадать в драйвер.
fn limit(value: f32) -> f32 {
    if !value.is_finite() {
        return 0.0;
    }
    if value.abs() > LIMIT {
        LIMIT * (value / LIMIT).tanh()
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nan_volume_and_samples_produce_finite_silence() {
        let mixer = Mixer::new(2);
        mixer.set_volume(f32::NAN);
        assert_eq!(mixer.volume(), 0.0);

        mixer.set_volume(1.0);
        let input = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.25];
        let mut out = [99.0_f32; 4];
        mixer.mix(&input, 2, &mut out);

        assert!(out.iter().all(|sample| sample.is_finite()));
        assert_eq!(out[0], 0.0);
        assert_eq!(out[1], 0.0);
        assert_eq!(out[2], 0.0);
        assert!((out[3] - 0.25).abs() < 1e-6);
    }
}
