//! Декодирование фикстур: WAV и MP3.

use std::path::PathBuf;

use gladplayer_audio::decode::{SymphoniaDecoder, TrackDecoder};

fn fixture(name: &str) -> PathBuf {
    // `CARGO_MANIFEST_DIR` — каталог крейта `audio`, на уровень выше него —
    // корень workspace, где `xtask fixtures` складывает набор.
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.pop();
    path.join("target/fixtures").join(name)
}

fn decode_all(decoder: &mut SymphoniaDecoder) -> Vec<f32> {
    let mut out = Vec::new();
    while let Some(block) = decoder.decode_next().expect("декодер не ошибся") {
        out.extend_from_slice(&block);
    }
    out
}

#[test]
fn wav_duration_matches_fixture() {
    let mut decoder =
        SymphoniaDecoder::open(&fixture("tone_44100_stereo.wav"), 44_100).expect("файл открыт");
    let duration = decoder.duration_hint().expect("длительность известна");
    let delta = (duration.as_secs_f64() - 3.0).abs();
    assert!(
        delta < 0.020,
        "длительность {duration:?} отличается от 3 с больше чем на 20 мс"
    );
    let samples = decode_all(&mut decoder);
    // Число кадров — точное: 3 с по 44 100 Гц, допуск один кадр.
    let frames = samples.len() / 2;
    let expected = 44_100 * 3;
    assert!(
        frames.abs_diff(expected) <= 1,
        "кадров {frames}, ожидалось {expected}"
    );
}

#[test]
fn mp3_duration_within_tolerance() {
    let mut decoder =
        SymphoniaDecoder::open(&fixture("tone_44100_stereo_128.mp3"), 44_100).expect("файл открыт");
    let duration = decoder.duration_hint().expect("длительность известна");
    let delta = (duration.as_secs_f64() - 3.0).abs();
    assert!(
        delta < 0.020,
        "длительность {duration:?} отличается от 3 с больше чем на 20 мс"
    );
    let samples = decode_all(&mut decoder);
    // С gapless-обрезкой число кадров совпадает с эталоном в пределах
    // одного кадра: padding кодировщика срезан.
    let frames = samples.len() / 2;
    let expected = 44_100 * 3;
    assert!(
        frames.abs_diff(expected) <= 1,
        "кадров {frames}, ожидалось {expected}"
    );
}

#[test]
fn mono_is_duplicated_to_stereo() {
    let mut decoder =
        SymphoniaDecoder::open(&fixture("tone_44100_mono.wav"), 44_100).expect("файл открыт");
    let samples = decode_all(&mut decoder);
    assert_eq!(samples.len() % 2, 0);
    assert!(samples.len() >= 2, "декодер не вернул ни одного кадра");
    // Кадры перемежены: на кадр два сэмпла — левый и правый. В моно они
    // одинаковые.
    assert!(
        (samples[0] - samples[1]).abs() < 1e-6,
        "моно не продублирован в стерео"
    );
}
