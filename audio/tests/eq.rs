//! Интеграционные тесты DSP эквалайзера: каскад, сглаживание, сброс и АЧХ.
//!
//! Тесты работают через публичный API `EqProcessor`: приватный доступ к
//! состоянию процессора нужен только юнит-тестам модуля процессора.
//!
//! АЧХ меряется методом Гёрцеля: синус на частоте полосы, амплитуда отклика
//! — `2·√P/N`, где `P` — мощность по формуле Гёрцеля. Допуск — ±0.5 дБ
//! (`docs/09-roadmap.md`, M3-1).

use gladplayer_audio::eq::processor::EqProcessor;
use gladplayer_audio::eq::{BAND_COUNT, BAND_FREQUENCIES, EqBands};

/// Частота теста, Гц.
const RATE: f32 = 48_000.0;

/// Частота тестового сигнала, Гц: наклон сигнала в формулах задаёт она, а не
/// частота полосы.
const SIGNAL_HZ: f32 = 1000.0;

/// Разогрев: 100 мс — хватает на рампу сглаживания (50 мс) и переходный
/// процесс фильтра.
const WARMUP: usize = 4_800;

/// Длина измерения: 250 мс.
const MEASURE: usize = 12_000;

/// Допуск отклонения АЧХ, дБ.
const TOLERANCE_DB: f32 = 0.5;

/// Усиление одной полосы, дБ.
const BOOST_DB: f32 = 6.0;

/// Нижняя граница измерения, Гц: ниже любой полосы.
const LOW_EDGE_HZ: f32 = 20.0;

/// Верхняя граница измерения, Гц: выше любой полосы.
const HIGH_EDGE_HZ: f32 = 20_000.0;

/// Синус на частоте `f0` длиной `frames`.
fn sine(f0: f32, frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|index| (2.0 * std::f32::consts::PI * f0 * index as f32 / RATE).sin())
        .collect()
}

/// Обработать сигнал процессором.
fn run(processor: &mut EqProcessor, signal: &[f32]) -> Vec<f32> {
    let mut samples = signal.to_vec();
    let frames = samples.len();
    processor.process(&mut samples, frames, 1);
    samples
}

/// Амплитуда сигнала по второй половине отрезка.
fn amplitude_tail(samples: &[f32]) -> f32 {
    samples[samples.len() / 2..]
        .iter()
        .fold(0.0f32, |peak, value| peak.max(value.abs()))
}

/// Мощность сигнала по формуле Гёрцеля для частоты `f0`.
fn goertzel_power(samples: &[f32], f0: f32) -> f32 {
    let omega = 2.0 * std::f32::consts::PI * f0 / RATE;
    let cosine = omega.cos();
    let mut previous = 0.0f32;
    let mut before_previous = 0.0f32;
    for sample in samples {
        let value = sample + 2.0 * cosine * previous - before_previous;
        before_previous = previous;
        previous = value;
    }
    previous * previous + before_previous * before_previous
        - 2.0 * previous * before_previous * cosine
}

/// Амплитуда сигнала на частоте `f0`: `2·√P/N`.
fn amplitude_at(samples: &[f32], f0: f32) -> f32 {
    2.0 * goertzel_power(samples, f0).sqrt() / samples.len() as f32
}

/// Процессор с одной усиленной полосой `index`.
fn processor_with_band(index: usize) -> EqProcessor {
    let mut processor = EqProcessor::new(RATE);
    let mut bands = [0.0f32; BAND_COUNT];
    bands[index] = BOOST_DB;
    processor.set_bands(&EqBands {
        enabled: true,
        preamp_db: 0.0,
        bands,
    });
    processor
}

/// Усиление отклика на частоте `f0`, дБ: процессор с одной усиленной полосой
/// `index`, на входе — синус на `f0`.
fn gain_db_at(index: usize, f0: f32) -> f32 {
    let mut processor = processor_with_band(index);
    // Разогрев: рампа сглаживания должна закончиться, иначе меряется
    // промежуточное состояние, а не установившееся.
    run(&mut processor, &sine(f0, WARMUP));
    let samples = run(&mut processor, &sine(f0, MEASURE));
    20.0 * amplitude_at(&samples, f0).log10()
}

/// Проверить отклонение АЧХ.
fn assert_gain(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() <= TOLERANCE_DB,
        "усиление {actual} дБ, ожидалось {expected} дБ (допуск ±{TOLERANCE_DB} дБ)"
    );
}

#[test]
fn the_cascade_raises_the_boosted_band() {
    let mut processor = processor_with_band(4);
    let samples = run(&mut processor, &sine(1000.0, RATE as usize));
    let amplitude = amplitude_tail(&samples);
    let expected = 10f32.powf(BOOST_DB / 20.0);
    assert!(
        (amplitude - expected).abs() / expected < 0.02,
        "усиление своей полосы: {amplitude}, ожидалось {expected}"
    );
}

#[test]
fn the_disabled_processor_leaves_the_signal_untouched() {
    let mut processor = EqProcessor::new(RATE);
    processor.set_bands(&EqBands {
        enabled: false,
        preamp_db: 0.0,
        bands: [BOOST_DB; BAND_COUNT],
    });
    let signal = sine(1000.0, 1024);
    let samples = run(&mut processor, &signal);
    assert_eq!(samples, signal, "выключенный эквалайзер меняет сигнал");
}

#[test]
fn the_flat_processor_leaves_the_signal_untouched() {
    let mut processor = EqProcessor::new(RATE);
    processor.set_bands(&EqBands {
        enabled: true,
        preamp_db: 0.0,
        bands: [0.0; BAND_COUNT],
    });
    let signal = sine(1000.0, 12_000);
    let samples = run(&mut processor, &signal);
    // Вторая половина — после рампы wet/dry (50 мс).
    assert_eq!(
        &samples[6_000..],
        &signal[6_000..],
        "плоская кривая меняет сигнал"
    );
}

#[test]
fn the_reset_clears_the_filter_state() {
    let bands = EqBands {
        enabled: true,
        preamp_db: 0.0,
        bands: [BOOST_DB; BAND_COUNT],
    };
    let signal = sine(1000.0, 512);
    let warmup = sine(1000.0, 4_800);

    let mut processor = EqProcessor::new(RATE);
    processor.set_bands(&bands);
    let mut samples = warmup.clone();
    let frames = samples.len();
    processor.process(&mut samples, frames, 1);
    processor.reset();
    let after_reset = run(&mut processor, &signal);

    let mut fresh = EqProcessor::new(RATE);
    fresh.set_bands(&bands);
    let mut warm = warmup.clone();
    let frames = warm.len();
    fresh.process(&mut warm, frames, 1);
    fresh.reset();
    let virgin = run(&mut fresh, &signal);

    assert_eq!(
        after_reset, virgin,
        "после сброса состояние фильтра пустое, как у нового процессора"
    );
}

#[test]
fn the_smoothing_removes_the_jump() {
    let mut processor = EqProcessor::new(RATE);
    processor.set_bands(&EqBands {
        enabled: true,
        preamp_db: 0.0,
        bands: [0.0; BAND_COUNT],
    });
    let frames = RATE as usize;
    // Смена полосы — в пике синуса: sin(2π·1000·30012/48000) = 1. В нуле
    // синуса (n = 24000) шаг сигнала максимален (0.1305), и разрыв не виден:
    // мгновенная смена даёт скачок 0.1641 — в 1.26 раза больше естественного.
    // В пике шаг сигнала минимален (0.0085), и разрыв проявляется: мгновенная
    // смена коэффициентов даёт скачок 0.1716 — в 20 раз больше естественного.
    let switch = 30012;
    let signal = sine(SIGNAL_HZ, frames);
    let mut samples = signal.clone();
    // До смены — плоско: полосы нулевые, сигнал не меняется.
    processor.process(&mut samples[..switch], switch, 1);

    let mut bands = [0.0f32; BAND_COUNT];
    bands[4] = 20.0;
    processor.set_bands(&EqBands {
        enabled: true,
        preamp_db: 0.0,
        bands,
    });
    processor.process(&mut samples[switch..], frames - switch, 1);

    // Разрыв в самой точке смены: в пике сигнал почти не меняется, значит и
    // выход не должен прыгать. Граница — четыре естественных шага синуса
    // (0.0341): рампа амплитуцы добавляет не больше (10 − 1) / 2400 ≈ 0.004 на
    // сэмпл, остальное — запас. Со сглаживанием скачок 0.0085, при мгновенной
    // смене коэффициентов — 0.1716, и тест падает.
    let natural = (signal[switch] - signal[switch - 1]).abs();
    let jump = (samples[switch] - samples[switch - 1]).abs();
    assert!(
        jump <= natural * 4.0,
        "разрыв в точке смены полосы: {jump}, естественный шаг сигнала {natural}"
    );

    // После смены выход меняется не быстрее наклона усиленного сигнала:
    // амплитуда выхода — до 10 (вход 1, усиление ×10), берём 11 с запасом на
    // переходный процесс; наклон синуса амплитуды A — A·2π·f0/fs. В формуле
    // частота сигнала, а не полосы: сейчас они совпадают, но наклон задаёт
    // именно сигнал. Граница — 1.4399, фактический максимум по симуляции
    // каскада — 1.3058.
    let bound = 11.0 * 2.0 * std::f32::consts::PI * SIGNAL_HZ / RATE;
    let mut steepest = 0.0f32;
    for index in switch..frames - 1 {
        steepest = steepest.max((samples[index + 1] - samples[index]).abs());
    }
    assert!(
        steepest < bound,
        "скачок при смене полосы: {steepest}, граница {bound}"
    );
}

#[test]
fn the_response_at_a_peak_band_matches_the_calculated_gain() {
    // Восемь средних полос — пики: на своей частоте усиление полное.
    for (index, &f0) in BAND_FREQUENCIES.iter().enumerate() {
        // Крайние полосы — полки: их усиление считает другой тест.
        if index == 0 || index + 1 == BAND_COUNT {
            continue;
        }
        assert_gain(gain_db_at(index, f0), BOOST_DB);
    }
}

#[test]
fn the_response_at_a_shelf_cutoff_is_half_the_gain() {
    // Крайние полосы — полки: на частоте среза усиление вдвое меньше.
    assert_gain(gain_db_at(0, BAND_FREQUENCIES[0]), BOOST_DB / 2.0);
    assert_gain(
        gain_db_at(BAND_COUNT - 1, BAND_FREQUENCIES[BAND_COUNT - 1]),
        BOOST_DB / 2.0,
    );
}

#[test]
fn the_response_at_the_opposite_edge_is_unchanged() {
    // Нижняя полка не трогает верхний край, верхняя — нижний.
    assert_gain(gain_db_at(0, HIGH_EDGE_HZ), 0.0);
    assert_gain(gain_db_at(BAND_COUNT - 1, LOW_EDGE_HZ), 0.0);
}
