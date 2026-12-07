//! Null-бэкенд: устройство, оба режима, запуск и остановка потока.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use gladplayer_audio::output::DEFAULT_SAMPLE_RATE;
use gladplayer_audio::output::null::{NullBackend, NullMode};
use gladplayer_audio::output::{OutputBackend, RenderFn, StreamSpec};

/// Сколько ждём, пока поток отработает несколько блоков.
const WAIT: Duration = Duration::from_millis(150);

/// Окно сторожа частоты: поток должен успеть получить планирование ОС.
/// Щедрое (1 с), потому что перегруженный раннер может отложить поток.
const WAIT_LONG: Duration = Duration::from_millis(1_000);

/// Шаг опроса при ожидании первого вызова render.
const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// Кадров за один вызов колбэка — размер блока null-бэкенда.
const BLOCK_FRAMES: usize = 512;

/// Счётчики вызовов render-функции: сколько раз позвали и какой буфер дали.
#[derive(Clone, Debug)]
struct Probe {
    calls: Arc<AtomicUsize>,
    buffer_len: Arc<AtomicUsize>,
    /// Момент первого вызова — для замера темпа realtime-режима.
    first_call: Arc<Mutex<Option<Instant>>>,
    /// Разрыв между первым и вторым вызовом, микросекунды.
    gap_us: Arc<AtomicU64>,
}

impl Probe {
    fn new() -> Self {
        Self {
            calls: Arc::new(AtomicUsize::new(0)),
            buffer_len: Arc::new(AtomicUsize::new(0)),
            first_call: Arc::new(Mutex::new(None)),
            gap_us: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Render-функция для бэкенда: считает вызовы и запоминает размер буфера.
    fn render(&self) -> RenderFn {
        let calls = Arc::clone(&self.calls);
        let buffer_len = Arc::clone(&self.buffer_len);
        let first_call = Arc::clone(&self.first_call);
        let gap_us = Arc::clone(&self.gap_us);
        Box::new(move |buffer: &mut [f32]| {
            let number = calls.fetch_add(1, Ordering::Relaxed) + 1;
            buffer_len.store(buffer.len(), Ordering::Relaxed);
            let now = Instant::now();
            let mut guard = first_call.lock().expect("счётчик не залочен");
            match *guard {
                None => *guard = Some(now),
                Some(start) if number == 2 => {
                    gap_us.store(
                        now.duration_since(start).as_micros() as u64,
                        Ordering::Relaxed,
                    );
                }
                Some(_) => {}
            }
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::Relaxed)
    }

    fn buffer_len(&self) -> usize {
        self.buffer_len.load(Ordering::Relaxed)
    }

    fn gap_us(&self) -> u64 {
        self.gap_us.load(Ordering::Relaxed)
    }
}

/// Дождаться выполнения условия, но не дольше `WAIT_LONG`.
///
/// Окно щедрое (1 с): перегруженный раннер может отложить поток, и тест не
/// должен падать из-за планировщика ОС. Шаг опроса короткий, поэтому на
/// нормальной машине ожидание короткое.
fn wait_until(condition: impl Fn() -> bool, what: &str) {
    let deadline = Instant::now() + WAIT_LONG;
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "{what} не выполнилось за {WAIT_LONG:?}"
        );
        sleep(POLL_INTERVAL);
    }
}

#[test]
fn null_backend_reports_single_null_device() {
    let backend = NullBackend::new(NullMode::Fast);
    let devices = backend.devices();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "null");
    // Идентификатор в M1 — имя устройства: у cpal 0.15.3 нет Device::id().
    assert_eq!(devices[0].id, "null");
}

#[test]
fn null_backend_fast_mode_calls_render_without_waiting() {
    let mut backend = NullBackend::new(NullMode::Fast);
    let probe = Probe::new();
    let mut handle = backend
        .open(
            StreamSpec {
                sample_rate: DEFAULT_SAMPLE_RATE,
                channels: 2,
            },
            probe.render(),
        )
        .expect("null-бэкенд открывается");
    sleep(WAIT);
    let calls = probe.calls();
    assert!(calls >= 50, "fast-режим зовёт render без ожидания: {calls}");
    // Буфер колбэка — блок по 512 кадров на 2 канала.
    assert_eq!(probe.buffer_len(), BLOCK_FRAMES * 2);
    handle.stop();
    // После stop поток закрыт: счётчик больше не растёт.
    let after_stop = probe.calls();
    sleep(WAIT);
    assert_eq!(
        probe.calls(),
        after_stop,
        "после stop поток не должен работать"
    );
}

#[test]
fn null_backend_realtime_mode_paces_render() {
    let mut backend = NullBackend::new(NullMode::Realtime);
    let probe = Probe::new();
    let mut handle = backend
        .open(
            StreamSpec {
                sample_rate: DEFAULT_SAMPLE_RATE,
                channels: 2,
            },
            probe.render(),
        )
        .expect("null-бэкенд открывается");
    sleep(WAIT);
    let calls = probe.calls();
    assert!(calls >= 1, "realtime-режим зовёт render: {calls}");
    // Блок 512 кадров при 48 кГц — 10,7 мс: между вызовами есть пауза.
    let gap = probe.gap_us();
    assert!(
        gap >= 8_000,
        "realtime-режим должен ждать между блоками: {gap} мкс"
    );
    handle.stop();
}

#[test]
fn null_backend_honors_channel_count_of_spec() {
    let mut backend = NullBackend::new(NullMode::Fast);
    let probe = Probe::new();
    let mut handle = backend
        .open(
            StreamSpec {
                sample_rate: DEFAULT_SAMPLE_RATE,
                channels: 1,
            },
            probe.render(),
        )
        .expect("null-бэкенд открывается");
    wait_until(
        || probe.calls() >= 1 && probe.buffer_len() > 0,
        "поток должен работать и заполнить буфер",
    );
    // Моно: буфер колбэка — 512 кадров по одному сэмплу.
    assert_eq!(probe.buffer_len(), BLOCK_FRAMES);
    handle.stop();
}

#[test]
fn null_backend_stops_when_handle_is_dropped() {
    let mut backend = NullBackend::new(NullMode::Fast);
    let probe = Probe::new();
    let handle = backend
        .open(
            StreamSpec {
                sample_rate: DEFAULT_SAMPLE_RATE,
                channels: 2,
            },
            probe.render(),
        )
        .expect("null-бэкенд открывается");
    wait_until(|| probe.calls() >= 1, "поток должен работать");
    drop(handle);
    // Drop закрывает поток: счётчик больше не растёт.
    let after_drop = probe.calls();
    sleep(WAIT);
    assert_eq!(
        probe.calls(),
        after_drop,
        "после drop поток не должен работать"
    );
}

#[test]
fn null_backend_handle_is_debuggable() {
    let mut backend = NullBackend::new(NullMode::Fast);
    let probe = Probe::new();
    let handle = backend
        .open(
            StreamSpec {
                sample_rate: DEFAULT_SAMPLE_RATE,
                channels: 2,
            },
            probe.render(),
        )
        .expect("null-бэкенд открывается");
    // Ручка попадает в журнал и в сообщения об ошибках — Debug обязателен.
    let text = format!("{handle:?}");
    assert!(text.contains("OutputHandle"), "Debug ручки: {text}");
    drop(handle);
}

#[test]
fn null_backend_limits_zero_sample_rate() {
    // Детерминированная часть: частота 0 и частота у нижней границы дают
    // один и тот же короткий период блока. Без ограничения снизу период был
    // бы 512 с, и закрытие потока ждало бы минуты. Проверка не зависит от
    // планировщика ОС.
    assert_eq!(
        NullBackend::block_period(0),
        NullBackend::block_period(8_000)
    );
    assert!(NullBackend::block_period(0) <= Duration::from_millis(100));

    // Рабочая часть: поток с частотой 0 всё равно запускается и отдаёт
    // блоки. Окно щедрое (1 с): перегруженный раннер может не запланировать
    // поток сразу, и проверка не должна зависеть от планировщика ОС.
    let mut backend = NullBackend::new(NullMode::Realtime);
    let probe = Probe::new();
    let mut handle = backend
        .open(
            StreamSpec {
                sample_rate: 0,
                channels: 2,
            },
            probe.render(),
        )
        .expect("null-бэкенд открывается");
    sleep(WAIT_LONG);
    assert!(probe.calls() >= 1, "поток должен работать и при частоте 0");
    handle.stop();
}

#[test]
fn null_backend_treats_zero_channels_as_mono() {
    let mut backend = NullBackend::new(NullMode::Fast);
    let probe = Probe::new();
    let mut handle = backend
        .open(
            StreamSpec {
                sample_rate: DEFAULT_SAMPLE_RATE,
                channels: 0,
            },
            probe.render(),
        )
        .expect("null-бэкенд открывается");
    wait_until(
        || probe.calls() >= 1 && probe.buffer_len() > 0,
        "поток должен работать и заполнить буфер",
    );
    // Ноль каналов трактуется как моно: буфер колбэка — 512 сэмплов.
    assert_eq!(probe.buffer_len(), BLOCK_FRAMES);
    handle.stop();
}
