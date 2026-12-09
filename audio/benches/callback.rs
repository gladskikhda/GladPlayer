//! Бюджет колбэка (docs/08-quality.md, §3): `audio_callback` ≤ 5.6 мс.
//!
//! Меряется работа колбэка: чтение кадров из кольца и сведение микшером.
//! Ресемплер в этой части конвейера не участвует — у него отдельный бюджет
//! (`resample_44_48`, `audio/benches/resample.rs`).

// Макрос `criterion_group` генерирует функцию без документации —
// `missing_docs` на ней срабатывает, а документацию к ней не приписать.
#![allow(missing_docs)]

use criterion::{Criterion, criterion_group, criterion_main};
use gladplayer_audio::mixer::Mixer;
use gladplayer_audio::ring::RingProducer;

/// Кадров в одном вызове колбэка.
const BLOCK_FRAMES: usize = 512;

/// Число каналов потока вывода.
const CHANNELS: usize = 2;

fn audio_callback(c: &mut Criterion) {
    // Микшер — общий для движка и колбэка: создаётся один раз, как в движке.
    let mixer = Mixer::new(CHANNELS);
    c.bench_function("audio_callback", |b| {
        b.iter_batched(
            || {
                // Кольцо с одним блоком кадров: как в момент воспроизведения.
                let (mut producer, consumer) = RingProducer::new(CHANNELS);
                let block: Vec<f32> = (0..BLOCK_FRAMES * CHANNELS)
                    .map(|index| (index as f32 * 0.01).sin())
                    .collect();
                let _ = producer.push_frames(&block);
                let buffer = vec![0.0_f32; BLOCK_FRAMES * CHANNELS];
                let out = vec![0.0_f32; BLOCK_FRAMES * CHANNELS];
                (producer, consumer, buffer, out)
            },
            |(producer, mut consumer, mut buffer, mut out)| {
                // В колбэке аллокаций нет (INV-3): буферы выделены заранее.
                let read = consumer.read_frames(&mut buffer);
                mixer.mix(&buffer[..read * CHANNELS], read, &mut out);
                drop(producer);
            },
            criterion::BatchSize::SmallInput,
        );
    });
}

criterion_group!(benches, audio_callback);
criterion_main!(benches);
