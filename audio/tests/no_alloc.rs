//! INV-3: кольцо и микшер не аллоцируют.
//!
//! Счётчик ставит `dhat`: свой `GlobalAlloc` потребовал бы `unsafe`, а в
//! workspace стоит `unsafe_code = "forbid"` (AGENTS.md, INV-6).
//!
//! Измеряется ровно то, что есть в задаче 3: чтение из кольца
//! (`RingConsumer::read_frames`) и сведение (`Mixer::mix`). Это ядро
//! RT-пути.
//!
//! Полный RT-путь — колбэк движка, который отдаётся драйверу, — меряется
//! отдельно: `audio/src/engine.rs`, модуль `rt_profile`. Внутренние
//! аллокации самого `cpal` (буфер, который выделяет драйвер) профилем не
//! покрываются: они вне нашего кода и в колбэк не входят.

use gladplayer_audio::mixer::Mixer;
use gladplayer_audio::ring::RingProducer;

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// Сколько кадров в одном блоке.
const FRAMES: usize = 512;

/// Сколько секунд аудио играет расширенный ручной прогон
/// (docs/04-audio.md, §9).
const LONG_RUN_SECONDS: usize = 10;

#[test]
fn ring_and_mixer_do_not_allocate() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let (mut producer, mut consumer) = RingProducer::new(2);
    let frames = FRAMES;
    let mut interleaved = vec![0.25_f32; frames * 2];
    producer.push_frames(&interleaved).expect("кольцо пусто");

    let mixer = Mixer::new(2);
    let mut out = vec![0.0_f32; frames * 2];

    let before = dhat::HeapStats::get().total_blocks;

    for _ in 0..64 {
        let read = consumer.read_frames(&mut interleaved);
        mixer.mix(&interleaved[..read * 2], read, &mut out);
    }

    let after = dhat::HeapStats::get().total_blocks;
    assert_eq!(after - before, 0, "кольцо или микшер аллоцировали");
}

/// Расширенный ручной прогон — профиль INV-3: 10 секунд аудио.
///
/// Это профиль аллокаций кольца и микшера, а не прогон AC M1-1
/// «60 с без underrun».
///
/// Обычный тест в CI короткий; этот помечен `#[ignore]` и запускается
/// вручную:
/// `cargo test -p gladplayer-audio --test no_alloc -- --ignored --nocapture`.
#[test]
#[ignore]
fn ring_and_mixer_do_not_allocate_long_run() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let (mut producer, mut consumer) = RingProducer::new(2);
    let frames = FRAMES;
    let mut interleaved = vec![0.25_f32; frames * 2];

    let mixer = Mixer::new(2);
    let mut out = vec![0.0_f32; frames * 2];

    let before = dhat::HeapStats::get().total_blocks;

    // 10 секунд при 44,1 кГц: 441 000 кадров по 512 — 861 итерация.
    let iterations = LONG_RUN_SECONDS * 44_100 / FRAMES;
    for _ in 0..iterations {
        producer.push_frames(&interleaved).expect("кольцо пусто");
        let read = consumer.read_frames(&mut interleaved);
        mixer.mix(&interleaved[..read * 2], read, &mut out);
    }

    let after = dhat::HeapStats::get().total_blocks;
    assert_eq!(after - before, 0, "кольцо или микшер аллоцировали");
}
