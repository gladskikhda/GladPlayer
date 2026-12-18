//! Бюджет EQ (docs/08-quality.md, §3): `eq_10band` ≤ 4 мс.
//!
//! Меряется установившийся режим: секунда стерео 44.1 кГц через каскад из
//! десяти полос. Рампа сглаживания к этому моменту закончена, поэтому
//! дополнительной работы на сэмпл нет.

// Макрос `criterion_group` генерирует функцию без документации —
// `missing_docs` на ней срабатывает, а документацию к ней не приписать.
#![allow(missing_docs)]

use criterion::{Criterion, criterion_group, criterion_main};
use gladplayer_audio::eq::EqBands;
use gladplayer_audio::eq::processor::EqProcessor;

/// Частота теста, Гц.
const RATE: f32 = 44_100.0;

/// Число каналов.
const CHANNELS: usize = 2;

/// Секунда стерео, кадров.
const FRAMES: usize = 44_100;

fn eq_10band(c: &mut Criterion) {
    c.bench_function("eq_10band", |b| {
        b.iter_batched(
            || {
                let mut processor = EqProcessor::new(RATE);
                let mut bands = [0.0_f32; 10];
                bands[4] = 6.0;
                processor.set_bands(&EqBands {
                    enabled: true,
                    preamp_db: 0.0,
                    bands,
                });
                // Прогон рампа: дальше каскад работает в установившемся режиме.
                let frames = FRAMES * CHANNELS;
                let mut warmup = vec![0.0_f32; frames];
                processor.process(&mut warmup, FRAMES, CHANNELS);
                (processor, warmup)
            },
            |(mut processor, mut samples)| {
                processor.process(&mut samples, FRAMES, CHANNELS);
            },
            criterion::BatchSize::SmallInput,
        );
    });
}

criterion_group!(benches, eq_10band);
criterion_main!(benches);
