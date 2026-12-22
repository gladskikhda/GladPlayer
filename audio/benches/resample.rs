//! Бюджет ресемплера (docs/08-quality.md, §3): `resample_44_48` ≤ 6 мс.

// Макрос `criterion_group` генерирует функцию без документации —
// `missing_docs` на ней срабатывает, а документацию к ней не приписать.
#![allow(missing_docs)]

use criterion::{Criterion, criterion_group, criterion_main};
use gladplayer_audio::decode::resample::Resampler;

fn resampler() -> Resampler {
    // Бюджет измеряет качественный режим — он по умолчанию
    // (docs/06-persistence.md, §3).
    Resampler::new(44_100, 48_000, 2, false)
        .expect("ресемплер создан")
        .expect("при разных частотах ресемплер нужен")
}

fn resample_44_48(c: &mut Criterion) {
    let input: Vec<f32> = (0..44_100 * 2)
        .map(|index| (index as f32 * 0.01).sin())
        .collect();
    c.bench_function("resample_44_48", |b| {
        b.iter_batched(
            resampler,
            |mut resampler| resampler.process(&input).expect("ресемплинг"),
            criterion::BatchSize::SmallInput,
        );
    });
}

criterion_group!(benches, resample_44_48);
criterion_main!(benches);
