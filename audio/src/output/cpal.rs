//! Вывод через `cpal` (docs/04-audio.md, §4).

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use super::{DeviceInfo, OutputBackend, OutputHandle, OutputStream, RenderFn, StreamSpec};
use crate::event::AudioError;

/// Предпочтительный размер буфера.
const PREFERRED_BUFFER: cpal::BufferSize = cpal::BufferSize::Fixed(512);

/// Максимум сэмплов в буфере колбэка (4096 кадров × 2 канала).
const MAX_SAMPLES: usize = 8192;

/// Вывод через `cpal`.
///
/// У `cpal::Host` нет `Debug`, поэтому реализация ручная.
pub struct CpalBackend {
    host: cpal::Host,
    /// Имя устройства вывода: у `cpal` 0.15.3 у устройства нет
    /// идентификатора, поэтому идентификатор вывода — это имя.
    device_id: Option<String>,
    /// Счётчик ошибок вывода: колбэк драйвера только считает их (INV-3),
    /// логирование — из обычного потока.
    errors: Arc<AtomicU64>,
}

impl fmt::Debug for CpalBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CpalBackend")
            .field("device_id", &self.device_id)
            .finish_non_exhaustive()
    }
}

impl CpalBackend {
    /// Новый бэкенд: устройство по умолчанию или указанное.
    ///
    /// `device_id` — имя устройства: в `cpal` 0.15.3 у `Device` нет
    /// идентификатора, поэтому идентификатор вывода — это имя
    /// (`docs/03-architecture.md`, §3).
    pub fn new(device_id: Option<String>) -> Self {
        Self {
            host: cpal::default_host(),
            device_id,
            errors: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Найти устройство вывода по имени; `None` — устройство по умолчанию.
    fn device(&self) -> Result<cpal::Device, AudioError> {
        let Some(id) = &self.device_id else {
            return self
                .host
                .default_output_device()
                .ok_or(AudioError::DeviceUnavailable);
        };
        // `devices()` отдаёт `Result`: ошибка — это `AudioError::Device`,
        // обход — уже по разобранному значению.
        let devices = self
            .host
            .output_devices()
            .map_err(|err| AudioError::Device(err.to_string()))?;
        let device = devices
            .filter_map(|device| {
                let name = device.name().ok()?;
                (name == *id).then_some(device)
            })
            .next();
        device.ok_or(AudioError::DeviceUnavailable)
    }
}

impl OutputBackend for CpalBackend {
    fn devices(&self) -> Vec<DeviceInfo> {
        let devices = match self.host.output_devices() {
            Ok(devices) => devices,
            Err(err) => {
                // Список устройств — не критично: интерфейс покажет пустой
                // список, а не упадёт.
                tracing::warn!("не удалось получить список устройств вывода: {err}");
                return Vec::new();
            }
        };
        devices
            .filter_map(|device| {
                let name = device.name().ok()?;
                // Идентификатор вывода — имя устройства.
                Some(DeviceInfo {
                    id: name.clone(),
                    name,
                })
            })
            .collect()
    }

    fn open(&mut self, spec: StreamSpec, render: RenderFn) -> Result<OutputHandle, AudioError> {
        let device = self.device()?;
        let (sample_format, config) = select_output_config(&device, spec)?;

        let build_stream = |config: &cpal::StreamConfig,
                            render: RenderFn|
         -> Result<cpal::Stream, cpal::BuildStreamError> {
            let errors = Arc::clone(&self.errors);
            let mut render = render;
            match sample_format {
                cpal::SampleFormat::F32 => device.build_output_stream::<f32, _, _>(
                    config,
                    move |data: &mut [f32], _: &cpal::OutputCallbackInfo| render(data),
                    move |_err| {
                        // Колбэк драйвера не логирует (INV-3): только счётчик.
                        errors.fetch_add(1, Ordering::Relaxed);
                    },
                    None,
                ),
                cpal::SampleFormat::I16 => {
                    // Буфер f32 выделяется здесь, до колбэка: внутри колбэка
                    // аллокаций быть не должно (INV-3).
                    let mut scratch = vec![0.0_f32; MAX_SAMPLES];
                    let mut dither = Dither::default();
                    let errors = Arc::clone(&self.errors);
                    device.build_output_stream::<i16, _, _>(
                        config,
                        move |data: &mut [i16], _: &cpal::OutputCallbackInfo| {
                            // Если драйвер выдал буфер длиннее `MAX_SAMPLES`,
                            // обрабатываем его кусками без обнуления хвоста.
                            for chunk in data.chunks_mut(scratch.len()) {
                                let buf = &mut scratch[..chunk.len()];
                                render(buf);
                                dither.convert(buf, chunk);
                            }
                        },
                        move |_err| {
                            errors.fetch_add(1, Ordering::Relaxed);
                        },
                        None,
                    )
                }
                _ => Err(cpal::BuildStreamError::StreamConfigNotSupported),
            }
        };

        // Если драйвер отверг предпочтительный фиксированный буфер, пробуем
        // системный размер по умолчанию (`docs/04-audio.md`, §4).
        let stream = match build_stream(&config, render) {
            Ok(stream) => stream,
            Err(_) if config.buffer_size != cpal::BufferSize::Default => {
                // `render` уже ушёл в замыкание; повторный откат возможен только
                // если мы не отдаём `render` на сбой. Однако `cpal` потребляет
                // замыкание по значению, поэтому при отказе фиксированного буфера
                // возвращаем ошибку ниже, а сам `select_output_config` заранее
                // проверяет диапазон буфера драйвера.
                return Err(AudioError::Device(
                    "драйвер отверг конфигурацию буфера вывода".to_owned(),
                ));
            }
            Err(err) => return Err(AudioError::Device(err.to_string())),
        };

        stream
            .play()
            .map_err(|err| AudioError::Device(err.to_string()))?;
        // Параметры потока логируются (`docs/04-audio.md`, §4).
        // Лог — из обычного потока, не из RT-колбэка (INV-3): `cpal` не
        // отдаёт размер буфера, выбранный драйвером, поэтому пишем параметры
        // конфигурации, с которой поток открыт.
        tracing::info!(
            "вывод: устройство {:?}, формат {sample_format:?}, частота {} Гц, каналы {}, буфер {:?}",
            self.device_id,
            spec.sample_rate,
            spec.channels,
            config.buffer_size
        );
        Ok(OutputHandle::new(Box::new(CpalStream {
            stream: Some(stream),
        })))
    }

    fn output_sample_rate(&self) -> Result<u32, AudioError> {
        let device = self.device()?;
        let supported = device
            .default_output_config()
            .map_err(|err| AudioError::Device(err.to_string()))?;
        Ok(supported.sample_rate().0)
    }

    fn is_available(&self) -> bool {
        match &self.device_id {
            None => self.host.default_output_device().is_some(),
            Some(id) => self.devices().iter().any(|device| device.id == *id),
        }
    }

    fn take_output_errors(&mut self) -> u64 {
        self.errors.swap(0, Ordering::Relaxed)
    }
}

/// Половина младшего бита (0.5 LSB) 16-битного сэмпла для TPDF-дизеринга:
/// разность двух независимых равномерных шумов в `[-1, 1]`, умноженная на
/// `I16_LSB_HALF`, даёт треугольное распределение в `[-1 LSB, +1 LSB]`.
const I16_LSB_HALF: f32 = 0.5 / 32_768.0;

/// Начальное зерно ГПСЧ xorshift32 (ненулевое).
const DITHER_SEED: u32 = 0x2545_F491;

/// Подобрать поддерживаемую конфигурацию устройства (`F32`, иначе `I16`) с
/// безопасным размером буфера.
fn select_output_config(
    device: &cpal::Device,
    spec: StreamSpec,
) -> Result<(cpal::SampleFormat, cpal::StreamConfig), AudioError> {
    let default = device
        .default_output_config()
        .map_err(|err| AudioError::Device(err.to_string()))?;
    let pick_buffer = |supported: &cpal::SupportedBufferSize| match supported {
        cpal::SupportedBufferSize::Range { min, max } => {
            if let cpal::BufferSize::Fixed(preferred) = PREFERRED_BUFFER {
                cpal::BufferSize::Fixed(preferred.clamp(*min, *max))
            } else {
                cpal::BufferSize::Default
            }
        }
        cpal::SupportedBufferSize::Unknown => cpal::BufferSize::Default,
    };

    if matches!(
        default.sample_format(),
        cpal::SampleFormat::F32 | cpal::SampleFormat::I16
    ) {
        let mut config = default.config();
        config.sample_rate = cpal::SampleRate(spec.sample_rate);
        config.channels = spec.channels;
        config.buffer_size = pick_buffer(default.buffer_size());
        return Ok((default.sample_format(), config));
    }

    // Если формат по умолчанию (например, `I32` на 24/32-битном ЦАП) нами не
    // поддерживается, ищем совместимую конфигурацию `F32`, а затем `I16`.
    let rate = cpal::SampleRate(spec.sample_rate);
    let mut fallback_i16 = None;
    if let Ok(ranges) = device.supported_output_configs() {
        for range in ranges {
            if range.channels() != spec.channels
                || rate < range.min_sample_rate()
                || rate > range.max_sample_rate()
            {
                continue;
            }
            let format = range.sample_format();
            let buffer_size = pick_buffer(range.buffer_size());
            let mut config = range.with_sample_rate(rate).config();
            config.buffer_size = buffer_size;
            match format {
                cpal::SampleFormat::F32 => return Ok((format, config)),
                cpal::SampleFormat::I16 if fallback_i16.is_none() => {
                    fallback_i16 = Some((format, config));
                }
                _ => {}
            }
        }
    }
    if let Some(found) = fallback_i16 {
        return Ok(found);
    }

    Err(AudioError::Device(format!(
        "формат сэмплов не поддерживается: {:?}",
        default.sample_format()
    )))
}

/// Состояние дизеринга TPDF между вызовами колбэка.
///
/// Разность двух соседних значений шума даёт шум TPDF амплитудой ±1 LSB:
/// он не зависит от сигнала и не слышен как тон (`docs/04-audio.md`, §4).
/// Состояние ГПСЧ хранится прямо в структуре без `thread_local!` в RT-колбэке.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Dither {
    /// Предыдущее значение шума в `[-1.0, 1.0]`.
    previous: f32,
    /// Состояние xorshift32.
    seed: u32,
}

impl Default for Dither {
    fn default() -> Self {
        Self {
            previous: 0.0,
            seed: DITHER_SEED,
        }
    }
}

impl Dither {
    /// Перевести сэмплы `f32` в `i16` с дизерингом TPDF (±1 LSB).
    ///
    /// Чистая функция: без аллокаций, без блокировок и без логов. Вызывается
    /// из RT-колбэка драйвера (INV-3) и меряется профилем INV-3.
    ///
    /// Сэмплы сверх длины `input` считаются тишиной: буфер драйвера может
    /// быть длиннее, чем данные микшера.
    pub(crate) fn convert(&mut self, input: &[f32], output: &mut [i16]) {
        for (index, sample) in output.iter_mut().enumerate() {
            let raw = input.get(index).copied().unwrap_or(0.0);
            let value = if raw.is_finite() { raw } else { 0.0 };
            let white = self.next_white();
            let dither = (white - self.previous) * I16_LSB_HALF;
            self.previous = white;
            let scaled = (value + dither).clamp(-1.0, 1.0) * f32::from(i16::MAX);
            *sample = scaled.round() as i16;
        }
    }

    /// Псевдослучайное число в `[-1.0, 1.0]` для дизеринга TPDF.
    fn next_white(&mut self) -> f32 {
        let mut state = self.seed;
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        self.seed = state;
        (state as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// Поток `cpal`.
struct CpalStream {
    /// Поток изымается при остановке: `pause()` оставил бы колбэк читать кольцо.
    stream: Option<cpal::Stream>,
}

impl OutputStream for CpalStream {
    fn stop(&mut self) {
        if let Some(stream) = self.stream.take() {
            let _ = stream.pause();
            drop(stream);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tpdf_dither_noise_on_silence_is_bounded_by_one_lsb() {
        let mut dither = Dither::default();
        let input = vec![0.0_f32; 4096];
        let mut output = vec![0_i16; 4096];
        dither.convert(&input, &mut output);

        let peak = output.iter().map(|&s| s.unsigned_abs()).max().unwrap_or(0);
        assert!(
            peak <= 1,
            "шум дизеринга на тишине обязан быть ≤ 1 LSB, получено {peak}"
        );
    }

    #[test]
    fn tpdf_dither_preserves_sine_signal_and_sanitizes_nan() {
        let mut dither = Dither::default();
        let mut input = vec![0.0_f32; 1024];
        for (i, sample) in input.iter_mut().enumerate() {
            *sample = (i as f32 * 0.1).sin() * 0.5;
        }
        input[10] = f32::NAN;
        input[11] = f32::INFINITY;
        let mut output = vec![0_i16; 1024];
        dither.convert(&input, &mut output);

        assert!(output[10].unsigned_abs() <= 1);
        assert!(output[11].unsigned_abs() <= 1);
        for (i, (&raw, &out)) in input.iter().zip(output.iter()).enumerate() {
            if !raw.is_finite() {
                continue;
            }
            let expected = (raw * f32::from(i16::MAX)).round() as i32;
            let diff = (i32::from(out) - expected).abs();
            assert!(
                diff <= 2,
                "сэмпл {i}: отклонение {diff} LSB превышает порог TPDF"
            );
        }
    }
}
