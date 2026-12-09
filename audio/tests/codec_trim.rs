//! Родная обрезка кодеком: сколько кадров отдаёт декодер (docs/04-audio.md, §9).
//!
//! В `symphonia` 0.5.5 родная обрезка есть у MP3 (LAME-заголовок) и у
//! OGG/Vorbis (числа из контейнера): кодек сам срезает хвост. У FLAC и AAC
//! чисел обрезки нет — это ограничение M1 (`docs/04-audio.md`, §2).

use std::path::PathBuf;

use gladplayer_audio::decode::{SymphoniaDecoder, TrackDecoder};

/// Число каналов в блоке декодера: всегда два — моно дублируется в стерео
/// (`audio/src/decode/mod.rs`).
const CHANNELS: usize = 2;

/// Допуск на стыке счётчиков: один кадр.
const FRAME_TOLERANCE: u64 = 1;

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

/// Ожидание по формату: сколько кадров отдаёт декодер.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Expect {
    /// Кадров ровно столько, сколько в номинале: кодек режет хвост.
    Exactly,
    /// Кадров больше номинала: ни кода обрезки, ни padding нет.
    More,
}

/// Набор: файл, частота файла, номинальное число кадров, ожидание.
const FIXTURES: &[(&str, u32, u64, Expect)] = &[
    // MP3 — кодек режет хвост по LAME-заголовку.
    (
        "tone_44100_stereo_128.mp3",
        44_100,
        132_300,
        Expect::Exactly,
    ),
    ("tone_44100_mono_128.mp3", 44_100, 88_200, Expect::Exactly),
    ("tone_48000_stereo_128.mp3", 48_000, 72_000, Expect::Exactly),
    // OGG/Vorbis — кодек режет хвост по числам из контейнера.
    ("tone_44100_stereo.ogg", 44_100, 132_300, Expect::Exactly),
    ("tone_44100_mono.ogg", 44_100, 88_200, Expect::Exactly),
    ("tone_48000_stereo.ogg", 48_000, 72_000, Expect::Exactly),
    // FLAC — кода обрезки нет, но и кодировщик не добавляет padding.
    ("tone_44100_stereo.flac", 44_100, 132_300, Expect::Exactly),
    ("tone_44100_mono.flac", 44_100, 88_200, Expect::Exactly),
    ("tone_48000_stereo24.flac", 48_000, 72_000, Expect::Exactly),
    // AAC — ни кода обрезки, ни padding: кадров больше номинала.
    ("aac-tone.aac", 44_100, 132_300, Expect::More),
    ("aac-tone-short.aac", 44_100, 66_150, Expect::More),
];

/// Сколько кадров отдаёт декодер.
///
/// Частота выхода — частота файла: ресемплинг не нужен, поэтому число кадров
/// сравнивается с номиналом файла, а не с числом кадров устройства.
fn decoded_frames(name: &str, rate: u32) -> u64 {
    let path = fixture(name);
    let mut decoder = SymphoniaDecoder::open(&path, rate).expect("файл открыт");
    let mut frames = 0_u64;
    while let Some(block) = decoder.decode_next().expect("декодер не ошибся") {
        frames += (block.len() / CHANNELS) as u64;
    }
    frames
}

#[test]
fn codec_trim_matches_the_expectation() {
    for (name, rate, nominal, expect) in FIXTURES {
        let frames = decoded_frames(name, *rate);
        match expect {
            // Допуск в один кадр — на стыке счётчиков.
            Expect::Exactly => assert!(
                frames.abs_diff(*nominal) <= FRAME_TOLERANCE,
                "{name}: кадров {frames}, ожидалось {nominal} (допуск {FRAME_TOLERANCE} кадр)"
            ),
            Expect::More => assert!(
                frames > *nominal,
                "{name}: кадров {frames}, ожидалось больше {nominal}"
            ),
        }
    }
}
