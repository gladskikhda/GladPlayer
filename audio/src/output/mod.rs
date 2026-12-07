//! Вывод: трейт бэкенда, реализации `cpal` и `null`.

use crate::event::AudioError;

pub mod cpal;
pub mod null;

/// Частота потока по умолчанию, пока не известна частота устройства (задача 5).
pub const DEFAULT_SAMPLE_RATE: u32 = 48_000;

/// Имя устройства, включающего null-бэкенд.
pub const NULL_DEVICE: &str = "null";

/// Требования к потоку вывода.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamSpec {
    /// Частота устройства, обычно 48 000 Гц.
    pub sample_rate: u32,
    /// Число каналов потока: 1 или 2 — приложение пишет моно или стерео.
    pub channels: u16,
}

/// Описание устройства вывода.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    /// Имя устройства для интерфейса.
    pub name: String,
    /// Идентификатор для `Command::SetOutput`.
    ///
    /// В `cpal` 0.15.3 у устройства нет стабильного идентификатора, поэтому в
    /// M1 идентификатор — это имя устройства, и поиск идёт по имени.
    pub id: String,
}

/// Колбэк отрисовки: вызывается из RT-потока драйвера.
pub type RenderFn = Box<dyn FnMut(&mut [f32]) + Send>;

/// Открытый поток вывода.
///
/// Трейт намеренно без `Send`: поток `cpal` живёт в декодер-потоке и никуда
/// не передаётся (`cpal::Stream` не `Send` — см. `cpal::platform`).
pub trait OutputStream {
    /// Остановить поток.
    fn stop(&mut self);
}

/// Ручка открытого потока: при `Drop` поток закрывается.
pub struct OutputHandle {
    stream: Box<dyn OutputStream>,
}

impl OutputHandle {
    /// Обернуть поток.
    pub fn new(stream: Box<dyn OutputStream>) -> Self {
        Self { stream }
    }

    /// Остановить поток.
    pub fn stop(&mut self) {
        self.stream.stop();
    }
}

impl std::fmt::Debug for OutputHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OutputHandle").finish_non_exhaustive()
    }
}

impl Drop for OutputHandle {
    fn drop(&mut self) {
        self.stream.stop();
    }
}

/// Бэкенд вывода: `cpal` в приложении, `null` в тестах.
pub trait OutputBackend: Send {
    /// Устройства, доступные для вывода.
    fn devices(&self) -> Vec<DeviceInfo>;

    /// Открыть поток. `render` вызывается из RT-потока драйвера.
    fn open(&mut self, spec: StreamSpec, render: RenderFn) -> Result<OutputHandle, AudioError>;

    /// Частота потока, которую откроет бэкенд.
    ///
    /// У `cpal` это частота устройства (`docs/04-audio.md`, §4), у остальных —
    /// [`DEFAULT_SAMPLE_RATE`].
    fn output_sample_rate(&self) -> Result<u32, AudioError> {
        Ok(DEFAULT_SAMPLE_RATE)
    }

    /// Доступно ли устройство: можно ли открыть поток прямо сейчас.
    ///
    /// Нужно, чтобы дождаться устройства при смене вывода
    /// (`docs/04-audio.md`, §4).
    fn is_available(&self) -> bool {
        true
    }

    /// Забрать число ошибок вывода, накопленных в RT-пути.
    ///
    /// Колбэк драйвера не логирует (INV-3): он только считает ошибки, а лог
    /// пишет обычный поток.
    fn take_output_errors(&mut self) -> u64 {
        0
    }
}

/// Выбрать бэкенд вывода.
///
/// Имя [`NULL_DEVICE`] включает null-бэкенд независимо от переменной
/// окружения: так режим без устройства выбирается явно.
///
/// `SLATE_AUDIO_NULL` — режим без устройства для CI и тестов
/// (`docs/08-quality.md`, §7). Переменная включает режим только со значением
/// `1` (быстрый режим) или `realtime` (темп реального времени, прогон AC M1-1:
/// «60 с без underrun»); любое другое значение — например `0` — режим не включает.
///
/// `device_id` — имя устройства вывода: в M1 идентификатор устройства — это
/// имя (`cpal` 0.15.3 не даёт `Device::id()`).
pub fn select_backend(device_id: Option<String>) -> Box<dyn OutputBackend> {
    let null_requested = device_id.as_deref() == Some(NULL_DEVICE);
    let env = std::env::var("SLATE_AUDIO_NULL").ok();
    // Переменная окружения включает режим без устройства только со значением
    // «1» или «realtime».
    let null_env = matches!(env.as_deref(), Some("1") | Some("realtime"));
    if null_requested || null_env {
        let mode = match env.as_deref() {
            Some("realtime") => null::NullMode::Realtime,
            _ => null::NullMode::Fast,
        };
        Box::new(null::NullBackend::new(mode))
    } else {
        Box::new(cpal::CpalBackend::new(device_id))
    }
}
