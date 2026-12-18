//! Общая оснастка интеграционных тестов движка.
//!
//! Здесь бэкенд-захватчик, который считает кадры каждого трека в выходе, и
//! помощники для фикстур и событий.

// Модуль общий для всех интеграционных тестов: в каждом бинарнике нужна
// только часть оснастки, и остальное давало бы предупреждения.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gladplayer_audio::engine::Engine;
use gladplayer_audio::event::{AudioError, Event, Transport};
use gladplayer_audio::output::null::NullBackend;
use gladplayer_audio::output::{
    DeviceInfo, OutputBackend, OutputHandle, OutputStream, RenderFn, StreamSpec,
};

/// Частота фикстуры: как у устройства (48 кГц) — тогда ресемплинга нет.
pub const RATE: u32 = 48_000;

/// Число каналов фикстуры.
pub const CHANNELS: u16 = 2;

/// Длина WAV-фикстуры, секунды.
pub const FIXTURE_SECONDS: f64 = 0.7;

/// Кадров в фикстуре: 0.7 с при 48 кГц.
pub const TRACK_FRAMES: usize = (RATE as usize * 700) / 1000;

/// Величина сэмпла первого трека.
pub const FIRST: f32 = 0.25;

/// Величина сэмпла второго трека.
pub const SECOND: f32 = 0.5;

/// Величина сэмпла третьего трека.
pub const THIRD: f32 = 0.75;

/// Допуск при сравнении величины сэмпла: WAV-целое и f32 расходятся на
/// единицу младшего разряда.
pub const VALUE_EPS: f32 = 1e-3;

/// Кадров в одном блоке колбэка null-бэкенда.
pub const BLOCK_FRAMES: usize = 512;

/// Сэмплов, которые запоминает бэкенд-захватчик: хвост выхода.
pub const CAPTURE_SAMPLES: usize = 1 << 16;

/// Окно ожидания: щедрое, тест не зависит от темпа раннера.
pub const DEADLINE: Duration = Duration::from_secs(30);

/// Шаг опроса событий и счётчиков.
pub const POLL: Duration = Duration::from_millis(5);

/// Бэкенд, который считает кадры каждого трека в выходе и запоминает сэмплы.
///
/// Кадры различаются постоянной величиной сэмпла: у каждого трека своя.
/// Счётчики атомарные — в потоке вывода нет ни блокировок, ни аллокаций.
/// Запомненные сэмплы выхода (левый канал) нужны тестам, которые проверяют
/// величину сигнала: буфер выделен заранее, запись идёт по атомарному индексу.
pub struct CaptureBackend {
    /// Величины, по которым опознаются треки.
    values: Vec<f32>,
    /// Счётчик кадров каждого трека.
    counters: Arc<Vec<AtomicU64>>,
    /// Запомненные сэмплы выхода: биты f32 в атомиках.
    samples: Arc<Vec<AtomicU32>>,
    /// Сколько сэмплов записано.
    written: Arc<AtomicUsize>,
}

impl CaptureBackend {
    /// Бэкенд для указанных величин сэмпла.
    pub fn new(values: Vec<f32>) -> Self {
        let counters = values.iter().map(|_| AtomicU64::new(0)).collect();
        Self {
            values,
            counters: Arc::new(counters),
            samples: Arc::new((0..CAPTURE_SAMPLES).map(|_| AtomicU32::new(0)).collect()),
            written: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Сколько кадров насчитано у трека по индексу.
    pub fn frames(&self, index: usize) -> u64 {
        self.counters[index].load(Ordering::Relaxed)
    }

    /// Хвост выхода: последние записанные сэмплы (левый канал).
    pub fn tail(&self, count: usize) -> Vec<f32> {
        let written = self.written.load(Ordering::Relaxed);
        (written.saturating_sub(count)..written)
            .map(|index| f32::from_bits(self.samples[index].load(Ordering::Relaxed)))
            .collect()
    }
}

impl OutputBackend for CaptureBackend {
    fn devices(&self) -> Vec<DeviceInfo> {
        vec![DeviceInfo {
            name: "capture".to_owned(),
            id: "capture".to_owned(),
        }]
    }

    /// Открыть поток: колбэк вызывается с темпом реального времени, его выход
    /// считается по величине сэмпла и запоминается по одному сэмплу на кадр.
    fn open(&mut self, spec: StreamSpec, mut render: RenderFn) -> Result<OutputHandle, AudioError> {
        let channels = usize::from(spec.channels.max(1));
        let period = NullBackend::block_period(spec.sample_rate);
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let values = self.values.clone();
        let counters = Arc::clone(&self.counters);
        let samples = Arc::clone(&self.samples);
        let written = Arc::clone(&self.written);
        let handle: JoinHandle<()> = std::thread::spawn(move || {
            let mut buffer = vec![0.0_f32; BLOCK_FRAMES * channels];
            let mut index = 0usize;
            while !thread_stop.load(Ordering::Relaxed) {
                render(&mut buffer);
                for frame in buffer.chunks_exact(channels) {
                    if index < samples.len() {
                        samples[index].store(frame[0].to_bits(), Ordering::Relaxed);
                        index += 1;
                    }
                    for (index, value) in values.iter().enumerate() {
                        if (frame[0] - value).abs() < VALUE_EPS {
                            counters[index].fetch_add(1, Ordering::Relaxed);
                            break;
                        }
                    }
                }
                written.store(index, Ordering::Relaxed);
                std::thread::sleep(period);
            }
        });
        Ok(OutputHandle::new(Box::new(CaptureStream {
            stop,
            handle: Some(handle),
        })))
    }
}

/// Поток захватчика: останавливает фоновый поток.
struct CaptureStream {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl OutputStream for CaptureStream {
    fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Путь фикстуры: временный каталог cargo — файлы теста не остаются в
/// репозитории.
pub fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// Записать WAV-фикстуру с постоянной величиной сэмпла.
///
/// Величина постоянная, чтобы по ней опознать трек в выходе: тишина треки
/// не различает.
pub fn write_fixture(path: &Path, value: f32) {
    let frames = (f64::from(RATE) * FIXTURE_SECONDS) as usize;
    let sample = (value * 32768.0) as i16;
    let mut data = Vec::with_capacity(frames * usize::from(CHANNELS) * 2);
    for _ in 0..frames * usize::from(CHANNELS) {
        data.extend_from_slice(&sample.to_le_bytes());
    }
    let byte_rate = RATE * u32::from(CHANNELS) * 2;
    let mut file = std::fs::File::create(path).expect("фикстура создана");
    use std::io::Write;
    file.write_all(b"RIFF").expect("заголовок записан");
    file.write_all(&(36 + data.len() as u32).to_le_bytes())
        .expect("заголовок записан");
    file.write_all(b"WAVEfmt ").expect("заголовок записан");
    file.write_all(&16_u32.to_le_bytes())
        .expect("заголовок записан");
    file.write_all(&1_u16.to_le_bytes())
        .expect("заголовок записан");
    file.write_all(&CHANNELS.to_le_bytes())
        .expect("заголовок записан");
    file.write_all(&RATE.to_le_bytes())
        .expect("заголовок записан");
    file.write_all(&byte_rate.to_le_bytes())
        .expect("заголовок записан");
    file.write_all(&(CHANNELS * 2).to_le_bytes())
        .expect("заголовок записан");
    file.write_all(&16_u16.to_le_bytes())
        .expect("заголовок записан");
    file.write_all(b"data").expect("заголовок записан");
    file.write_all(&(data.len() as u32).to_le_bytes())
        .expect("заголовок записан");
    file.write_all(&data).expect("данные записаны");
}

/// Что тест увидел в событиях движка.
#[derive(Clone, Copy, Debug, Default)]
pub struct Watch {
    /// Сколько треков доиграно.
    pub ended: usize,
    /// Сколько раз трек загружался: переход не должен перезагружать трек.
    pub loaded: usize,
    /// Последний счётчик underrun из событий.
    pub underruns: u64,
    /// Последняя позиция.
    pub position: Duration,
    /// Видел ли тест состояние `Playing`.
    pub playing: bool,
}

impl Watch {
    /// Забрать события и обновить счётчики.
    pub fn pump(&mut self, engine: &mut Engine) {
        for event in engine.pump_events() {
            match event {
                Event::TrackEnded { .. } => self.ended += 1,
                Event::Loaded { .. } => self.loaded += 1,
                // Счётчик накопленный: в событии — значение на текущий момент.
                Event::Underrun { count } => self.underruns = count,
                Event::Position(value) => self.position = value,
                Event::StateChanged(Transport::Playing) => self.playing = true,
                _ => {}
            }
        }
    }

    /// Отчёт для сообщения об ошибке: видно, что именно произошло.
    pub fn report(&self, elapsed: Duration) -> String {
        format!(
            "доигранных треков: {}, загрузок: {}, underrun: {}, позиция: {:?}, \
             прошло: {:?}, Playing: {}",
            self.ended, self.loaded, self.underruns, self.position, elapsed, self.playing
        )
    }
}

/// Движок на захватывающем бэкенде.
pub fn capture_engine(values: Vec<f32>) -> (Engine, CaptureBackend) {
    let backend = CaptureBackend::new(values);
    let engine = Engine::start(Box::new(CaptureBackend {
        values: backend.values.clone(),
        counters: Arc::clone(&backend.counters),
        samples: Arc::clone(&backend.samples),
        written: Arc::clone(&backend.written),
    }))
    .expect("движок запустился");
    (engine, backend)
}

/// Дождаться, пока трек наберёт ожидаемое число кадров.
pub fn wait_frames(
    engine: &mut Engine,
    backend: &CaptureBackend,
    index: usize,
    expected: u64,
    watch: &mut Watch,
) -> Duration {
    let started = Instant::now();
    let deadline = started + DEADLINE;
    while backend.frames(index) < expected && Instant::now() < deadline {
        std::thread::sleep(POLL);
        watch.pump(engine);
    }
    let elapsed = started.elapsed();
    // Дренирование: события конца трека приходят позже последнего кадра.
    let settle_deadline = Instant::now() + Duration::from_millis(500);
    while Instant::now() < settle_deadline {
        std::thread::sleep(POLL);
        watch.pump(engine);
    }
    elapsed
}
