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

    fn open(&mut self, spec: StreamSpec, mut render: RenderFn) -> Result<OutputHandle, AudioError> {
        let device = self.device()?;
        let supported = device
            .default_output_config()
            .map_err(|err| AudioError::Device(err.to_string()))?;
        let sample_format = supported.sample_format();
        let mut config = supported.config();
        // Частота потока — частота устройства (`docs/04-audio.md`, §4): её
        // прислал `output_sample_rate`.
        config.sample_rate = cpal::SampleRate(spec.sample_rate);
        // Приложение пишет моно или стерео: устройство с числом каналов больше
        // двух открывается в стерео, сведение в физическую раскладку выполняет
        // драйвер (ITU-R BS.775, docs/04-audio.md §4).
        config.channels = spec.channels;
        config.buffer_size = PREFERRED_BUFFER;

        let errors = Arc::clone(&self.errors);
        let stream = match sample_format {
            cpal::SampleFormat::F32 => device.build_output_stream::<f32, _, _>(
                &config,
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
                    &config,
                    move |data: &mut [i16], _: &cpal::OutputCallbackInfo| {
                        let need = data.len().min(scratch.len());
                        render(&mut scratch[..need]);
                        dither.convert(&scratch[..need], &mut data[..need]);
                        // Хвост буфера драйвера — тишина.
                        for sample in &mut data[need..] {
                            *sample = 0;
                        }
                    },
                    move |_err| {
                        errors.fetch_add(1, Ordering::Relaxed);
                    },
                    None,
                )
            }
            other => {
                // Остальные форматы в M1 не поддерживаются: понятная ошибка
                // вместо паники в рабочем пути.
                return Err(AudioError::Device(format!(
                    "формат сэмплов не поддерживается: {other:?}"
                )));
            }
        }
        .map_err(|err| AudioError::Device(err.to_string()))?;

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

/// Состояние дизеринга TPDF между вызовами колбэка.
///
/// Разность двух соседних значений шума даёт шум TPDF: он не зависит от
/// сигнала и не слышен как тон (`docs/04-audio.md`, §4).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Dither {
    /// Предыдущее значение шума.
    previous: f32,
}

impl Dither {
    /// Перевести сэмплы `f32` в `i16` с дизерингом TPDF.
    ///
    /// Чистая функция: без аллокаций, без блокировок и без логов. Вызывается
    /// из RT-колбэка драйвера (INV-3) и меряется профилем INV-3.
    ///
    /// Сэмплы сверх длины `input` считаются тишиной: буфер драйвера может
    /// быть длиннее, чем данные микшера.
    pub(crate) fn convert(&mut self, input: &[f32], output: &mut [i16]) {
        for (index, sample) in output.iter_mut().enumerate() {
            let value = input.get(index).copied().unwrap_or(0.0);
            let white = pseudo_random();
            let dithered = value + (white - self.previous);
            self.previous = white;
            *sample = (dithered.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        }
    }
}

/// Псевдослучайное число в -1.0..=1.0 для дизеринга TPDF.
fn pseudo_random() -> f32 {
    use std::cell::Cell;
    thread_local! {
        static SEED: Cell<u32> = const { Cell::new(0x2545_F491) };
    }
    SEED.with(|seed| {
        let mut state = seed.get();
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        seed.set(state);
        (state as f32 / u32::MAX as f32) * 2.0 - 1.0
    })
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
