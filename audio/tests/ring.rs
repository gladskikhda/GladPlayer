//! Кольцо и микшер: порядок каналов, лимитер, сведение в моно.

use gladplayer_audio::mixer::Mixer;
use gladplayer_audio::ring::RingProducer;

#[test]
fn ring_roundtrip_keeps_channel_order() {
    let (mut producer, mut consumer) = RingProducer::new(2);
    // Кадр: левый 0.0, правый 1.0; второй кадр: 2.0 и 3.0.
    producer
        .push_frames(&[0.0, 1.0, 2.0, 3.0])
        .expect("кольцо пусто");
    let mut interleaved = vec![0.0_f32; 2];
    let frames = consumer.read_frames(&mut interleaved);
    assert_eq!(frames, 1);
    assert_eq!(interleaved, vec![0.0, 1.0]);
}

#[test]
fn ring_reports_free_slots_in_frames() {
    let (producer, _consumer) = RingProducer::new(2);
    // Кольцо на 4096 кадров, а не на 4096 сэмплов.
    assert_eq!(producer.slots_free(), 4096);
    assert_eq!(producer.frames_used(), 0);
}

#[test]
fn ring_keeps_channel_order_when_read_is_split() {
    let (mut producer, mut consumer) = RingProducer::new(2);
    producer
        .push_frames(&[0.0, 1.0, 2.0, 3.0])
        .expect("кольцо пусто");
    // Буфер не кратен кадру: читаем целые кадры, порядок каналов не ломается.
    let mut interleaved = vec![0.0_f32; 3];
    assert_eq!(consumer.read_frames(&mut interleaved), 1);
    let mut interleaved = vec![0.0_f32; 2];
    assert_eq!(consumer.read_frames(&mut interleaved), 1);
    assert_eq!(interleaved, vec![2.0, 3.0]);
}

#[test]
fn ring_flush_drops_old_frames() {
    let (mut producer, mut consumer) = RingProducer::new(2);
    producer
        .push_frames(&[0.0, 1.0, 2.0, 3.0])
        .expect("кольцо пусто");
    // Смена трека: хвост прошлого трека в кольцо попадать не должен.
    consumer.flush();
    let mut interleaved = vec![0.0_f32; 2];
    assert_eq!(consumer.read_frames(&mut interleaved), 0);
}

#[test]
fn mixer_applies_cubic_volume_and_limit() {
    let mixer = Mixer::new(2);
    let mut out = vec![0.0_f32; 2];
    mixer.mix(&[1.0, -1.0], 1, &mut out);
    // Громкость по умолчанию — 1.0. Лимитер срабатывает только выше 0.98:
    // 0.98 * tanh(1.0 / 0.98) ≈ 0.7546.
    assert!((out[0] - 0.7546).abs() < 1e-3, "мягкий лимитер: {}", out[0]);
    assert!((out[1] + 0.7546).abs() < 1e-3, "мягкий лимитер: {}", out[1]);
}

#[test]
fn mixer_keeps_signal_below_limit() {
    let mixer = Mixer::new(2);
    let mut out = vec![0.0_f32; 2];
    mixer.mix(&[0.5, -0.5], 1, &mut out);
    // Ниже порога лимитер — тождество.
    assert!((out[0] - 0.5).abs() < 1e-6);
    assert!((out[1] + 0.5).abs() < 1e-6);
}

#[test]
fn mixer_limits_soft_above_threshold() {
    let mixer = Mixer::new(2);
    let mut out = vec![0.0_f32; 2];
    mixer.mix(&[4.0, 4.0], 1, &mut out);
    assert!(out[0] <= 0.98 && out[0] > 0.9, "мягкий лимитер: {}", out[0]);
}

#[test]
fn mixer_sums_to_mono() {
    let mixer = Mixer::new(1);
    let mut out = vec![0.0_f32; 1];
    mixer.mix(&[1.0, 0.0], 1, &mut out);
    assert!((out[0] - 0.5).abs() < 1e-6);
}
