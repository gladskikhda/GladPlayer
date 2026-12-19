//! Анализатор спектра для визуализатора (`docs/04-audio.md`, §8).
//!
//! Конвейер: моно-сумма (среднее каналов) → кольцо последних 1024 сэмплов →
//! окно Ханна → вещественный FFT (`realfft`) → 48 логарифмических групп от
//! 40 Гц до 16 кГц → дБ → `[0, 1]` → сглаживание `max(x, y_prev * 0.85)`.
//!
//! Всё считается в decoder-потоке, не в RT-колбэке (INV-3); буферы
//! предвыделены в [`SpectrumAnalyzer::new`].

use std::f32::consts::PI;
use std::fmt;
use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};

/// Число бинов (столбиков) визуализатора.
pub const SPECTRUM_BINS: usize = 48;

/// Длина окна FFT в сэмплах.
pub const FFT_SIZE: usize = 1024;

/// Нижняя граница лог-сетки, Гц.
pub const F_MIN: f32 = 40.0;

/// Верхняя граница лог-сетки, Гц.
pub const F_MAX: f32 = 16_000.0;

/// Частота обновления спектра, Гц.
pub const RATE_HZ: u32 = 30;

/// Коэффициент затухания сглаживания за кадр.
pub const SMOOTHING: f32 = 0.85;

/// Нижняя граница отображения, дБ.
pub const FLOOR_DB: f32 = -60.0;

/// Число комплексных бинов вещественного FFT (0..=N/2).
const SPECTRUM_LEN: usize = FFT_SIZE / 2 + 1;

/// Минимальная амплитуда перед логарифмом (нуль в тишине).
const FLOOR_AMPLITUDE: f32 = 1e-6;

/// Линейная интерполяция между двумя соседними бинами для узкой
/// низкочастотной группы, в которую не попал ни один бин.
#[derive(Clone, Copy, Debug)]
struct GroupInterpolation {
    /// Нижний бин (1..SPECTRUM_LEN-2).
    lower: u16,
    /// Верхний бин.
    upper: u16,
    /// Доля от нижнего бина к верхнему (0..=1).
    t: f32,
}

/// Анализатор спектра текущего трека.
///
/// Буферы предвыделены: `push` не аллоцирует.
pub struct SpectrumAnalyzer {
    /// Частота сэмплов входного сигнала, Гц.
    sample_rate: u32,
    /// План вещественного FFT на 1024 сэмпла.
    fft: Arc<dyn RealToComplex<f32>>,
    /// Окно Ханна.
    window: [f32; FFT_SIZE],
    /// Кольцо последних 1024 моно-сэмплов.
    ring: [f32; FFT_SIZE],
    /// Позиция следующей записи в кольце (она же самый старый сэмпл).
    ring_pos: usize,
    /// Сколько сэмплов набрано с последнего расчёта.
    since_emit: usize,
    /// Интервал расчёта в сэмплах (`sample_rate / RATE_HZ`).
    interval: usize,
    /// Вход FFT (предвыделен `realfft`).
    input: Vec<f32>,
    /// Выход FFT (предвыделен `realfft`).
    output: Vec<Complex<f32>>,
    /// Scratch FFT (предвыделен `realfft`).
    scratch: Vec<Complex<f32>>,
    /// Границы 48 лог-групп: `bounds[i]..bounds[i + 1]`.
    bounds: [f32; SPECTRUM_BINS + 1],
    /// Группы без FFT-бинов: позиция центра для интерполяции.
    interpolation: [Option<GroupInterpolation>; SPECTRUM_BINS],
    /// Предыдущие сглаженные значения бинов.
    smoothed: [f32; SPECTRUM_BINS],
}

impl fmt::Debug for SpectrumAnalyzer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SpectrumAnalyzer")
            .field("sample_rate", &self.sample_rate)
            .field("interval", &self.interval)
            .finish_non_exhaustive()
    }
}

impl SpectrumAnalyzer {
    /// Создаёт анализатор для сигнала с частотой `sample_rate` Гц.
    pub fn new(sample_rate: u32) -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);

        let mut window = [0.0_f32; FFT_SIZE];
        for (index, value) in window.iter_mut().enumerate() {
            *value = 0.5 * (1.0 - (2.0 * PI * index as f32 / FFT_SIZE as f32).cos());
        }

        let mut bounds = [0.0_f32; SPECTRUM_BINS + 1];
        let ratio = F_MAX / F_MIN;
        for (index, value) in bounds.iter_mut().enumerate() {
            *value = F_MIN * ratio.powf(index as f32 / SPECTRUM_BINS as f32);
        }
        bounds[SPECTRUM_BINS] = F_MAX;

        let rate = sample_rate.max(1) as f32;
        // Группы, куда не попал ни один бин из-за разрешения 1024 и лог-сетки
        // (низкие частоты), получают значение интерполяцией соседних бинов:
        // иначе такие столбики всегда оставались бы пустыми.
        let mut has_bin = [false; SPECTRUM_BINS];
        for bin in 1..SPECTRUM_LEN - 1 {
            let frequency = bin as f32 * rate / FFT_SIZE as f32;
            if let Some(group) = group_of(&bounds, frequency) {
                has_bin[group] = true;
            }
        }
        let max_bin = SPECTRUM_LEN - 2;
        let nyquist = rate / 2.0;
        let mut interpolation = [None; SPECTRUM_BINS];
        for (group, slot) in interpolation.iter_mut().enumerate() {
            if has_bin[group] {
                continue;
            }
            let center = (bounds[group] * bounds[group + 1]).sqrt();
            if center >= nyquist {
                continue;
            }
            let position = center * FFT_SIZE as f32 / rate;
            let floor = position.floor() as usize;
            let lower = floor.clamp(1, max_bin);
            let upper = (floor + 1).clamp(lower, max_bin);
            let t = (position - lower as f32).clamp(0.0, 1.0);
            *slot = Some(GroupInterpolation {
                lower: lower as u16,
                upper: upper as u16,
                t,
            });
        }

        let interval = ((sample_rate as usize).max(1) / RATE_HZ as usize).max(1);

        Self {
            sample_rate,
            input: fft.make_input_vec(),
            output: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            window,
            ring: [0.0; FFT_SIZE],
            ring_pos: 0,
            since_emit: 0,
            interval,
            bounds,
            interpolation,
            smoothed: [0.0; SPECTRUM_BINS],
        }
    }

    /// Подаёт перемеженные кадры `frames` (по `channels` сэмплов на кадр).
    ///
    /// Возвращает новые бины, когда набрался интервал `1 / RATE_HZ` с;
    /// один вызов отдаёт не больше одного результата (последний по времени).
    pub fn push(&mut self, frames: &[f32], channels: usize) -> Option<[f32; SPECTRUM_BINS]> {
        if channels == 0 {
            return None;
        }
        let scale = 1.0 / channels as f32;
        let mut pending = false;
        for frame in frames.chunks_exact(channels) {
            let mut sum = 0.0_f32;
            for &sample in frame {
                sum += sample;
            }
            self.ring[self.ring_pos] = sum * scale;
            self.ring_pos += 1;
            if self.ring_pos == FFT_SIZE {
                self.ring_pos = 0;
            }
            self.since_emit += 1;
            if self.since_emit >= self.interval {
                self.since_emit -= self.interval;
                pending = true;
            }
        }
        if pending { Some(self.compute()) } else { None }
    }

    /// Сбрасывает кольцо и сглаживание (смена трека, seek, stop).
    pub fn reset(&mut self) {
        self.ring = [0.0; FFT_SIZE];
        self.ring_pos = 0;
        self.since_emit = 0;
        self.smoothed = [0.0; SPECTRUM_BINS];
    }

    /// Считает бины по последним 1024 сэмплам кольца.
    fn compute(&mut self) -> [f32; SPECTRUM_BINS] {
        for (index, value) in self.input.iter_mut().enumerate() {
            let sample = self.ring[(self.ring_pos + index) % FFT_SIZE];
            *value = sample * self.window[index];
        }
        if self
            .fft
            .process_with_scratch(&mut self.input, &mut self.output, &mut self.scratch)
            .is_err()
        {
            return self.smoothed;
        }

        let mut magnitudes = [0.0_f32; SPECTRUM_BINS];
        let rate = self.sample_rate as f32;
        for (bin, value) in self.output.iter().enumerate() {
            // DC и Найквист не имеют зеркальной пары (и вне 40 Гц…16 кГц).
            if bin == 0 || bin == SPECTRUM_LEN - 1 {
                continue;
            }
            let frequency = bin as f32 * rate / FFT_SIZE as f32;
            let Some(group) = group_of(&self.bounds, frequency) else {
                continue;
            };
            let amplitude = bin_amplitude(value);
            if amplitude > magnitudes[group] {
                magnitudes[group] = amplitude;
            }
        }
        for (group, interpolation) in self.interpolation.iter().enumerate() {
            let Some(interpolation) = interpolation else {
                continue;
            };
            let lower = bin_amplitude(&self.output[interpolation.lower as usize]);
            let upper = bin_amplitude(&self.output[interpolation.upper as usize]);
            magnitudes[group] = lower + (upper - lower) * interpolation.t;
        }

        let mut bins = [0.0_f32; SPECTRUM_BINS];
        for index in 0..SPECTRUM_BINS {
            let db = 20.0 * magnitudes[index].max(FLOOR_AMPLITUDE).log10();
            let level = ((db - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0);
            let decayed = self.smoothed[index] * SMOOTHING;
            let smoothed = level.max(decayed);
            self.smoothed[index] = smoothed;
            bins[index] = smoothed;
        }
        bins
    }
}

/// Амплитуда бина: компенсация окна Ханна (когерентное усиление 0.5) и
/// `realfft` — синус амплитуды A на частоте бина даёт A.
fn bin_amplitude(value: &Complex<f32>) -> f32 {
    2.0 * value.norm() / (FFT_SIZE as f32 * 0.5)
}

/// Индекс лог-группы для частоты `frequency` в `[F_MIN, F_MAX)`.
fn group_of(bounds: &[f32; SPECTRUM_BINS + 1], frequency: f32) -> Option<usize> {
    if !(F_MIN..F_MAX).contains(&frequency) {
        return None;
    }
    let index = bounds.partition_point(|&edge| edge <= frequency);
    index.checked_sub(1).filter(|&group| group < SPECTRUM_BINS)
}
