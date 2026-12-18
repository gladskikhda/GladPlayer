//! Бюджет анализатора спектра (`docs/08-quality.md`, §3):
//! `spectrum_1s` ≤ 20 мс.
//!
//! Меряется секунда стерео 48 кГц через анализатор: кольцо, окно Ханна,
//! вещественный FFT 1024, 48 лог-групп и сглаживание.

// Макрос `criterion_group` генерирует функцию без документации —
// `missing_docs` на ней срабатывает, а документацию к ней не приписать.
#![allow(missing_docs)]

use criterion::{Criterion, criterion_group, criterion_main};
use gladplayer_audio::spectrum::SpectrumAnalyzer;

/// Частота теста, Гц.
const RATE: u32 = 48_000;

/// Число каналов.
const CHANNELS: usize = 2;

/// Кадров в порции, подаваемой в анализатор.
const CHUNK: usize = 1024;

fn spectrum_1s(c: &mut Criterion) {
    c.bench_function("spectrum_1s", |b| {
        b.iter_batched(
            || {
                let analyzer = SpectrumAnalyzer::new(RATE);
                let mut samples = vec![0.0_f32; CHUNK * CHANNELS];
                for (index, frame) in samples.chunks_exact_mut(CHANNELS).enumerate() {
                    let value =
                        (2.0 * std::f32::consts::PI * 1000.0 * index as f32 / RATE as f32).sin();
                    for sample in frame {
                        *sample = value;
                    }
                }
                (analyzer, samples)
            },
            |(mut analyzer, samples)| {
                let mut total = 0;
                while total < RATE as usize {
                    analyzer.push(&samples, CHANNELS);
                    total += CHUNK;
                }
            },
            criterion::BatchSize::SmallInput,
        );
    });
}

criterion_group!(benches, spectrum_1s);
criterion_main!(benches);
