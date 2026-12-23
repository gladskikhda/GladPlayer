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
use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo, SeekedTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::{Time, TimeBase};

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

    /// Перемотать на позицию: позиция — от начала файла.
    ///
    /// Ошибка — если перемотка не удалась (формат не умеет перематывать или
    /// файл недоступен).
    fn seek(&mut self, position: Duration) -> Result<(), AudioError>;
}

/// Декодер тишины: тесты движка и самопроверка.
#[derive(Clone, Debug)]
pub struct SilenceDecoder {
    /// Всего кадров тишины: по этому числу считается позиция при перемотке.
    total: u64,
    /// Сколько кадров осталось отдать.
    remaining: u64,
    sample_rate: u32,
    frames_per_block: usize,
}

impl SilenceDecoder {
    /// Тишина заданной длительности.
    ///
    /// Нулевая частота зажимается до `1 Гц`, чтобы `duration_hint` и `seek`
    /// не делили на ноль.
    pub fn new(duration: Duration, sample_rate: u32) -> Self {
        let sample_rate = sample_rate.max(1);
        let total = (duration.as_secs_f64() * f64::from(sample_rate)) as u64;
        Self {
            total,
            remaining: total,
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
        // Полная длительность тишины, а не остаток: `Event::Loaded` должен
        // показывать длину трека, а не то, сколько ещё не отдано. После
        // перемотки или смены устройства остаток меняется, а длительность
        // трека — нет.
        Some(Duration::from_secs_f64(
            self.total as f64 / f64::from(self.sample_rate),
        ))
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn codec(&self) -> &'static str {
        "SILENCE"
    }

    fn seek(&mut self, position: Duration) -> Result<(), AudioError> {
        // Позиция считается от начала тишины: всего кадров — `total`,
        // осталось отдать — `remaining`. Отсчёт ведётся от `total`, а не от
        // `remaining`: к моменту перемотки часть тишины уже отдана, и
        // считать от остатка значило бы отматывать позицию назад.
        let rate = f64::from(self.sample_rate);
        let total = self.total as f64 / rate;
        let target = position.as_secs_f64().min(total);
        let left = ((total - target) * rate).round() as u64;
        self.remaining = left;
        Ok(())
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
    /// Номер дорожки в контейнере: по нему `seek` указывает, какую дорожку
    /// перематывать (`docs/04-audio.md`, §2).
    track_id: u32,
    /// Шкала времени дорожки: по ней фактическая точка перемотки переводится
    /// в секунды.
    time_base: Option<TimeBase>,
    /// Сколько кадров файла отбросить после перемотки: контейнер встаёт на
    /// границу пакета, а точная позиция — внутри пакета
    /// (`docs/04-audio.md`, §2).
    skip_frames: u64,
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
            .field("track_id", &self.track_id)
            .finish_non_exhaustive()
    }
}

/// Опции декодирования: правила воспроизведения из настроек
/// (docs/06-persistence.md, §3, M5-R9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodeOptions {
    /// Gapless-обрезка по LAME-заголовку (`docs/04-audio.md`, §2).
    pub gapless: bool,
    /// Быстрый FFT-ресемплер вместо качественного sinc (`docs/04-audio.md`, §3).
    pub resampler_fast: bool,
}

impl Default for DecodeOptions {
    /// По умолчанию gapless включён (docs/04-audio.md, §2), ресемплер
    /// качественный (ADR-0017).
    fn default() -> Self {
        Self {
            gapless: true,
            resampler_fast: false,
        }
    }
}

impl SymphoniaDecoder {
    /// Открыть файл с настройками по умолчанию: gapless включён, ресемплер
    /// качественный.
    pub fn open(path: &Path, output_rate: u32) -> Result<Self, AudioError> {
        Self::open_with(path, output_rate, DecodeOptions::default())
    }

    /// Открыть файл.
    ///
    /// `output_rate` — частота устройства вывода: по ней считается ресемплер
    /// (docs/04-audio.md, §4). Если частоты файла и устройства совпадают,
    /// ресемплер не создаётся; иначе трек играет с неверной скоростью.
    /// Правила воспроизведения — `options` (M5-R9).
    pub fn open_with(
        path: &Path,
        output_rate: u32,
        options: DecodeOptions,
    ) -> Result<Self, AudioError> {
        let file = File::open(path)
            .map_err(|err| AudioError::Open(format!("{}: {err}", path.display())))?;
        let stream = MediaSourceStream::new(Box::new(file), Default::default());

        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|value| value.to_str()) {
            hint.with_extension(extension);
        }

        // Gapless: демакер MP3 сам проставляет в пакетах `trim_start`
        // и `trim_end` по LAME-заголовку (docs/04-audio.md, §2).
        // Правило — из настроек воспроизведения (M5-R9).
        let format_options = FormatOptions {
            enable_gapless: options.gapless,
            ..FormatOptions::default()
        };

        let probed = symphonia::default::get_probe()
            .format(&hint, stream, &format_options, &MetadataOptions::default())
            .map_err(|err| AudioError::UnsupportedFormat(err.to_string()))?;

        let format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|track| track.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or_else(|| AudioError::UnsupportedFormat("нет звуковой дорожки".to_owned()))?;

        let codec_params = track.codec_params.clone();
        let track_id = track.id;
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
        // Шкала времени дорожки: по ней фактическая точка перемотки
        // переводится в секунды (нужна для досылки, §2).
        let time_base = codec_params.time_base;

        // Ресемплер до частоты устройства (docs/04-audio.md, §3): при
        // совпадении частот он не нужен. Режим — из настроек воспроизведения.
        let resampler = resample::Resampler::new(
            sample_rate,
            output_rate,
            DECODER_CHANNELS,
            options.resampler_fast,
        )?;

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
            track_id,
            time_base,
            skip_frames: 0,
            resampler,
            flushed: false,
        })
    }
}

impl TrackDecoder for SymphoniaDecoder {
    fn decode_next(&mut self) -> Result<Option<Vec<f32>>, AudioError> {
        let decoded = loop {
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
                Err(symphonia::core::errors::Error::ResetRequired) => {
                    // Граница логического потока (например, склеенный OGG):
                    // сбрасываем декодер и продолжаем чтение.
                    self.decoder.reset();
                    continue;
                }
                Err(err) => return Err(AudioError::Decode(err.to_string())),
            };

            // Многодорожечные контейнеры (MP4/M4A с главами/обложками, MKV,
            // мультиплексированный OGG) содержат пакеты чужих дорожек —
            // пропускаем их, иначе декодер упадёт с ошибкой.
            if packet.track_id() != self.track_id {
                continue;
            }

            match self.decoder.decode(&packet) {
                Ok(decoded) => break decoded,
                Err(symphonia::core::errors::Error::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(err) => return Err(AudioError::Decode(err.to_string())),
            }
        };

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
        for (&first, &second) in left.iter().zip(right.iter()) {
            // Битые 32-битные float WAV могут содержать NaN/Inf: гасим их до
            // ресемплера и эквалайзера, чтобы не отравлять фильтры.
            output.push(if first.is_finite() { first } else { 0.0 });
            output.push(if second.is_finite() { second } else { 0.0 });
        }

        // Досылка до точной позиции: контейнер встаёт на границу пакета,
        // поэтому первые кадры новой позиции отбрасываются
        // (docs/04-audio.md, §2). Обрезка — в кадрах файла, до ресемплера.
        if self.skip_frames > 0 {
            let available = (output.len() / DECODER_CHANNELS) as u64;
            let drop = available.min(self.skip_frames) as usize;
            output.drain(..drop * DECODER_CHANNELS);
            self.skip_frames -= drop as u64;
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

    fn seek(&mut self, position: Duration) -> Result<(), AudioError> {
        // Цель зажимается по известной длительности трека: перемотка за конец
        // файла — это его конец, а не ошибка. Если длительность неизвестна,
        // цель остаётся как есть.
        let target = match self.duration {
            Some(duration) => position.min(duration),
            None => position,
        };
        // Перемотка контейнера: `FormatReader::seek` ждёт режим точности и
        // цель. `SeekTo::Time` — это время в единицах `symphonia`
        // (`Time`: целые секунды и доля секунды), а не `std::time::Duration`;
        // доля обязана лежать в `[0.0, 1.0)`, иначе `TimeBase::calc_timestamp`
        // падает с `assert!`.
        let time = Time::new(
            target.as_secs(),
            f64::from(target.subsec_nanos()) / 1_000_000_000.0,
        );
        let seek_to = SeekTo::Time {
            time,
            track_id: Some(self.track_id),
        };
        let seeked = self
            .format
            .seek(SeekMode::Accurate, seek_to)
            .map_err(|err| AudioError::Decode(format!("перемотка не удалась: {err}")))?;
        // Состояние кодека после перемотки недействительно: symphonia требует
        // сброса декодера после успешного seek.
        self.decoder.reset();
        // Ресемплер: в буфере фильтра осталось перекрытие аудио до-сек-а —
        // без сброса на выходе смешались бы кадры до и после перемотки.
        if let Some(resampler) = self.resampler.as_mut() {
            resampler.reset();
        }
        // Хвост ресемплера прошлой позиции больше не нужен.
        self.flushed = false;
        // Досылка: контейнер встаёт на границу пакета, а точная позиция —
        // внутри пакета. Досылка считается от зажатой цели: по исходной
        // позиции она была бы больше, чем есть кадров.
        self.skip_frames = self.skip_after_seek(target, seeked);
        Ok(())
    }
}

impl SymphoniaDecoder {
    /// Сколько кадров файла отбросить после перемотки.
    ///
    /// Контейнер перематывается на границу пакета: у WAV это 1152 кадра
    /// (`symphonia-format-riff-0.5.5/src/common.rs`: `PacketInfo` без
    /// блоков, `MAX_FRAMES_PER_PACKET`), у MP3 — кадр MPEG. «Обычно < 25 мс
    /// аудио» из нормы (`docs/04-audio.md`, §2) — это и есть размер пакета.
    /// Чтобы попасть в точную позицию, из первых блоков новой позиции
    /// отбрасывается разница между целью и фактической точкой перемотки.
    fn skip_after_seek(&self, position: Duration, seeked: SeekedTo) -> u64 {
        let Some(base) = self.time_base else {
            return 0;
        };
        // Фактическая точка перемотки — в единицах шкалы дорожки; в секунды
        // она переводится этой же шкалой.
        let landed = base.calc_time(seeked.actual_ts);
        let landed = landed.seconds as f64 + landed.frac;
        let delta = position.as_secs_f64() - landed;
        if delta <= 0.0 {
            return 0;
        }
        (delta * f64::from(self.sample_rate)).round() as u64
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
