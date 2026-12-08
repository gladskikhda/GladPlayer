//! Декодирование фикстур: WAV и MP3.

use std::path::{Path, PathBuf};

use gladplayer_audio::AudioError;
use gladplayer_audio::decode::{SymphoniaDecoder, TrackDecoder};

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

/// Записать битый WAV: `WAVE_FORMAT_EXTENSIBLE` с нулём каналов.
///
/// Такой файл `symphonia` принимает: демакер читает
/// `WAVE_FORMAT_EXTENSIBLE` (`symphonia-format-riff-0.5.5/src/wave/chunks.rs:204-210`),
/// маска каналов из заголовка обнуляется при `n_channels = 0`
/// (`fix_channel_mask`, `symphonia-format-riff-0.5.5/src/common.rs:75`), и в
/// параметры кодека попадает `Channels(0)` — число каналов, равное нулю
/// (`Channels::count()` — это `count_ones()`).
fn write_wav_without_channels(path: &Path) {
    /// GUID подформата PCM (`KSDATAFORMAT_SUBTYPE_PCM`).
    const PCM_GUID: [u8; 16] = [
        0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b,
        0x71,
    ];

    let mut wav: Vec<u8> = Vec::new();
    wav.extend_from_slice(b"RIFF");
    // Размер всего файла без первых восьми байт — проставим в конце.
    wav.extend_from_slice(&0_u32.to_le_bytes());
    wav.extend_from_slice(b"WAVE");

    // Блок `fmt `: расширенный формат, ноль каналов.
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&40_u32.to_le_bytes());
    wav.extend_from_slice(&0xFFFE_u16.to_le_bytes()); // WAVE_FORMAT_EXTENSIBLE
    wav.extend_from_slice(&0_u16.to_le_bytes()); // nChannels = 0
    wav.extend_from_slice(&44_100_u32.to_le_bytes()); // частота
    wav.extend_from_slice(&0_u32.to_le_bytes()); // байт в секунду
    wav.extend_from_slice(&0_u16.to_le_bytes()); // выравнивание блока
    wav.extend_from_slice(&16_u16.to_le_bytes()); // бит на сэмпл
    wav.extend_from_slice(&22_u16.to_le_bytes()); // размер добавки
    wav.extend_from_slice(&16_u16.to_le_bytes()); // валидные биты
    wav.extend_from_slice(&0x7_u32.to_le_bytes()); // маска каналов
    wav.extend_from_slice(&PCM_GUID);

    // Блок `data`: пустой.
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&0_u32.to_le_bytes());

    let size = u32::try_from(wav.len() - 8).expect("размер WAV помещается в u32");
    wav[4..8].copy_from_slice(&size.to_le_bytes());
    std::fs::write(path, wav).expect("битый WAV записан");
}

/// Записать WAV 44,1 кГц с импульсом в последнем кадре.
///
/// Остаток 255 кадров (по модулю 256) — дефектный для ресемплера: до
/// правки `flush()` конец сигнала терялся, и на выходе была тишина.
fn write_wav_with_last_impulse(path: &Path, frames: usize) {
    /// Байт в одном кадре: два канала по 16 бит.
    const FRAME_BYTES: usize = 4;

    let mut samples: Vec<u8> = Vec::with_capacity(frames * FRAME_BYTES);
    for frame in 0..frames {
        // Импульс — в последнем кадре, остальное — тишина.
        let value: i16 = if frame + 1 == frames { i16::MAX } else { 0 };
        samples.extend_from_slice(&value.to_le_bytes());
        samples.extend_from_slice(&value.to_le_bytes());
    }
    let data_len = u32::try_from(samples.len()).expect("размер данных помещается в u32");

    let mut wav: Vec<u8> = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes()); // размер блока `fmt `
    wav.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&2_u16.to_le_bytes()); // каналы
    wav.extend_from_slice(&44_100_u32.to_le_bytes()); // частота
    wav.extend_from_slice(&(44_100_u32 * FRAME_BYTES as u32).to_le_bytes()); // байт в секунду
    wav.extend_from_slice(&(FRAME_BYTES as u16).to_le_bytes()); // блок выравнивания
    wav.extend_from_slice(&16_u16.to_le_bytes()); // бит на сэмпл
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(&samples);
    std::fs::write(path, wav).expect("WAV записан");
}

fn decode_all(decoder: &mut SymphoniaDecoder) -> Vec<f32> {
    let mut out = Vec::new();
    while let Some(block) = decoder.decode_next().expect("декодер не ошибся") {
        out.extend_from_slice(&block);
    }
    out
}

#[test]
fn track_without_channels_is_rejected() {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("broken-no-channels.wav");
    write_wav_without_channels(&path);

    // Файл без каналов — ошибка, а не паника (AGENTS.md, §7).
    let opened = std::panic::catch_unwind(|| SymphoniaDecoder::open(&path, 44_100));
    assert!(opened.is_ok(), "декодер упал на файле без каналов");
    let error = opened
        .expect("декодер не упал")
        .expect_err("файл без каналов должен быть отклонён");
    // Отклоняет именно проверка числа каналов в `SymphoniaDecoder::open`:
    // она стоит до создания кодека, а не после.
    assert!(
        matches!(&error, AudioError::UnsupportedFormat(message) if message.contains("каналов")),
        "ожидалась ошибка «в файле нет каналов», получено {error:?}"
    );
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

#[test]
fn decoding_with_resampling_keeps_expected_frames() {
    // Файл 44,1 кГц, устройство 48 кГц: ресемплер включается. Число кадров
    // файла кратно 256, поэтому хвоста у ресемплера не остаётся и `flush()`
    // обязан отработать без ошибки.
    let mut decoder =
        SymphoniaDecoder::open(&fixture("aac-tone.aac"), 48_000).expect("файл открыт");
    let samples = decode_all(&mut decoder);
    let frames = samples.len() / 2;
    let expected = (134_144_f64 * 48_000.0 / 44_100.0).round() as usize;
    assert!(
        frames.abs_diff(expected) <= 2,
        "кадров {frames}, ожидалось {expected}"
    );
}

#[test]
fn decoding_wav_with_resampling_keeps_expected_frames() {
    // Контроль к предыдущему тесту: WAV, у которого хвост у ресемплера есть.
    let mut decoder =
        SymphoniaDecoder::open(&fixture("tone_44100_stereo.wav"), 48_000).expect("файл открыт");
    let samples = decode_all(&mut decoder);
    let frames = samples.len() / 2;
    let expected = 144_000;
    assert!(
        frames.abs_diff(expected) <= 2,
        "кадров {frames}, ожидалось {expected}"
    );
}

#[test]
fn decoding_keeps_the_last_frame_with_resampling() {
    // Файл 44,1 кГц из 255 кадров (остаток 255 по модулю 256 — дефектный
    // для ресемплера), устройство 48 кГц. Импульс в последнем кадре должен
    // остаться в выходе: до правки `flush()` конец сигнала терялся.
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("impulse-last-frame.wav");
    write_wav_with_last_impulse(&path, 255);

    let mut decoder = SymphoniaDecoder::open(&path, 48_000).expect("файл открыт");
    let samples = decode_all(&mut decoder);
    let frames = samples.len() / 2;
    let expected = (255_f64 * 48_000.0 / 44_100.0).round() as usize;
    assert_eq!(frames, expected, "кадров {frames}, ожидалось {expected}");
    let peak = samples
        .iter()
        .fold(0.0_f32, |peak, value| peak.max(value.abs()));
    assert!(peak > 0.1, "импульс последнего кадра потерян: пик {peak}");
}
