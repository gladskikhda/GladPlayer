//! Декодирование трека: реальный декодер `symphonia` и декодер тишины.

pub mod resample;

use std::fmt;
use std::fs::File;
use std::path::Path;
use std::time::Duration;

use symphonia::core::audio::{AudioBufferRef, Signal};
use symphonia::core::codecs::{
    CODEC_TYPE_AAC, CODEC_TYPE_FLAC, CODEC_TYPE_MP3, CODEC_TYPE_NULL, CODEC_TYPE_PCM_S16LE,
    CODEC_TYPE_VORBIS, CodecParameters, CodecType, DecoderOptions,
};
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::event::AudioError;

/// Число каналов у декодера тишины: стерео.
const SILENCE_CHANNELS: usize = 2;

/// Кадров в одном блоке декодера тишины.
const SILENCE_BLOCK_FRAMES: usize = 4096;

/// Число каналов, которые декодер отдаёт движку.
const DECODER_CHANNELS: usize = 2;

/// Источник аудио для декодер-потока.
pub trait TrackDecoder: Send {
    /// Следующий блок сэмплов: перемеженные кадры — на кадр `channels`
    /// сэмплов подряд (левый, затем правый). Такая раскладка в кольце и в
    /// микшере (docs/04-audio.md, §1).
    ///
    /// Длина блока кратна числу каналов потока: неполный кадр в кольцо не
    /// пишется (docs/04-audio.md, §5).
    /// `None` — конец файла.
    fn decode_next(&mut self) -> Result<Option<Vec<f32>>, AudioError>;

    /// Оценка длительности, если известна.
    fn duration_hint(&self) -> Option<Duration>;

    /// Частота файла.
    fn sample_rate(&self) -> u32;

    /// Кодек — для бейджа в интерфейсе.
    fn codec(&self) -> &'static str;
}

/// Декодер тишины: тесты движка и самопроверка.
#[derive(Clone, Debug)]
pub struct SilenceDecoder {
    remaining: u64,
    sample_rate: u32,
    frames_per_block: usize,
}

impl SilenceDecoder {
    /// Тишина заданной длительности.
    pub fn new(duration: Duration, sample_rate: u32) -> Self {
        Self {
            remaining: (duration.as_secs_f64() * f64::from(sample_rate)) as u64,
            sample_rate,
            frames_per_block: SILENCE_BLOCK_FRAMES,
        }
    }
}

impl TrackDecoder for SilenceDecoder {
    fn decode_next(&mut self) -> Result<Option<Vec<f32>>, AudioError> {
        if self.remaining == 0 {
            return Ok(None);
        }
        let frames = self.frames_per_block.min(self.remaining as usize);
        self.remaining -= frames as u64;
        Ok(Some(vec![0.0_f32; frames * SILENCE_CHANNELS]))
    }

    fn duration_hint(&self) -> Option<Duration> {
        Some(Duration::from_secs_f64(
            self.remaining as f64 / f64::from(self.sample_rate),
        ))
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn codec(&self) -> &'static str {
        "SILENCE"
    }
}

/// Декодер файлов через `symphonia` (docs/04-audio.md, §2).
///
/// Файл читается кодовыми пакетами: размер блока задаёт кодек (MP3 — 1152
/// кадра, AAC — 1024, FLAC — 4096, WAV — по размеру блока данных). Проверка
/// флага «пора остановиться» делается на каждом блоке
/// (docs/04-audio.md, §2).
pub struct SymphoniaDecoder {
    /// Контейнер: из него берутся кодовые пакеты.
    format: Box<dyn symphonia::core::formats::FormatReader>,
    /// Кодек: из пакета получаются кадры.
    decoder: Box<dyn symphonia::core::codecs::Decoder>,
    /// Частота файла, Гц.
    sample_rate: u32,
    /// Число каналов источника.
    channels: usize,
    /// Имя кодека для бейджа в интерфейсе.
    codec: &'static str,
    /// Оценка длительности, если известна.
    duration: Option<Duration>,
    /// Ресемплер до частоты устройства; `None` — частоты совпадают.
    resampler: Option<resample::Resampler>,
    /// Хвост ресемплера уже отдан (конец потока файла).
    flushed: bool,
}

impl fmt::Debug for SymphoniaDecoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SymphoniaDecoder")
            .field("sample_rate", &self.sample_rate)
            .field("channels", &self.channels)
            .field("codec", &self.codec)
            .field("duration", &self.duration)
            .finish_non_exhaustive()
    }
}

impl SymphoniaDecoder {
    /// Открыть файл.
    ///
    /// `output_rate` — частота устройства вывода: по ней считается ресемплер
    /// (docs/04-audio.md, §4). Если частоты файла и устройства совпадают,
    /// ресемплер не создаётся; иначе трек играет с неверной скоростью.
    pub fn open(path: &Path, output_rate: u32) -> Result<Self, AudioError> {
        let file = File::open(path)
            .map_err(|err| AudioError::Open(format!("{}: {err}", path.display())))?;
        let stream = MediaSourceStream::new(Box::new(file), Default::default());

        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|value| value.to_str()) {
            hint.with_extension(extension);
        }

        // Gapless включён: демакер MP3 сам проставляет в пакетах `trim_start`
        // и `trim_end` по LAME-заголовку (docs/04-audio.md, §2).
        let options = FormatOptions {
            enable_gapless: true,
            ..FormatOptions::default()
        };

        let probed = symphonia::default::get_probe()
            .format(&hint, stream, &options, &MetadataOptions::default())
            .map_err(|err| AudioError::UnsupportedFormat(err.to_string()))?;

        let format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|track| track.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or_else(|| AudioError::UnsupportedFormat("нет звуковой дорожки".to_owned()))?;

        let codec_params = track.codec_params.clone();
        let sample_rate = codec_params
            .sample_rate
            .ok_or_else(|| AudioError::UnsupportedFormat("неизвестна частота файла".to_owned()))?;
        // Число каналов: ноль — битый файл. Для WAV с `WAVE_FORMAT_EXTENSIBLE`
        // и `n_channels = 0` демакер отдаёт `Channels(0)`: маска каналов из
        // заголовка обнуляется (`fix_channel_mask`,
        // `symphonia-format-riff-0.5.5/src/common.rs:75`), а `count()` — это
        // `count_ones()`. Декодировать нечего, и список плоскостей потом
        // окажется пустым — файл отклоняем здесь, до создания кодека
        // (AGENTS.md, §7: никаких паник в пути обработки файла).
        let channels = codec_params
            .channels
            .map_or(DECODER_CHANNELS, |value| value.count());
        if channels == 0 {
            return Err(AudioError::UnsupportedFormat(
                "в файле нет каналов".to_owned(),
            ));
        }
        let codec = codec_name(codec_params.codec);

        // Нативный gapless: демакер прочитал LAME-заголовок и проставил в
        // параметры кодека задержку и padding (docs/04-audio.md, §2).
        let gapless = codec_params.delay.is_some() || codec_params.padding.is_some();

        let decoder = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .map_err(|err| AudioError::Decode(err.to_string()))?;

        // Длительность: из числа кадров и шкалы времени файла
        // (docs/04-audio.md, §2).
        let duration = track_duration(&codec_params);

        // Ресемплер до частоты устройства (docs/04-audio.md, §3): при
        // совпадении частот он не нужен.
        let resampler = resample::Resampler::new(sample_rate, output_rate, DECODER_CHANNELS)?;

        tracing::info!(
            "файл {path:?} открыт: {codec}, {sample_rate} Гц → {output_rate} Гц, нативный gapless: {gapless}"
        );

        Ok(Self {
            format,
            decoder,
            sample_rate,
            channels,
            codec,
            duration,
            resampler,
            flushed: false,
        })
    }
}

impl TrackDecoder for SymphoniaDecoder {
    fn decode_next(&mut self) -> Result<Option<Vec<f32>>, AudioError> {
        let packet = match self.format.next_packet() {
            Ok(packet) => packet,
            Err(symphonia::core::errors::Error::IoError(err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                // Конец файла: хвост ресемплера — отдельным блоком, потом
                // конец потока.
                if !self.flushed {
                    self.flushed = true;
                    let tail = match self.resampler.as_mut() {
                        Some(resampler) => resampler.flush()?,
                        None => Vec::new(),
                    };
                    if !tail.is_empty() {
                        return Ok(Some(tail));
                    }
                }
                return Ok(None);
            }
            Err(err) => return Err(AudioError::Decode(err.to_string())),
        };

        let decoded = self
            .decoder
            .decode(&packet)
            .map_err(|err| AudioError::Decode(err.to_string()))?;

        // Промежуточное представление: кадры по каналам. Наружу декодер
        // отдаёт перемеженные кадры (docs/04-audio.md, §1) — см. ниже.
        let mut planes = to_planes(&decoded);

        // Источник с числом каналов больше двух (5.1) не поддерживается:
        // берутся первые два канала, многоканальность — M5
        // (docs/04-audio.md, §2).
        planes.truncate(DECODER_CHANNELS.min(self.channels));

        // Моно дублируется в стерео: микшер работает только со стерео.
        // После `truncate` плоскостей не больше двух, так что ветка «нет
        // каналов» — единственный отказ: пустой буфер декодера.
        let (left, right) = match planes.len() {
            1 => (&planes[0], &planes[0]),
            2 => (&planes[0], &planes[1]),
            _ => {
                return Err(AudioError::UnsupportedFormat(
                    "в файле нет каналов".to_owned(),
                ));
            }
        };

        // Gapless: обрезку делает сам кодек. `symphonia` передаёт в пакете
        // `trim_start` (кадры задержки кодировщика) и `trim_end` (кадры
        // padding), а декодер MP3 срезает их по буферу
        // (`symphonia-bundle-mp3-0.5.5/src/decoder.rs:107`). Повторная
        // обрезка в приложении съела бы ещё около 6 мс реального сигнала.

        // Кольцо ждёт перемеженные кадры: на кадр — `channels` сэмплов подряд
        // (левый, затем правый), так их читает микшер
        // (docs/04-audio.md, §1).
        let frames = left.len();
        let mut output = Vec::with_capacity(frames * DECODER_CHANNELS);
        for (first, second) in left.iter().zip(right.iter()) {
            output.push(*first);
            output.push(*second);
        }

        // Ресемплинг — после gapless-обрезки, до кольца: обрезка считается
        // в кадрах файла, а ресемплер — в кадрах устройства
        // (docs/04-audio.md, §2 и §3).
        if let Some(resampler) = self.resampler.as_mut() {
            output = resampler.process(&output)?;
        }

        Ok(Some(output))
    }

    fn duration_hint(&self) -> Option<Duration> {
        self.duration
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn codec(&self) -> &'static str {
        self.codec
    }
}

/// Разобрать декодированный блок в планарные кадры `f32`.
///
/// Любой формат приводится к `f32`: `make_equivalent` создаёт буфер нужного
/// типа, `convert` переносит в него кадры.
fn to_planes(decoded: &AudioBufferRef<'_>) -> Vec<Vec<f32>> {
    let mut buffer = decoded.make_equivalent::<f32>();
    decoded.convert(&mut buffer);
    let channels = buffer.spec().channels.count();
    (0..channels)
        .map(|channel| buffer.chan(channel).to_vec())
        .collect()
}

/// Имя кодека для бейджа в интерфейсе.
///
/// В `symphonia` 0.5.5 `CodecType` — не перечисление, а новтип над `u32`,
/// поэтому кодек определяется сравнением с константами `CODEC_TYPE_*`.
fn codec_name(codec: CodecType) -> &'static str {
    if codec == CODEC_TYPE_MP3 {
        "MP3"
    } else if codec == CODEC_TYPE_FLAC {
        "FLAC"
    } else if codec == CODEC_TYPE_VORBIS {
        "OGG"
    } else if codec == CODEC_TYPE_AAC {
        "AAC"
    } else if codec == CODEC_TYPE_PCM_S16LE {
        // PCM в контейнере WAV: для бейджа этого достаточно.
        "WAV"
    } else {
        "PCM"
    }
}

/// Длительность трека: из числа кадров и шкалы времени файла
/// (docs/04-audio.md, §2).
///
/// У параметров кодека в `symphonia` 0.5.5 нет битрейта, поэтому оценки «по
/// битрейту из контейнера» не существует: длительность либо известна, либо
/// неизвестна.
///
/// Оговорка: у AAC `n_frames` — это оценка по битрейту, которую `symphonia`
/// считает по заголовку ADTS
/// (`symphonia-codec-aac-0.5.5/src/adts.rs:148`), а не точное число кадров:
/// на CBR-файлах расхождение ≈ 7 % (худший измеренный случай — 9,8 % на
/// `aac-tone-short.aac`), на VBR может быть больше. У WAV, MP3, FLAC и OGG
/// `n_frames` — точное число кадров, но только при включённом gapless (как в
/// коде декодера): без него MP3 и OGG дают до +30 мс.
fn track_duration(params: &CodecParameters) -> Option<Duration> {
    let frames = params.n_frames?;
    let base = params.time_base?;
    Some(base.calc_time(frames).into())
}
