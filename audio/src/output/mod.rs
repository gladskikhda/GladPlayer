//! Вывод: трейт бэкенда, реализации `cpal` и `null`.

use crate::event::AudioError;

pub mod null;

/// Частота потока по умолчанию, пока не известна частота устройства (задача 5).
pub const DEFAULT_SAMPLE_RATE: u32 = 48_000;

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
}
