//! Ресемплинг: обход частот и точное число кадров.

use gladplayer_audio::AudioError;
use gladplayer_audio::decode::resample::Resampler;

#[test]
fn equal_rates_bypass_resampler() {
    let resampler = Resampler::new(48_000, 48_000, 2, false).expect("ресемплер создан");
    assert!(
        resampler.is_none(),
        "при равных частотах ресемплер не нужен"
    );
}

#[test]
fn resampling_keeps_same_number_of_frames() {
    let mut resampler = Resampler::new(44_100, 48_000, 2, false)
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
    let mut resampler = Resampler::new(44_100, 48_000, 2, false)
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

/// Остатки 247..255 по модулю 256 — дефектные: первый вызов
/// `process_partial` не добирал хвост фильтра, и на выходе не хватало до
/// десяти кадров, а конец сигнала терялся.
#[test]
fn flush_returns_exactly_expected_frames() {
    for (input_rate, output_rate) in [(44_100_u32, 48_000_u32), (48_000, 44_100)] {
        for remainder in 247..=255_usize {
            for chunks in [0_usize, 1, 2] {
                let frames = chunks * 256 + remainder;
                let mut resampler = Resampler::new(input_rate, output_rate, 2, false)
                    .expect("ресемплер создан")
                    .expect("при разных частотах ресемплер нужен");
                let input = vec![0.1_f32; frames * 2];
                let output = resampler.process(&input).expect("ресемплинг");
                let tail = resampler.flush().expect("хвост ресемплера");
                let got = (output.len() + tail.len()) / 2;
                let expected = (frames as f64 * f64::from(output_rate) / f64::from(input_rate))
                    .round() as usize;
                assert_eq!(
                    got, expected,
                    "{input_rate} → {output_rate}, {frames} кадров: получено {got}, ожидалось {expected}"
                );
            }
        }
    }
}

/// Импульс в последнем кадре должен остаться в выходе: до правки `flush()`
/// конец сигнала терялся, и на выходе была тишина.
#[test]
fn flush_keeps_the_last_frame() {
    let frames = 255_usize;
    let mut resampler = Resampler::new(44_100, 48_000, 2, false)
        .expect("ресемплер создан")
        .expect("при разных частотах ресемплер нужен");
    let mut input = vec![0.0_f32; frames * 2];
    input[(frames - 1) * 2] = 1.0;
    input[(frames - 1) * 2 + 1] = 1.0;
    let output = resampler.process(&input).expect("ресемплинг");
    let tail = resampler.flush().expect("хвост ресемплера");
    let mut all = output;
    all.extend_from_slice(&tail);
    let peak = all
        .iter()
        .fold(0.0_f32, |peak, value| peak.max(value.abs()));
    assert!(
        peak > 0.1,
        "импульс последнего кадра потерян: пик {peak}, кадров {}",
        all.len() / 2
    );
}

#[test]
fn zero_channels_are_rejected() {
    let error = Resampler::new(44_100, 48_000, 0, false).expect_err("нулевые каналы отклонены");
    assert!(
        matches!(&error, AudioError::Resample(message) if message.contains("каналов")),
        "ожидалась ошибка «нет каналов», получено {error:?}"
    );
}

#[test]
fn zero_rate_is_rejected() {
    let error = Resampler::new(0, 48_000, 2, false).expect_err("нулевая частота отклонена");
    assert!(
        matches!(&error, AudioError::Resample(message) if message.contains("нулю")),
        "ожидалась ошибка «частота равна нулю», получено {error:?}"
    );
}
