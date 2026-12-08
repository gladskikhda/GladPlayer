//! Генерация тестовых файлов (спека M1, §13).
//!
//! WAV генерируется кодом. MP3, FLAC, OGG и AAC — закоммиченные эталоны в
//! `audio/tests/fixtures/binaries/`: кодировщиков на чистом Rust для них нет,
//! а происхождение файлов зафиксировано в README рядом с ними.
//!
//! Набор обязателен: отсутствующий файл — ошибка, а не пропуск теста
//! (AC M1-5).

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Ошибка генерации.
#[derive(Debug)]
pub struct FixtureError {
    /// Что не получилось.
    pub message: String,
}

impl std::fmt::Display for FixtureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for FixtureError {}

/// Частота сигнала в фикстурах.
const TONE: f64 = 1000.0;

/// WAV-фикстуры: имя, частота, каналы, бит на сэмпл, длительность в секундах.
///
/// Разрядность и длительность заданы здесь, а не разбираются из имени: разбор
/// имени файла давал неверный битрейт (F-44).
pub const WAV_FIXTURES: &[(&str, u32, u16, u16, f64)] = &[
    ("tone_44100_stereo.wav", 44_100, 2, 16, 3.0),
    ("tone_44100_mono.wav", 44_100, 1, 16, 2.0),
    ("tone_48000_stereo24.wav", 48_000, 2, 24, 1.5),
    ("tone_48000_mono16.wav", 48_000, 1, 16, 2.5),
    ("tone_22050_stereo.wav", 22_050, 2, 16, 4.0),
];

/// Эталоны из репозитория: MP3, FLAC, OGG и AAC.
///
/// Файлы лежат в `audio/tests/fixtures/binaries/`, команды их сборки — в
/// `audio/tests/fixtures/README.md`.
pub const REFERENCE_FIXTURES: &[&str] = &[
    "tone_44100_stereo_128.mp3",
    "tone_44100_stereo_192.mp3",
    "tone_44100_stereo_320.mp3",
    "tone_44100_mono_128.mp3",
    "tone_48000_stereo_128.mp3",
    "tone_44100_stereo.flac",
    "tone_44100_mono.flac",
    "tone_48000_stereo24.flac",
    "tone_44100_stereo_250.flac",
    "tone_48000_mono.flac",
    "tone_44100_stereo.ogg",
    "tone_44100_mono.ogg",
    "tone_48000_stereo.ogg",
    "aac-tone.aac",
    "aac-tone-short.aac",
];

/// Сгенерировать набор фикстур в каталог `dir`.
///
/// `references` — каталог с закоммиченными эталонами
/// (`audio/tests/fixtures/binaries`). Отсутствующий эталон — ошибка: набор
/// обязателен, иначе критерий «тест проходит на всех 20 фикстурах» не может
/// провалиться (AC M1-5).
pub fn generate(dir: &Path, references: &Path) -> Result<Vec<PathBuf>, FixtureError> {
    std::fs::create_dir_all(dir).map_err(|err| FixtureError {
        message: format!("не удалось создать {}: {err}", dir.display()),
    })?;

    let mut files = Vec::new();
    for (name, sample_rate, channels, bits, seconds) in WAV_FIXTURES {
        files.push(wav(dir, name, *sample_rate, *channels, *bits, *seconds)?);
    }
    for name in REFERENCE_FIXTURES {
        let source = references.join(name);
        if !source.exists() {
            return Err(FixtureError {
                message: format!("нет эталона фикстуры: {}", source.display()),
            });
        }
        let target = dir.join(name);
        std::fs::copy(&source, &target).map_err(|err| FixtureError {
            message: format!("не удалось скопировать {}: {err}", source.display()),
        })?;
        files.push(target);
    }
    Ok(files)
}

/// Синусоида длиной `seconds`.
fn sine(sample_rate: u32, channels: u16, seconds: f64) -> Vec<i16> {
    let frames = (sample_rate as f64 * seconds) as usize;
    let mut samples = Vec::with_capacity(frames * usize::from(channels));
    for frame in 0..frames {
        let value = (2.0 * std::f64::consts::PI * TONE * frame as f64 / sample_rate as f64).sin();
        let sample = (value * 0.5 * i16::MAX as f64) as i16;
        for _ in 0..channels {
            samples.push(sample);
        }
    }
    samples
}

/// WAV указанной разрядности: 16 или 24 бита.
fn wav(
    dir: &Path,
    name: &str,
    sample_rate: u32,
    channels: u16,
    bits: u16,
    seconds: f64,
) -> Result<PathBuf, FixtureError> {
    if bits != 16 && bits != 24 {
        return Err(FixtureError {
            message: format!("неподдерживаемая разрядность WAV: {bits}"),
        });
    }
    let samples = sine(sample_rate, channels, seconds);
    let mut data = Vec::with_capacity(samples.len() * usize::from(bits / 8));
    for sample in &samples {
        if bits == 16 {
            data.extend_from_slice(&sample.to_le_bytes());
        } else {
            let value = *sample as i32;
            data.extend_from_slice(&value.to_le_bytes()[..3]);
        }
    }
    write_wav(&dir.join(name), sample_rate, channels, bits, &data)
}

/// Записать WAV в формате PCM.
fn write_wav(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    bits: u16,
    data: &[u8],
) -> Result<PathBuf, FixtureError> {
    let byte_rate = sample_rate * u32::from(channels) * u32::from(bits) / 8;
    let mut file = File::create(path).map_err(|err| FixtureError {
        message: format!("не удалось создать {}: {err}", path.display()),
    })?;
    file.write_all(b"RIFF").map_err(io_error)?;
    file.write_all(&(36 + data.len() as u32).to_le_bytes())
        .map_err(io_error)?;
    file.write_all(b"WAVEfmt ").map_err(io_error)?;
    file.write_all(&(16_u32).to_le_bytes()).map_err(io_error)?;
    file.write_all(&(1_u16).to_le_bytes()).map_err(io_error)?;
    file.write_all(&channels.to_le_bytes()).map_err(io_error)?;
    file.write_all(&sample_rate.to_le_bytes())
        .map_err(io_error)?;
    file.write_all(&byte_rate.to_le_bytes()).map_err(io_error)?;
    file.write_all(&(channels * bits / 8).to_le_bytes())
        .map_err(io_error)?;
    file.write_all(&bits.to_le_bytes()).map_err(io_error)?;
    file.write_all(b"data").map_err(io_error)?;
    file.write_all(&(data.len() as u32).to_le_bytes())
        .map_err(io_error)?;
    file.write_all(data).map_err(io_error)?;
    Ok(path.to_path_buf())
}

/// Ошибка записи.
fn io_error(err: std::io::Error) -> FixtureError {
    FixtureError {
        message: format!("ошибка записи: {err}"),
    }
}
