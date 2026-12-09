//! Gapless-склейка: WAV-пара без слышимого разрыва (docs/04-audio.md, §9).
//!
//! Стык — конец первого файла и начало второго: между ними не должно быть
//! тишины длиннее 1 мс, и ни один кадр не теряется.

use std::path::PathBuf;
use std::time::Duration;

use gladplayer_audio::decode::{SymphoniaDecoder, TrackDecoder};

/// Частота фикстур пары, Гц.
const RATE: u32 = 44_100;
/// Число каналов в блоке декодера: всегда два — моно дублируется в стерео
/// (`audio/src/decode/mod.rs`).
const CHANNELS: usize = 2;
/// Допуск из `docs/04-audio.md` §9: не более 1 мс тишины на стыке.
const MAX_SILENCE: Duration = Duration::from_millis(1);
/// Порог тишины: амплитуда, ниже которой кадр считается тихим.
const SILENCE_LEVEL: f32 = 0.001;
/// Окно стыка: столько секунд с каждой стороны проверяем.
const JUNCTION: f64 = 1.0;

/// Пара WAV: первый трек и следующий за ним, с номинальным числом кадров.
const PAIR: [(&str, u64); 2] = [
    ("tone_44100_stereo.wav", 132_300),
    ("tone_44100_mono.wav", 88_200),
];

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

/// Декодировать файл целиком — перемеженные кадры.
fn decode(name: &str) -> Vec<f32> {
    let path = fixture(name);
    let mut decoder = SymphoniaDecoder::open(&path, RATE).expect("файл открыт");
    let mut samples: Vec<f32> = Vec::new();
    while let Some(block) = decoder.decode_next().expect("декодер не ошибся") {
        samples.extend_from_slice(&block);
    }
    samples
}

/// Самая длинная серия тихих кадров в окне стыка.
fn longest_silence(joined: &[f32], from: usize, to: usize) -> usize {
    let mut longest = 0_usize;
    let mut current = 0_usize;
    for frame in from..to {
        let left = joined[frame * CHANNELS];
        if left.abs() < SILENCE_LEVEL {
            current += 1;
            longest = longest.max(current);
        } else {
            current = 0;
        }
    }
    longest
}

#[test]
fn wav_pair_joins_without_a_silent_gap() {
    let first = decode(PAIR[0].0);
    let second = decode(PAIR[1].0);
    let first_frames = first.len() / CHANNELS;
    let second_frames = second.len() / CHANNELS;
    // Ни один кадр не теряется: каждый файл отдан целиком.
    assert_eq!(
        first_frames, PAIR[0].1 as usize,
        "{}: кадров {first_frames}, ожидалось {}",
        PAIR[0].0, PAIR[0].1
    );
    assert_eq!(
        second_frames, PAIR[1].1 as usize,
        "{}: кадров {second_frames}, ожидалось {}",
        PAIR[1].0, PAIR[1].1
    );

    // Склейка: конец первого и начало второго.
    let mut joined = first.clone();
    joined.extend_from_slice(&second);
    assert_eq!(
        joined.len() / CHANNELS,
        first_frames + second_frames,
        "на стыке потеряны кадры"
    );

    // Окно стыка: секунда до и секунда после.
    let window = (JUNCTION * f64::from(RATE)) as usize;
    let from = first_frames.saturating_sub(window);
    let to = (first_frames + window).min(first_frames + second_frames);
    let silence = longest_silence(&joined, from, to);
    let limit = (MAX_SILENCE.as_secs_f64() * f64::from(RATE)) as usize;
    assert!(
        silence <= limit,
        "на стыке {silence} тихих кадров, допуск {limit} ({MAX_SILENCE:?})"
    );
}
