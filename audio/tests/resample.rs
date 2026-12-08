//! Ресемплинг: обход частот и точное число кадров.

use gladplayer_audio::decode::resample::Resampler;

#[test]
fn equal_rates_bypass_resampler() {
    let resampler = Resampler::new(48_000, 48_000, 2).expect("ресемплер создан");
    assert!(
        resampler.is_none(),
        "при равных частотах ресемплер не нужен"
    );
}

#[test]
fn resampling_keeps_same_number_of_frames() {
    let mut resampler = Resampler::new(44_100, 48_000, 2)
        .expect("ресемплер создан")
        .expect("при разных частотах ресемплер нужен");
    let input = vec![0.1_f32; 44_100 * 2];
    let output = resampler.process(&input).expect("ресемплинг");
    let tail = resampler.flush().expect("хвост ресемплера");
    // Секунда на входе — секунда на выходе: 48 000 кадров с учётом хвоста.
    let frames = (output.len() + tail.len()) / 2;
    let expected = 48_000;
    assert!(
        frames.abs_diff(expected) <= 2,
        "кадров {frames}, ожидалось {expected}"
    );
}

#[test]
fn flush_works_when_input_is_multiple_of_chunk() {
    // 67 072 кадра = 262 × 256: число кадров кратно размеру чанка, поэтому
    // хвоста не остаётся. `rubato` отклоняет пустой вход, значит `flush()`
    // обязан отработать без ошибки.
    let mut resampler = Resampler::new(44_100, 48_000, 2)
        .expect("ресемплер создан")
        .expect("при разных частотах ресемплер нужен");
    let input = vec![0.1_f32; 67_072 * 2];
    let output = resampler.process(&input).expect("ресемплинг");
    let tail = resampler.flush().expect("хвост ресемплера");
    let frames = (output.len() + tail.len()) / 2;
    let expected = (67_072_f64 * 48_000.0 / 44_100.0).round() as usize;
    assert!(
        frames.abs_diff(expected) <= 2,
        "кадров {frames}, ожидалось {expected}"
    );
}
