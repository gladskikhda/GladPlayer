//! События от движка к интерфейсу (docs/03-architecture.md, §3).

use std::time::Duration;

use crate::spectrum::SPECTRUM_BINS;

/// Причина окончания трека.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndReason {
    /// Дошёл до конца файла.
    Eof,
    /// Заменён другим треком.
    Replaced,
    /// Прерван ошибкой декодирования.
    Failed,
}

/// Событие движка.
#[derive(Clone, Debug)]
pub enum Event {
    /// Текущая позиция, 20 Гц.
    Position(Duration),
    /// Смена состояния транспорта.
    StateChanged(Transport),
    /// Трек доигран до конца.
    TrackEnded {
        /// Почему трек закончился.
        reason: EndReason,
    },
    /// Трек загружен: оценка длительности, частота, каналы, кодек.
    Loaded {
        /// Оценка длительности, если известна.
        duration: Option<Duration>,
        /// Частота файла, Гц.
        sample_rate: u32,
        /// Число каналов файла.
        channels: u8,
        /// Кодек файла — для бейджа в интерфейсе.
        codec: &'static str,
    },
    /// Счётчик underrun, читается раз в секунду.
    Underrun {
        /// Суммарное число голодних кадров с начала воспроизведения.
        count: u64,
    },
    /// Спектр для визуализатора, 30 Гц (`docs/04-audio.md`, §8).
    Spectrum {
        /// Значения 48 лог-групп в диапазоне `0.0..=1.0`.
        bins: [f32; SPECTRUM_BINS],
    },
    /// Устройство вывода потеряно.
    DeviceLost,
    /// Ошибка.
    Error(AudioError),
}
use thiserror::Error;

/// Состояние транспорта плеера.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Transport {
    /// Ничего не загружено.
    #[default]
    Stopped,
    /// Идёт декодирование, звук ещё не играет.
    Loading,
    /// Воспроизведение.
    Playing,
    /// Пауза.
    Paused,
}

/// Ошибка аудио-движка.
#[derive(Clone, Debug, Error)]
pub enum AudioError {
    /// Устройство вывода недоступно.
    #[error("устройство вывода недоступно")]
    DeviceUnavailable,
    /// Не удалось открыть файл.
    #[error("не удалось открыть файл: {0}")]
    Open(String),
    /// Неизвестный формат.
    #[error("неизвестный формат: {0}")]
    UnsupportedFormat(String),
    /// Ошибка декодера.
    #[error("ошибка декодера: {0}")]
    Decode(String),
    /// Ошибка ресемплера.
    #[error("ошибка ресемплера: {0}")]
    Resample(String),
    /// Ошибка устройства вывода.
    #[error("ошибка устройства вывода: {0}")]
    Device(String),
}
