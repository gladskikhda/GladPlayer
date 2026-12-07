//! Кольцо и микшер: порядок каналов, громкость, лимитер, сведение в моно.

use gladplayer_audio::mixer::{LIMIT, Mixer};
use gladplayer_audio::ring::{
    MAX_CHANNELS, PREFILL_FRAMES, RING_FRAMES, RING_WRITE_FRAMES, RingFull, RingProducer,
    UnderrunCounter,
};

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
#[should_panic(expected = "кольцо умеет от 1 до 2 каналов")]
fn ring_rejects_zero_channels() {
    let _ = RingProducer::new(0);
}

#[test]
#[should_panic(expected = "кольцо умеет от 1 до 2 каналов")]
fn ring_rejects_more_than_two_channels() {
    let _ = RingProducer::new(3);
}

#[test]
fn ring_constants_match_the_spec() {
    // Ёмкость кольца — 4096 кадров, prefill — половина ёмкости, блок записи —
    // четверть (docs/04-audio.md, §5).
    assert_eq!(RING_FRAMES, 4096);
    assert_eq!(PREFILL_FRAMES, 2048);
    assert_eq!(RING_WRITE_FRAMES, 1024);
    assert_eq!(MAX_CHANNELS, 2);
}

#[test]
fn ring_full_does_not_write_block_partially() {
    let (mut producer, mut consumer) = RingProducer::new(2);
    // Заполняем кольцо так, чтобы остался ровно один свободный кадр:
    // 4095 кадров по 2 сэмпла — 8190 сэмплов из 8192.
    let block = vec![0.5_f32; 8190];
    producer.push_frames(&block).expect("кольцо пусто");
    assert_eq!(producer.slots_free(), 1);
    assert_eq!(producer.frames_used(), 4095);
    // Блок из двух кадров не помещается в один свободный кадр: не пишется
    // ничего целиком, ошибка возвращается вызывающему (docs/04-audio.md, §5).
    let full = producer.push_frames(&[0.25, 0.25, 0.25, 0.25]).unwrap_err();
    assert_eq!(full, RingFull);
    // Частичной записи нет: свободный кадр на месте, данные прежние.
    assert_eq!(producer.slots_free(), 1);
    assert_eq!(producer.frames_used(), 4095);
    let mut interleaved = vec![0.0_f32; 2];
    assert_eq!(consumer.read_frames(&mut interleaved), 1);
    assert_eq!(interleaved, vec![0.5, 0.5]);
}

#[test]
fn underrun_counter_counts_hungry_frames() {
    let counter = UnderrunCounter::new();
    assert_eq!(counter.get(), 0);
    counter.add(3);
    assert_eq!(counter.get(), 3);
    // Копия счётчика — тот же счётчик: колбэк и UI видят одно значение.
    let copy = counter.clone();
    copy.add(4);
    assert_eq!(counter.get(), 7);
    assert_eq!(copy.get(), 7);
}

#[test]
fn ring_consumer_exposes_underrun_counter() {
    let (_producer, consumer) = RingProducer::new(2);
    let counter = consumer.underruns();
    assert_eq!(counter.get(), 0);
    counter.add(12);
    assert_eq!(consumer.underruns().get(), 12);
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

#[test]
fn mixer_volume_is_cubic() {
    let mixer = Mixer::new(2);
    mixer.set_volume(0.5);
    assert_eq!(mixer.volume(), 0.5);
    let mut out = vec![0.0_f32; 2];
    mixer.mix(&[1.0, 1.0], 1, &mut out);
    // В DSP — кубическая кривая: gain = v³ = 0,125 (docs/04-audio.md, §6).
    // Значение ниже порога лимитера, значит выход без искажений.
    assert!(
        (out[0] - 0.125).abs() < 1e-6,
        "кубическая громкость: {}",
        out[0]
    );
    assert!(
        (out[1] - 0.125).abs() < 1e-6,
        "кубическая громкость: {}",
        out[1]
    );
}

#[test]
fn mixer_volume_is_clamped_to_unit_range() {
    let mixer = Mixer::new(2);
    mixer.set_volume(2.0);
    assert_eq!(mixer.volume(), 1.0);
    mixer.set_volume(-1.0);
    assert_eq!(mixer.volume(), 0.0);
}

#[test]
fn mixer_mute_is_a_flag_not_a_gain_reset() {
    let mixer = Mixer::new(2);
    mixer.set_volume(0.5);
    mixer.set_muted(true);
    assert!(mixer.muted());
    // Значение громкости сохраняется: mute — флаг, а не обнуление громкости.
    assert_eq!(mixer.volume(), 0.5);
    let mut out = vec![0.0_f32; 2];
    mixer.mix(&[1.0, 1.0], 1, &mut out);
    assert_eq!(out, vec![0.0, 0.0], "mute должен давать тишину");
    // Снятие флага возвращает звук.
    mixer.set_muted(false);
    assert!(!mixer.muted());
    mixer.mix(&[1.0, 1.0], 1, &mut out);
    assert!((out[0] - 0.125).abs() < 1e-6, "после mute: {}", out[0]);
}

#[test]
#[should_panic(expected = "микшер умеет от 1 до 2 каналов")]
fn mixer_rejects_more_than_two_channels() {
    let _mixer = Mixer::new(3);
}

#[test]
#[should_panic(expected = "микшер умеет от 1 до 2 каналов")]
fn mixer_rejects_zero_channels() {
    let _mixer = Mixer::new(0);
}

#[test]
fn mixer_limit_threshold_is_public_constant() {
    let mixer = Mixer::new(2);
    let mut out = vec![0.0_f32; 2];
    // Ровно на пороге лимитер — тождество: превышения ещё нет.
    mixer.mix(&[LIMIT, LIMIT], 1, &mut out);
    assert!(
        (out[0] - LIMIT).abs() < 1e-6,
        "на пороге лимитер — тождество: {}",
        out[0]
    );
    // Чуть выше порога — мягкое смягчение, но не ноль и не жёсткий срез.
    let above = LIMIT * 1.01;
    mixer.mix(&[above, above], 1, &mut out);
    assert!(out[0] < above, "выше порога лимитер смягчает: {}", out[0]);
    assert!(out[0] > 0.7, "выше порога лимитер смягчает: {}", out[0]);
}

#[test]
fn mix_does_not_panic_on_short_buffers() {
    let mixer = Mixer::new(2);
    // Выход короче заявленного: обрабатывается столько кадров, сколько есть.
    let mut out = vec![0.0_f32; 2];
    mixer.mix(&[0.5, 0.5], 4, &mut out);
    assert_eq!(out, vec![0.5, 0.5]);
    // Вход короче заявленного: целых кадров нет — весь выход тишина.
    let mut out = vec![9.0_f32; 8];
    mixer.mix(&[0.5], 4, &mut out);
    assert_eq!(out, vec![0.0; 8]);
}
