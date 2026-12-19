//! Тесты анализатора спектра (`docs/04-audio.md`, §8).
//!
//! Примеры покрывают лог-группы, нормировку, сглаживание, сброс и
//! частоту обновления.

use gladplayer_audio::spectrum::{F_MAX, F_MIN, SMOOTHING, SPECTRUM_BINS, SpectrumAnalyzer};

/// Частота сэмплов основного теста, Гц.
const RATE: u32 = 48_000;

/// Кадров в порции, подаваемой в анализатор.
const CHUNK: usize = 1024;

/// Число каналов порции.
const CHANNELS: usize = 2;

/// Индекс лог-группы для частоты по формуле из `docs/04-audio.md` §8.
fn group_of(frequency: f32) -> usize {
    let position = (frequency / F_MIN).ln() / (F_MAX / F_MIN).ln() * SPECTRUM_BINS as f32;
    position.floor() as usize
}

/// Подаёт `seconds` секунд синуса и возвращает последние бины.
fn run_tone(
    analyzer: &mut SpectrumAnalyzer,
    rate: u32,
    frequency: f32,
    amplitude: f32,
    seconds: f32,
) -> [f32; SPECTRUM_BINS] {
    let total = (rate as f32 * seconds) as usize;
    let mut last = [0.0_f32; SPECTRUM_BINS];
    let mut start = 0;
    while start < total {
        let end = (start + CHUNK).min(total);
        let mut frames = Vec::with_capacity((end - start) * CHANNELS);
        for index in start..end {
            let phase = 2.0 * std::f32::consts::PI * frequency * index as f32 / rate as f32;
            let sample = amplitude * phase.sin();
            for _ in 0..CHANNELS {
                frames.push(sample);
            }
        }
        if let Some(bins) = analyzer.push(&frames, CHANNELS) {
            last = bins;
        }
        start = end;
    }
    last
}

/// Подаёт `seconds` секунд тишины и возвращает все полученные бины.
fn run_silence(
    analyzer: &mut SpectrumAnalyzer,
    rate: u32,
    seconds: f32,
) -> Vec<[f32; SPECTRUM_BINS]> {
    let total = (rate as f32 * seconds) as usize;
    let frames = vec![0.0_f32; CHUNK * CHANNELS];
    let mut outputs = Vec::new();
    let mut remaining = total;
    while remaining > 0 {
        let take = remaining.min(CHUNK);
        let slice = &frames[..take * CHANNELS];
        if let Some(bins) = analyzer.push(slice, CHANNELS) {
            outputs.push(bins);
        }
        remaining -= take;
    }
    outputs
}

#[test]
fn a_sine_lands_in_the_matching_log_group() {
    let mut analyzer = SpectrumAnalyzer::new(RATE);
    let bins = run_tone(&mut analyzer, RATE, 1000.0, 0.5, 0.5);
    let expected = group_of(1000.0);
    assert!(
        bins[expected] > 0.5,
        "группа {expected} слишком тихая: {}",
        bins[expected]
    );
    let (peak, value) = bins
        .iter()
        .copied()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .expect("48 бинов");
    assert!(
        (expected.saturating_sub(1)..=expected + 1).contains(&peak),
        "пик в группе {peak} ({value}), ожидали около {expected}"
    );
}

#[test]
fn silence_gives_zero() {
    let mut analyzer = SpectrumAnalyzer::new(RATE);
    let outputs = run_silence(&mut analyzer, RATE, 0.5);
    assert!(!outputs.is_empty(), "за 0.5 с должны быть результаты");
    for bins in outputs {
        assert!(bins.iter().all(|&value| value == 0.0));
    }
}

#[test]
fn the_log_scale_covers_40hz_to_16khz() {
    let ratio = F_MAX / F_MIN;
    let mut previous = F_MIN;
    for index in 1..=SPECTRUM_BINS {
        let edge = F_MIN * ratio.powf(index as f32 / SPECTRUM_BINS as f32);
        assert!(edge > previous, "границы лог-сетки не монотонны");
        previous = edge;
    }
    assert!((previous - F_MAX).abs() < 1.0, "верхняя граница {previous}");

    // 50 Гц на 44.1 кГц: бин 1 — 43.07 Гц, первая группа [40, 45.3).
    let rate = 44_100;
    let mut analyzer = SpectrumAnalyzer::new(rate);
    let low = run_tone(&mut analyzer, rate, 50.0, 0.5, 0.5);
    assert!(low[0] > 0.3, "50 Гц в первой группе: {}", low[0]);

    let mut analyzer = SpectrumAnalyzer::new(rate);
    let high = run_tone(&mut analyzer, rate, 15_000.0, 0.5, 0.5);
    assert!(
        high[SPECTRUM_BINS - 1] > 0.5,
        "15 кГц в последней группе: {}",
        high[SPECTRUM_BINS - 1]
    );
}

#[test]
fn narrow_low_groups_are_filled_by_interpolation() {
    // 60 Гц при 44.1 кГц попадает в группу без FFT-бина: бин 1 — 43.1 Гц,
    // бин 2 — 86.1 Гц. Столбик не должен оставаться пустым.
    let rate = 44_100;
    let mut analyzer = SpectrumAnalyzer::new(rate);
    let bins = run_tone(&mut analyzer, rate, 60.0, 0.5, 0.5);
    let group = group_of(60.0);
    assert!(
        bins[group] > 0.3,
        "группа {group} с 60 Гц пуста: {}",
        bins[group]
    );
}

#[test]
fn every_group_reacts_to_a_broadband_signal() {
    for rate in [44_100, 48_000] {
        let mut analyzer = SpectrumAnalyzer::new(rate);
        // 48 тонов по геометрическим центрам групп: все столбики получают энергию.
        let centers: Vec<f32> = (0..SPECTRUM_BINS)
            .map(|index| F_MIN * (F_MAX / F_MIN).powf((index as f32 + 0.5) / SPECTRUM_BINS as f32))
            .collect();
        let total = rate as usize / 4;
        let chunk = 1024;
        let mut last = [0.0_f32; SPECTRUM_BINS];
        let mut start = 0;
        while start < total {
            let end = (start + chunk).min(total);
            let mut frames = Vec::with_capacity((end - start) * CHANNELS);
            for index in start..end {
                let t = index as f32 / rate as f32;
                let mut sample = 0.0_f32;
                for &frequency in &centers {
                    sample += 0.15 * (2.0 * std::f32::consts::PI * frequency * t).sin();
                }
                for _ in 0..CHANNELS {
                    frames.push(sample);
                }
            }
            if let Some(bins) = analyzer.push(&frames, CHANNELS) {
                last = bins;
            }
            start = end;
        }
        for (group, value) in last.iter().enumerate() {
            assert!(
                *value > 0.2,
                "частота {rate}: группа {group} не отреагировала: {value}"
            );
        }
    }
}

#[test]
fn smoothing_decays_by_0_85() {
    let mut analyzer = SpectrumAnalyzer::new(RATE);
    let tone = run_tone(&mut analyzer, RATE, 1000.0, 0.5, 0.2);
    let group = group_of(1000.0);
    let previous = tone[group];
    assert!(previous > 0.5);

    let outputs = run_silence(&mut analyzer, RATE, 0.5);
    assert!(outputs.len() >= 3);
    let first = outputs[0][group];
    let expected = previous * SMOOTHING;
    assert!(
        (first - expected).abs() < 1e-4,
        "первый кадр {first}, ожидали {expected}"
    );
    let second = outputs[1][group];
    assert!(second < first);
    assert!((second - first * SMOOTHING).abs() < 1e-4);
}

#[test]
fn reset_drops_the_previous_state() {
    let mut analyzer = SpectrumAnalyzer::new(RATE);
    let tone = run_tone(&mut analyzer, RATE, 1000.0, 0.5, 0.2);
    let group = group_of(1000.0);
    assert!(tone[group] > 0.5);

    analyzer.reset();
    let outputs = run_silence(&mut analyzer, RATE, 0.2);
    assert!(!outputs.is_empty());
    for bins in outputs {
        assert!(bins.iter().all(|&value| value == 0.0));
    }
}

#[test]
fn rate_limits_output_to_30hz() {
    let mut analyzer = SpectrumAnalyzer::new(RATE);
    let samples = vec![0.1_f32; CHUNK * CHANNELS];
    let mut emitted = 0;
    let mut total = 0;
    while total < RATE as usize {
        let take = (RATE as usize - total).min(CHUNK);
        if analyzer
            .push(&samples[..take * CHANNELS], CHANNELS)
            .is_some()
        {
            emitted += 1;
        }
        total += take;
    }
    assert!(
        (29..=31).contains(&emitted),
        "за секунду получено {emitted} результатов"
    );
}
