//! Длительность треков: у всех форматов, кроме AAC, число кадров точное.
//!
//! Набор — все 20 фикстур из `cargo run -p xtask -- fixtures` (AC M1-5).
//! Допуск — из `docs/04-audio.md` §9: 20 мс для WAV, MP3, FLAC и OGG и 250 мс
//! для AAC, где число кадров оценивается по битрейту.

use std::path::PathBuf;
use std::time::Duration;

use gladplayer_audio::decode::{SymphoniaDecoder, TrackDecoder};

/// Допуск из `docs/04-audio.md` §9: WAV, MP3, FLAC, OGG.
const TOLERANCE: Duration = Duration::from_millis(20);

/// Допуск из `docs/04-audio.md` §9: AAC — там число кадров оценено по
/// битрейту (`symphonia-codec-aac-0.5.5/src/adts.rs:148`), поэтому расхождение
/// с фактом достигает сотен миллисекунд.
const TOLERANCE_AAC: Duration = Duration::from_millis(250);

fn fixture(name: &str) -> PathBuf {
    // `CARGO_MANIFEST_DIR` — каталог крейта `audio`, на уровень выше него —
    // корень workspace, где `xtask fixtures` складывает набор.
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.pop();
    let path = path.join("target/fixtures").join(name);
    // Набора в репозитории нет: после `cargo clean` каталога `target/fixtures`
    // не будет. Сообщение прямо называет причину, а не «файл открыт».
    assert!(
        path.exists(),
        "набор фикстур не сгенерирован — выполните `cargo run -p xtask -- fixtures` \
         (нет файла {})",
        path.display()
    );
    path
}

/// Набор фикстур: имя, ожидаемая длительность в секундах, частота файла.
///
/// Ровно 20 файлов (AC M1-5). Список совпадает с тем, что генерирует
/// `cargo run -p xtask -- fixtures`. Для WAV, MP3, FLAC и OGG номинальная
/// длительность совпадает с эталоном `ffprobe` — на этом и построен допуск
/// §9. Для AAC номинал с `ffprobe` не совпадает (3,0 с против 3,180138 с), и
/// допуск обоснован отклонением от `ffprobe`: 231 мс для `aac-tone.aac` и
/// 154 мс для `aac-tone-short.aac`.
const FIXTURES: &[(&str, f64, u32)] = &[
    // WAV — 5 файлов.
    ("tone_44100_stereo.wav", 3.0, 44_100),
    ("tone_44100_mono.wav", 2.0, 44_100),
    ("tone_48000_stereo24.wav", 1.5, 48_000),
    ("tone_48000_mono16.wav", 2.5, 48_000),
    ("tone_22050_stereo.wav", 4.0, 22_050),
    // MP3 — 5 файлов.
    ("tone_44100_stereo_128.mp3", 3.0, 44_100),
    ("tone_44100_stereo_192.mp3", 3.0, 44_100),
    ("tone_44100_stereo_320.mp3", 3.0, 44_100),
    ("tone_44100_mono_128.mp3", 2.0, 44_100),
    ("tone_48000_stereo_128.mp3", 1.5, 48_000),
    // FLAC — 5 файлов.
    ("tone_44100_stereo.flac", 3.0, 44_100),
    ("tone_44100_mono.flac", 2.0, 44_100),
    ("tone_48000_stereo24.flac", 1.5, 48_000),
    ("tone_44100_stereo_2s5.flac", 2.5, 44_100),
    ("tone_48000_mono.flac", 1.0, 48_000),
    // OGG — 3 файла.
    ("tone_44100_stereo.ogg", 3.0, 44_100),
    ("tone_44100_mono.ogg", 2.0, 44_100),
    ("tone_48000_stereo.ogg", 1.5, 48_000),
    // AAC — 2 файла (закоммиченные эталоны).
    ("aac-tone.aac", 3.0, 44_100),
    ("aac-tone-short.aac", 1.5, 44_100),
];

#[test]
fn every_fixture_reports_duration_within_tolerance() {
    for (name, expected, rate) in FIXTURES {
        let path = fixture(name);
        // Частота выхода — частота файла: ресемплинг не влияет на результат,
        // а `duration_hint` и так отдаёт длительность в масштабе исходного
        // файла.
        let decoder = SymphoniaDecoder::open(&path, *rate).expect("файл открыт");
        let duration = decoder.duration_hint().expect("длительность известна");
        let expected = Duration::from_secs_f64(*expected);
        let diff = duration.abs_diff(expected);
        // Для AAC число кадров — оценка по битрейту, допуск шире.
        let tolerance = if name.ends_with(".aac") {
            TOLERANCE_AAC
        } else {
            TOLERANCE
        };
        assert!(
            diff <= tolerance,
            "{name}: длительность {duration:?}, ожидалось {expected:?}, \
             отклонение {diff:?}, допуск {tolerance:?}"
        );
    }
}
