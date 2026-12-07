//! Вывод без устройства: тесты и CI (`SLATE_AUDIO_NULL=1`).
//!
//! Два режима: `fast` — колбэк вызывается без ожидания (быстрые тесты),
//! `realtime` — с темпом реального времени (прогон AC M1-1: «60 с без underrun»).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use super::{DeviceInfo, OutputBackend, OutputHandle, OutputStream, RenderFn, StreamSpec};
use crate::event::AudioError;

/// Кадров за один вызов колбэка.
const BLOCK_FRAMES: usize = 512;

/// Минимальная частота потока, которую принимает null-бэкенд.
///
/// Частота ниже 8 кГц даёт блок длиннее 64 мс, а `Drop` ждёт конца текущего
/// блока — при частоте 0 поток закрывался бы минутами. Реальных устройств с
/// такой частотой нет, поэтому частота ограничивается снизу, а не
/// отвергается.
const MIN_SAMPLE_RATE: u32 = 8_000;

/// Бэкенд без устройства вывода.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NullMode {
    /// Колбэк вызывается без ожидания.
    Fast,
    /// Колбэк вызывается с темпом реального времени.
    Realtime,
}

/// Вывод в никуда.
///
/// Число каналов в [`StreamSpec`] меньше одного трактуется как моно, а
/// частота потока ограничена снизу — см. [`NullBackend::block_period`].
#[derive(Clone, Debug)]
pub struct NullBackend {
    mode: NullMode,
}

impl NullBackend {
    /// Бэкенд в указанном режиме.
    pub fn new(mode: NullMode) -> Self {
        Self { mode }
    }

    /// Период блока колбэка для указанной частоты потока.
    ///
    /// Частота ограничена снизу значением [`MIN_SAMPLE_RATE`]: при меньшей
    /// частоте блок длился бы дольше 64 мс, а закрытие потока (`Drop`) ждёт
    /// конца текущего блока. Поэтому частота 0 и частота ниже границы дают
    /// один и тот же короткий период — блок закрывается быстро при любой
    /// частоте.
    pub fn block_period(sample_rate: u32) -> Duration {
        let rate = sample_rate.max(MIN_SAMPLE_RATE);
        Duration::from_secs_f64(BLOCK_FRAMES as f64 / f64::from(rate))
    }
}

impl OutputBackend for NullBackend {
    fn devices(&self) -> Vec<DeviceInfo> {
        vec![DeviceInfo {
            name: "null".to_owned(),
            id: "null".to_owned(),
        }]
    }

    /// Открыть поток без устройства.
    ///
    /// Число каналов в [`StreamSpec`] меньше одного трактуется как моно
    /// (`channels.max(1)`) — иначе буфер колбэка был бы пустым. Частота
    /// потока ограничена снизу: см. [`NullBackend::block_period`].
    fn open(&mut self, spec: StreamSpec, mut render: RenderFn) -> Result<OutputHandle, AudioError> {
        let channels = usize::from(spec.channels.max(1));
        let period = Self::block_period(spec.sample_rate);
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let mode = self.mode;
        let handle: JoinHandle<()> = std::thread::spawn(move || {
            let mut buffer = vec![0.0_f32; BLOCK_FRAMES * channels];
            while !thread_stop.load(Ordering::Relaxed) {
                render(&mut buffer);
                if mode == NullMode::Realtime {
                    std::thread::sleep(period);
                } else {
                    std::thread::yield_now();
                }
            }
        });
        Ok(OutputHandle::new(Box::new(NullStream {
            stop,
            handle: Some(handle),
        })))
    }
}

/// Поток null-бэкенда: останавливает фоновый поток.
struct NullStream {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl OutputStream for NullStream {
    fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
