//! Движок: декодер-поток, кольцо, вывод и обмен с интерфейсом.
//!
//! Потоки и обмен — docs/03-architecture.md, §2 и §3.

use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TrySendError};

use crate::command::Command;
use crate::decode::{DecodeOptions, SilenceDecoder, SymphoniaDecoder, TrackDecoder};
use crate::eq::processor::EqProcessor;
use crate::eq::{EqBands, EqShared, EqValues};
use crate::event::{AudioError, EndReason, Event, Transport};
use crate::mixer::Mixer;
use crate::output::{OutputBackend, RenderFn, StreamSpec};
use crate::ring::{
    PREFILL_FRAMES, RING_WRITE_FRAMES, RingConsumer, RingFull, RingProducer, UnderrunCounter,
};
use crate::spectrum::{RATE_HZ as SPECTRUM_RATE_HZ, SPECTRUM_BINS, SpectrumAnalyzer};
use crate::track::TrackSource;

/// Частота событий позиции.
const POSITION_RATE: Duration = Duration::from_millis(50);

/// Частота событий счётчика underrun.
const UNDERRUN_RATE: Duration = Duration::from_secs(1);

/// Максимум кадров за один вызов колбэка.
const MAX_BLOCK_FRAMES: usize = 4096;

/// Число каналов потока вывода: моно или стерео.
const OUTPUT_CHANNELS: u16 = 2;

/// Пауза декодер-потока между итерациями, когда делать нечего.
const IDLE_WAIT: Duration = Duration::from_millis(2);

/// Сколько раз повторить отправку события, прежде чем отбросить его.
const MAX_EVENT_RETRIES: usize = 16;

/// Режим кольца в колбэке: кольцо не трогаем (prefill или пауза).
const RING_HOLD: u8 = 0;

/// Режим кольца в колбэке: кольцо читаем и микшируем.
const RING_PLAY: u8 = 1;

/// Сколько попыток открыть устройство вывода (`docs/04-audio.md`, §4).
const DEVICE_ATTEMPTS: usize = 3;

/// Пауза между попытками открыть устройство вывода (`docs/04-audio.md`, §4).
const DEVICE_RETRY_PAUSE: Duration = Duration::from_millis(200);

/// Часть паузы между попытками: пауза идёт частями, чтобы отмена смены
/// устройства не ждала её целиком.
const DEVICE_RETRY_SLICE: Duration = Duration::from_millis(10);

/// Каналы и флаги, общие для движка и декодер-потоков.
///
/// Канал команд живёт в движке: декодер-поток забирает копию приёмника на
/// время своей жизни, поэтому перезапуск потока (смена устройства) канал не
/// рвёт — команда восстановления трека не теряется.
#[derive(Clone, Debug)]
struct Channels {
    /// Отправитель команд: интерфейс шлёт команды сюда.
    commands_tx: Sender<Command>,
    /// Приёмник команд: живёт в движке, переживает перезапуск потока.
    commands_rx: Receiver<Command>,
    /// Отправитель событий.
    events_tx: Sender<Event>,
    /// Приёмник событий: нужен, чтобы вытеснять самое старое событие.
    events_rx: Receiver<Event>,
    /// Отчётная позиция в микросекундах: счётчик ведёт декодер-поток.
    ///
    /// Величина — `base + elapsed`: точка продолжения (при смене устройства
    /// позиция переносится в новый поток) плюс время, прошедшее от неё.
    /// Считается от начала файла, а декодер перематывается на ту же точку
    /// (`docs/04-audio.md`, §2 и §4): счётчик совпадает с положением звука.
    position_us: Arc<AtomicU64>,
    /// Позиция звука внутри текущего трека в микросекундах: кадры от начала
    /// файла. Точка продолжения (при смене устройства) входит в счётчик.
    track_position_us: Arc<AtomicU64>,
    /// Глобальный флаг остановки: его снимает `Engine::stop`.
    running: Arc<AtomicBool>,
    /// Жив ли декодер-поток.
    ///
    /// Приёмник команд переживает поток (живёт в движке), поэтому без флага
    /// команды уходили бы в канал, который некому читать: поток, не открывший
    /// устройство, умирает молча, а интерфейс не получает ошибки. Флаг ставит
    /// и снимает сам декодер-поток; читает движок (`send_to_decoder`).
    decoder_alive: Arc<AtomicBool>,
    /// Параметры эквалайзера: одна ручка на движок (`docs/04-audio.md`, §7).
    eq: Arc<EqShared>,
    /// Правила воспроизведения для следующих треков (M5-R9): быстрый
    /// FFT-ресемплер вместо качественного sinc. Пишет движок по команде
    /// `SetResampler`, читает декодер-поток при открытии трека. Атомики,
    /// а не канал: правило переживает смену устройства вместе с каналами,
    /// а колбэк их не касается (INV-3).
    resampler_fast: Arc<AtomicBool>,
    /// Gapless-обрезка для следующих треков (M5-R9): включена по умолчанию
    /// (`docs/04-audio.md`, §2).
    gapless: Arc<AtomicBool>,
    /// Громкость (биты `f32` в `0.0..=1.0`): переживает смену устройства и
    /// автовосстановление декодера, чтобы звук не прыгал на 100%.
    volume_bits: Arc<AtomicU32>,
    /// Признак включённого анализатора спектра: переживает смену устройства.
    spectrum_enabled: Arc<AtomicBool>,
    /// Поколение команды `Load`: воркер смены устройства не перезаписывает
    /// более свежую загрузку, пришедшую пока воркер открывал устройство.
    load_gen: Arc<AtomicU64>,
}

/// Фабрика бэкендов: чем движок открывает устройство при смене вывода и
/// автовосстановлении.
///
/// Продакшен — [`crate::output::select_backend`] по имени устройства: смена
/// вывода и восстановление открывают тот же источник бэкендов, что и старт
/// приложения. Тесты подставляют заглушку, чтобы воркер восстановления
/// не трогал реальное устройство CI-раннера. `Arc` — фабрика копируется
/// в поток воркера.
#[derive(Clone)]
struct BackendFactory(Arc<dyn Fn(Option<String>) -> Box<dyn OutputBackend> + Send + Sync>);

impl std::fmt::Debug for BackendFactory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BackendFactory")
    }
}

impl BackendFactory {
    /// Фабрика продакшена: [`crate::output::select_backend`].
    fn production() -> Self {
        Self(Arc::new(|device| crate::output::select_backend(device)))
    }

    /// Достать бэкенд для устройства; `None` — устройство по умолчанию.
    fn backend(&self, device: Option<String>) -> Box<dyn OutputBackend> {
        (self.0)(device)
    }
}

/// Движок аудио.
#[derive(Debug)]
pub struct Engine {
    /// Каналы и флаги: общие для движка и декодер-потоков.
    channels: Channels,
    /// Декодер-поток: при смене устройства его забирает воркер.
    decoder: Option<JoinHandle<()>>,
    /// Флаг остановки текущего декодер-потока.
    decoder_stop: Option<Arc<AtomicBool>>,
    /// Результат смены устройства: его присылает воркер.
    switch: Option<Receiver<SwitchResult>>,
    /// Поток воркера смены устройства: он присоединяется в [`Drop`].
    switch_worker: Option<JoinHandle<()>>,
    /// Флаг отмены смены устройства: его снимает [`Engine::stop`].
    switch_cancel: Arc<AtomicBool>,
    /// Текущий трек — нужен, чтобы восстановить его после смены устройства.
    current_source: Option<TrackSource>,
    /// Последняя позиция, прочитанная из событий.
    current_position: Duration,
    /// Последнее выбранное устройство вывода: им же восстанавливает поток
    /// автовосстановление после мёртвого декодера (`None` — устройство
    /// по умолчанию).
    output_device: Option<String>,
    /// Источник бэкендов для смены устройства и восстановления.
    backend_factory: BackendFactory,
}

impl Engine {
    /// Запустить движок на указанном бэкенде вывода.
    pub fn start(backend: Box<dyn OutputBackend>) -> Result<Self, AudioError> {
        let (commands_tx, commands_rx) = crossbeam_channel::bounded(64);
        let (events_tx, events_rx) = crossbeam_channel::bounded(256);
        // Флаг живости — оптимистично: поток ставит его сам в первом же
        // действии, а окно до этого переживает очередь команд.
        let decoder_alive = Arc::new(AtomicBool::new(true));
        let channels = Channels {
            commands_tx,
            commands_rx,
            events_tx,
            events_rx,
            position_us: Arc::new(AtomicU64::new(0)),
            track_position_us: Arc::new(AtomicU64::new(0)),
            running: Arc::new(AtomicBool::new(true)),
            decoder_alive,
            eq: Arc::new(EqShared::new()),
            resampler_fast: Arc::new(AtomicBool::new(false)),
            gapless: Arc::new(AtomicBool::new(true)),
            volume_bits: Arc::new(AtomicU32::new(1.0_f32.to_bits())),
            spectrum_enabled: Arc::new(AtomicBool::new(false)),
            load_gen: Arc::new(AtomicU64::new(0)),
        };
        let (decoder, decoder_stop) = spawn_decoder(backend, &channels)?;
        Ok(Self {
            channels,
            decoder: Some(decoder),
            decoder_stop: Some(decoder_stop),
            switch: None,
            switch_worker: None,
            switch_cancel: Arc::new(AtomicBool::new(false)),
            current_source: None,
            current_position: Duration::ZERO,
            output_device: None,
            backend_factory: BackendFactory::production(),
        })
    }

    /// Запустить движок с заданной фабрикой бэкендов.
    ///
    /// Тестовый вход: воркер смены устройства и автовосстановление берут
    /// бэкенды у фабрики, поэтому подстановка заглушки делает их герметичными
    /// — без неё восстановление на CI-раннере без устройства открывало бы
    /// реальный бэкенд.
    #[cfg(test)]
    fn start_with_factory(
        backend: Box<dyn OutputBackend>,
        factory: BackendFactory,
    ) -> Result<Self, AudioError> {
        let mut engine = Self::start(backend)?;
        engine.backend_factory = factory;
        Ok(engine)
    }

    /// Отправить команду. Команда не блокирует интерфейс (INV-4).
    ///
    /// `&mut self`: смена устройства вывода перезапускает декодер-поток
    /// (задача 5), а для этого нужно забрать его handle.
    pub fn send(&mut self, command: Command) -> Result<(), AudioError> {
        match command {
            Command::SetOutput { device } => self.set_output(device),
            Command::Load { source, position } => {
                self.current_source = Some(source.clone());
                self.current_position = position;
                self.channels.load_gen.fetch_add(1, Ordering::AcqRel);
                let sent = self.send_to_decoder(Command::Load { source, position });
                // Декодер-поток мёртв (устройство не открылось при старте):
                // перезапускаем его сменой устройства. Воркер откроет
                // устройство с повторами и сам пришлёт `Load` из
                // `current_source`/`current_position`, поэтому команда не
                // теряется — трек начнёт играть, когда откроется устройство.
                // Восстановление — только при мёртвом потоке, а не при
                // переполненной очереди у живого декодера.
                if sent.is_err()
                    && !self.channels.decoder_alive.load(Ordering::Acquire)
                    && self.switch.is_none()
                {
                    self.set_output(self.output_device.clone())?;
                    return Ok(());
                }
                sent
            }
            Command::Stop => {
                self.current_source = None;
                self.current_position = Duration::ZERO;
                self.send_to_decoder(Command::Stop)
            }
            Command::SetVolume(volume) => {
                let safe = if volume.is_finite() {
                    volume.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                self.channels
                    .volume_bits
                    .store(safe.to_bits(), Ordering::Release);
                self.send_to_decoder(Command::SetVolume(safe))
            }
            Command::SetSpectrum { enabled } => {
                self.channels
                    .spectrum_enabled
                    .store(enabled, Ordering::Release);
                self.send_to_decoder(Command::SetSpectrum { enabled })
            }
            // Правила воспроизведения публикуются прямо в каналы: их читает
            // декодер-поток при открытии трека, а не колбэк (INV-3). Как и
            // правило, они переживают смену устройства вместе с каналами.
            Command::SetResampler { fast } => {
                self.channels.resampler_fast.store(fast, Ordering::Release);
                Ok(())
            }
            Command::SetGapless { enabled } => {
                self.channels.gapless.store(enabled, Ordering::Release);
                Ok(())
            }
            other => self.send_to_decoder(other),
        }
    }

    /// Отправить команду в декодер-поток: не блокирует UI-поток (INV-4).
    fn send_to_decoder(&self, command: Command) -> Result<(), AudioError> {
        if self.decoder.is_none() && self.switch.is_none() {
            // Декодер-потока нет: устройство не открылось, командам некуда
            // деться. Команда отклоняется сразу, а не копится в канале.
            return Err(AudioError::Device(
                "декодер-поток не запущен: устройство вывода недоступно".to_owned(),
            ));
        }
        if !self.channels.decoder_alive.load(Ordering::Acquire) && self.switch.is_none() {
            // Поток умер после неудачного открытия устройства, а приёмник
            // команд живёт в движке: без проверки команда ушла бы в канал,
            // который некому читать. Гонка «проверили — умер» стоит не дороже
            // одной потерянной команды: следующая попытка вернёт ошибку и
            // запустит восстановление.
            return Err(AudioError::Device(
                "декодер-поток остановлен: устройство вывода недоступно".to_owned(),
            ));
        }
        match self.channels.commands_tx.try_send(command) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => {
                tracing::warn!("аудио-очередь переполнена: команда отброшена");
                Err(AudioError::Device("очередь команд переполнена".to_owned()))
            }
            Err(TrySendError::Disconnected(_)) => {
                Err(AudioError::Device("движок остановлен".to_owned()))
            }
        }
    }

    /// Приёмник событий: интерфейс читает его в цикле кадра.
    ///
    /// Только чтение: результат смены устройства забирает
    /// [`Engine::pump_events`].
    pub fn events(&self) -> &Receiver<Event> {
        &self.channels.events_rx
    }

    /// Забрать события; позиция запоминается для восстановления при смене
    /// устройства.
    ///
    /// Это **единственный** способ забрать результат смены устройства: пока
    /// результат не забран, движок считает смену незавершённой и вторую смену
    /// не примет. Читать события через [`Engine::events`] — можно, но смену
    /// это не завершает.
    pub fn pump_events(&mut self) -> Vec<Event> {
        self.take_switch_result();
        let mut events = Vec::new();
        while let Ok(event) = self.channels.events_rx.try_recv() {
            if let Event::Position(position) = event {
                self.current_position = position;
            }
            events.push(event);
        }
        events
    }

    /// Отчётная позиция воспроизведения.
    ///
    /// Значение берётся из счётчика, который ведёт декодер-поток: проверка
    /// позиции не зависит от того, прочитал ли интерфейс событие позиции.
    ///
    /// При смене устройства позиция переносится в новый поток, а декодер
    /// перематывается на неё (`docs/04-audio.md`, §4): отчётная позиция
    /// совпадает с положением звука.
    pub fn position(&self) -> Duration {
        Duration::from_micros(self.channels.position_us.load(Ordering::Relaxed))
    }

    /// Позиция звука внутри текущего трека: кадры от начала файла.
    ///
    /// Считается от начала файла, поэтому точка продолжения входит в счётчик
    /// и при смене устройства позиция не откатывается к нулю: декодер
    /// перематывается на сохранённую точку (`docs/04-audio.md`, §4).
    pub fn track_position(&self) -> Duration {
        Duration::from_micros(self.channels.track_position_us.load(Ordering::Relaxed))
    }

    /// Сменить устройство вывода.
    ///
    /// UI-поток не блокируется (INV-4): переключение выполняет отдельный поток,
    /// а результат приходит событием и подхватывается в `pump_events`.
    pub fn set_output(&mut self, device: Option<String>) -> Result<(), AudioError> {
        if self.switch.is_some() {
            // Переключение уже идёт: второе не принимаем, иначе потеряется
            // результат первого.
            return Err(AudioError::Device(
                "смена устройства вывода уже выполняется".to_owned(),
            ));
        }
        if let Some(worker) = self.switch_worker.take() {
            let _ = worker.join();
        }
        let decoder = self.decoder.take();
        let decoder_stop = self.decoder_stop.take();
        // Устройство запоминается до запуска воркера: им же восстановит поток
        // автовосстановление после мёртвого декодера.
        self.output_device = device.clone();
        let channels = self.channels.clone();
        let source = self.current_source.clone();
        let expected_load_gen = self.channels.load_gen.load(Ordering::Acquire);
        // Точка восстановления: живая позиция (`position_us` обновляется на
        // `Load`, `Seek`, `Stop` и тиках); если она нулевая, берём сохранённую.
        let live = self.position();
        let position = if live.is_zero() {
            self.current_position
        } else {
            live
        };
        let (result_tx, result_rx) = crossbeam_channel::bounded(1);
        let cancel = Arc::clone(&self.switch_cancel);
        // Фабрика уходит в воркер: попытки открытия и запасной бэкенд — её
        // источник, не прямой `select_backend` (тесты подставляют заглушку).
        let factory = self.backend_factory.clone();
        let worker = std::thread::Builder::new()
            .name("gladplayer-switch".to_owned())
            .spawn(move || {
                let result = switch_worker(
                    channels,
                    decoder,
                    decoder_stop,
                    device,
                    source,
                    position,
                    expected_load_gen,
                    cancel,
                    factory,
                );
                let _ = result_tx.send(result);
            })
            .map_err(|err| AudioError::Device(err.to_string()))?;
        // Канал подхватается только после успешного запуска воркера: иначе
        // движок навсегда отказывал бы в следующей смене устройства.
        self.switch = Some(result_rx);
        // Handle воркера остаётся в движке: поток присоединяется в [`Drop`]
        // и не продолжает жить после уничтожения движка.
        self.switch_worker = Some(worker);
        Ok(())
    }

    /// Подхватить результат смены устройства, если воркер закончил.
    fn take_switch_result(&mut self) {
        let result = match &self.switch {
            Some(receiver) => receiver.try_recv().ok(),
            None => None,
        };
        let Some(result) = result else {
            return;
        };
        self.switch = None;
        if let Some(worker) = self.switch_worker.take() {
            let _ = worker.join();
        }
        if let Some((decoder, stop)) = result.decoder {
            self.decoder = Some(decoder);
            self.decoder_stop = Some(stop);
        }
        if let Some(err) = result.error {
            send_event(
                &self.channels.events_tx,
                &self.channels.events_rx,
                Event::Error(err),
            );
        }
    }

    /// Остановить движок.
    ///
    /// Не блокирует UI-поток (INV-4): команда уходит неблокирующе, поток
    /// декодера останавливается по флагам. Поток присоединяется в
    /// [`Drop`], то есть при выходе из приложения.
    ///
    /// Команда уходит в канал **до** сброса флагов: иначе декодер-поток может
    /// выйти по флагу, не разобрав команду, и событие `StateChanged(Stopped)`
    /// не сформируется вовсе — вызывающий не узнает, что остановка состоялась.
    pub fn stop(&mut self) {
        let _ = self.channels.commands_tx.try_send(Command::Stop);
        self.channels.running.store(false, Ordering::Relaxed);
        if let Some(stop) = &self.decoder_stop {
            stop.store(true, Ordering::Relaxed);
        }
        // Смена устройства отменяется: воркер должен закончиться быстро,
        // иначе он продолжит трогать устройство после остановки движка.
        self.switch_cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
        // Воркер смены устройства присоединяется: поток не остаётся
        // отсоединённым после уничтожения движка. Присоединение не
        // блокирует надолго — воркер отменён флагом и заканчивается быстро.
        if let Some(worker) = self.switch_worker.take() {
            let _ = worker.join();
        }
        // Если воркер успел запустить новый декодер-поток до `stop()`,
        // подхватываем его handle и тоже останавливаем и присоединяем.
        self.take_switch_result();
        if let Some(stop) = &self.decoder_stop {
            stop.store(true, Ordering::Release);
        }
        if let Some(decoder) = self.decoder.take() {
            let _ = decoder.join();
        }
    }
}

/// Результат смены устройства: воркер вернул новый декодер-поток или ошибку.
#[derive(Debug)]
struct SwitchResult {
    /// Новый декодер-поток и его флаг остановки.
    decoder: Option<(JoinHandle<()>, Arc<AtomicBool>)>,
    /// Ошибка: устройство открыть не удалось.
    error: Option<AudioError>,
}

/// Смена устройства вывода: выполняется в отдельном потоке.
///
/// UI-поток не ждёт открытия устройства (INV-4), поэтому и пауза между
/// попытками, и перезапуск декодер-потока живут здесь.
///
/// `cancel` — флаг отмены: его снимает [`Engine::stop`]. Отменённая смена
/// не трогает устройство и заканчивается быстро — иначе поток воркера
/// продолжал бы жить после уничтожения движка.
// Восемь аргументов — части одного контекста смены (каналы, прежний поток,
// цель, точка восстановления, отмена и фабрика бэкендов); структура-обёртка
// только раздувает вызов из [`Engine::set_output`].
#[allow(clippy::too_many_arguments)]
fn switch_worker(
    channels: Channels,
    old_decoder: Option<JoinHandle<()>>,
    old_stop: Option<Arc<AtomicBool>>,
    device: Option<String>,
    source: Option<TrackSource>,
    position: Duration,
    expected_load_gen: u64,
    cancel: Arc<AtomicBool>,
    factory: BackendFactory,
) -> SwitchResult {
    // 1. Остановить прежний поток и дождаться его завершения.
    //    Команда `Stop` уходит в канал только если прежний поток жив:
    //    при автовосстановлении после мёртвого декодера её никто не заберёт,
    //    и она осталась бы в канале для нового потока.
    if old_decoder.is_some() && channels.decoder_alive.load(Ordering::Acquire) {
        let _ = channels.commands_tx.try_send(Command::Stop);
    }
    if let Some(stop) = &old_stop {
        stop.store(true, Ordering::Release);
    }
    if let Some(decoder) = old_decoder {
        let _ = decoder.join();
    }
    // 2. Дождаться устройства: до трёх попыток с паузой 200 мс
    //    (`docs/04-audio.md`, §4).
    let is_cancelled = || cancel.load(Ordering::Relaxed);
    let (backend, failed) = match with_device_retries(
        || {
            let backend = factory.backend(device.clone());
            if backend.is_available() {
                Ok(backend)
            } else {
                Err(AudioError::DeviceUnavailable)
            }
        },
        is_cancelled,
    ) {
        Ok(backend) => (backend, None),
        Err(error) => {
            if is_cancelled() {
                // Смена отменена: устройство не трогаем.
                return cancelled();
            }
            // Устройство не появилось: сообщаем об ошибке и возвращаемся
            // к устройству по умолчанию — движок остаётся рабочим.
            tracing::warn!("устройство вывода недоступно, попытки исчерпаны");
            (factory.backend(None), Some(error))
        }
    };
    // 3. Новый декодер-поток. После отмены устройство не трогаем.
    if cancel.load(Ordering::Relaxed) {
        return cancelled();
    }
    let (decoder, stop) = match spawn_decoder(backend, &channels) {
        Ok(pair) => pair,
        Err(err) => {
            return SwitchResult {
                decoder: None,
                error: Some(err),
            };
        }
    };
    // 4. Восстановить трек: только если за время переключения пользователь не
    //    прислал более свежий `Load` (иначе старый трек перебил бы новый).
    if let Some(source) = source
        && channels.load_gen.load(Ordering::Acquire) == expected_load_gen
    {
        let _ = channels
            .commands_tx
            .try_send(Command::Load { source, position });
    }
    SwitchResult {
        decoder: Some((decoder, stop)),
        error: failed,
    }
}

/// Результат отменённой смены: устройство не тронуто, ошибки нет.
fn cancelled() -> SwitchResult {
    SwitchResult {
        decoder: None,
        error: None,
    }
}

/// Повторить операцию с устройством: до [`DEVICE_ATTEMPTS`] попыток с паузой
/// [`DEVICE_RETRY_PAUSE`] между ними (`docs/04-audio.md`, §4).
///
/// Одна политика на все открытия устройства — при старте потока и при смене
/// устройства: «сейчас не открылось» ещё не значит «не откроется никогда».
/// `cancelled` проверяется перед попыткой и между частями паузы: отмена не
/// должна ждать паузу целиком. Последняя ошибка возвращается вызывающему
/// коду — он решает, сообщать ли о ней.
fn with_device_retries<T>(
    mut attempt: impl FnMut() -> Result<T, AudioError>,
    cancelled: impl Fn() -> bool,
) -> Result<T, AudioError> {
    let mut last = AudioError::DeviceUnavailable;
    for number in 1..=DEVICE_ATTEMPTS {
        match attempt() {
            Ok(value) => return Ok(value),
            Err(error) => {
                last = error;
                if number >= DEVICE_ATTEMPTS {
                    break;
                }
                if cancelled() {
                    // Останавливающийся движок не ждёт устройство: попытки
                    // прекращаются. Первая попытка — всегда: поток обязан
                    // открыть устройство и войти в цикл, иначе команда
                    // `Stop`, пришедшая до его запуска, останется
                    // неразобранной.
                    return Err(last);
                }
                tracing::warn!("устройство вывода недоступно, попытка {number}");
                wait_retry_pause(&cancelled);
            }
        }
    }
    Err(last)
}

/// Пауза между попытками открытия, частями по [`DEVICE_RETRY_SLICE`].
fn wait_retry_pause(cancelled: &impl Fn() -> bool) {
    let slices = (DEVICE_RETRY_PAUSE.as_millis() / DEVICE_RETRY_SLICE.as_millis()) as u32;
    for _ in 0..slices {
        if cancelled() {
            return;
        }
        std::thread::sleep(DEVICE_RETRY_SLICE);
    }
}

/// Запустить декодер-поток.
///
/// Поток забирает копию приёмника команд на время своей жизни и возвращает
/// её при остановке: канал команд живёт в движке, поэтому перезапуск потока
/// его не рвёт (команда восстановления трека не теряется).
fn spawn_decoder(
    backend: Box<dyn OutputBackend>,
    channels: &Channels,
) -> Result<(JoinHandle<()>, Arc<AtomicBool>), AudioError> {
    // Ставим флаг живости заранее, чтобы после подхвата нового потока из
    // `switch_worker` команды не отвергались до старта `decoder_loop`.
    channels.decoder_alive.store(true, Ordering::Release);
    let stop = Arc::new(AtomicBool::new(false));
    let context = decoder_context(channels, Arc::clone(&stop));
    let handle = std::thread::Builder::new()
        .name("gladplayer-decoder".to_owned())
        .spawn(move || {
            decoder_loop(context, backend);
        })
        .map_err(|err| {
            channels.decoder_alive.store(false, Ordering::Release);
            AudioError::Device(err.to_string())
        })?;
    Ok((handle, stop))
}

/// Собрать контекст декодер-потока из каналов движка.
///
/// Отдельная функция — чтобы `spawn_decoder` и тесты собирали контекст
/// одинаково.
fn decoder_context(channels: &Channels, stop: Arc<AtomicBool>) -> DecoderContext {
    DecoderContext {
        commands: channels.commands_rx.clone(),
        events: channels.events_tx.clone(),
        events_in: channels.events_rx.clone(),
        running: Arc::clone(&channels.running),
        stop,
        position_us: Arc::clone(&channels.position_us),
        track_position_us: Arc::clone(&channels.track_position_us),
        decoder_alive: Arc::clone(&channels.decoder_alive),
        eq: Arc::clone(&channels.eq),
        resampler_fast: Arc::clone(&channels.resampler_fast),
        gapless: Arc::clone(&channels.gapless),
        volume_bits: Arc::clone(&channels.volume_bits),
        spectrum_enabled: Arc::clone(&channels.spectrum_enabled),
    }
}

/// Всё, что нужно декодер-потоку.
struct DecoderContext {
    /// Приёмник команд.
    commands: Receiver<Command>,
    /// Отправитель событий.
    events: Sender<Event>,
    /// Приёмник событий: нужен, чтобы вытеснять самое старое событие.
    events_in: Receiver<Event>,
    /// Глобальный флаг остановки.
    running: Arc<AtomicBool>,
    /// Флаг остановки этого потока: его снимает смена устройства.
    stop: Arc<AtomicBool>,
    /// Отчётная позиция в микросекундах: общий счётчик с движком.
    position_us: Arc<AtomicU64>,
    /// Позиция звука внутри трека в микросекундах.
    track_position_us: Arc<AtomicU64>,
    /// Жив ли декодер-поток: ставит и снимает сам поток.
    decoder_alive: Arc<AtomicBool>,
    /// Параметры эквалайзера: ручка движка, читает колбэк.
    eq: Arc<EqShared>,
    /// Правила воспроизведения для следующих треков (M5-R9): ручки каналов.
    resampler_fast: Arc<AtomicBool>,
    gapless: Arc<AtomicBool>,
    /// Сохранённая громкость (биты `f32`) для инициализации микшера.
    volume_bits: Arc<AtomicU32>,
    /// Сохранённое состояние спектра для инициализации анализатора.
    spectrum_enabled: Arc<AtomicBool>,
}

/// Состояние декодер-потока.
struct DecoderState {
    decoder: Box<dyn TrackDecoder>,
    transport: Transport,
    /// Блок, который не поместился в кольцо: ждёт свободного места.
    pending: Vec<f32>,
    /// Точка отсчёта позиции: с неё считается позиция в отчёте.
    ///
    /// Обычная загрузка трека начинается с нуля, при смене устройства сюда
    /// попадает сохранённая позиция (`docs/04-audio.md`, §4), а при точной
    /// перемотке — цель перемотки (§2).
    position_base: Duration,
    /// Декодер следующего трека: его кадры готовятся в кольце pre-roll.
    next: Option<Box<dyn TrackDecoder>>,
    /// Блок pre-roll, который не поместился в кольцо pre-roll: ждёт
    /// свободного места целиком (`docs/04-audio.md`, §5).
    prefill_pending: Vec<f32>,
    /// Источник следующего трека исчерпан: в кольце pre-roll всё, что у него
    /// есть. После перехода становится концом текущего трека.
    next_eof: bool,
    /// Источник текущего трека исчерпан: новых кадров не будет. Конец трека
    /// наступает, когда кольцо опустеет (`docs/04-audio.md`, §2).
    source_eof: bool,
    /// Событие «трек доигран» по текущему треку уже отправлено.
    ended_sent: bool,
    /// Следующий трек, пришедший, когда переход уже начался: он ждёт места
    /// в кольце pre-roll и готовится после перехода.
    deferred_next: Option<Box<dyn TrackDecoder>>,
    /// Кольцо pre-roll начали наполнять заново: флаги кольца сброшены, а
    /// прежние кадры выброшены.
    prefill_started: bool,
    /// Отложенный запрос `Prefetch`, пришедший во время `Transport::Loading`.
    ///
    /// Файл следующего трека открывается и декодируется только после того, как
    /// текущий трек начал играть: двойной клик не ждёт открытия двух файлов и
    /// создания двух ресемплеров подряд.
    pending_prefetch: Option<TrackSource>,
}

/// Состояние, общее для декодер-потока, RT-колбэка и движка.
struct Shared {
    /// Микшер: громкость, mute, лимитер.
    mixer: Arc<Mixer>,
    /// Параметры эквалайзера: публикует движок, читает колбэк.
    eq: Arc<EqShared>,
    /// Сколько кадров выведено в устройство.
    played: Arc<AtomicU64>,
    /// Счётчик пересчётов коэффициентов эквалайзера: диагностика профиля
    /// INV-3 (пересчёт должен попадать в окно измерения).
    eq_recalcs: Arc<AtomicU32>,
    /// Счётчик голоданий кольца.
    underruns: UnderrunCounter,
    /// Режим кольца в колбэке: `RING_HOLD` или `RING_PLAY`.
    mode: Arc<AtomicU8>,
    /// Поколение запрошенного сброса кольца.
    flush_gen: Arc<AtomicU64>,
    /// Поколение выполненного сброса кольца.
    flushed_gen: Arc<AtomicU64>,
    /// Частота потока вывода: по ней декодер считает ресемплер.
    output_rate: u32,
    /// Отчётная позиция в микросекундах: общий счётчик с движком.
    position_us: Arc<AtomicU64>,
    /// Позиция звука внутри трека в микросекундах.
    track_position_us: Arc<AtomicU64>,
    /// Конец источника по кольцам: индекс 0 — основное кольцо, 1 — pre-roll.
    ///
    /// Флаг ставит декодер-поток, читает колбэк (INV-3: без блокировок).
    /// Флагов два, а не один: кольцо, из которого читает колбэк, и кольцо,
    /// в которое пишет декодер, на переходе разные — с одним флагом конец
    /// одного трека стирал бы конец другого (`docs/04-audio.md`, §5).
    eof: [Arc<AtomicBool>; 2],
    /// Готовность pre-roll по кольцам: индекс кольца, в котором подготовлен
    /// следующий трек.
    ///
    /// Флагов два по той же причине, что и у `eof`: `Prefetch` следующего
    /// трека приходит, пока переход на pre-roll ещё не состоялся, и общий
    /// флаг сбросил бы готовность уже начатого перехода.
    ready: [Arc<AtomicBool>; 2],
    /// Индекс кольца, из которого читает колбэк: 0 — текущий трек,
    /// 1 — pre-roll. После перехода роли колец меняются.
    active: Arc<AtomicUsize>,
    /// Поколение запрошенного сброса кольца pre-roll.
    ///
    /// Кольцо pre-roll наполняет декодер-поток, а освобождает колбэк: писать
    /// в кольцо и читать из него одновременно нельзя (`rtrb` — кольцо с одним
    /// писателем и одним читателем). Поэтому сброс просит декодер, а
    /// выполняет колбэк.
    prefill_flush_gen: Arc<AtomicU64>,
    /// Поколение выполненного сброса кольца pre-roll.
    prefill_flushed_gen: Arc<AtomicU64>,
    /// Правила воспроизведения для следующих треков (M5-R9): те же атомики,
    /// что и в каналах — публикует движок, читает декодер при открытии.
    resampler_fast: Arc<AtomicBool>,
    gapless: Arc<AtomicBool>,
}

impl Shared {
    /// Запросить сброс кольца: колбэк опустошит его и подтвердит выполнение.
    fn request_flush(&self) {
        self.flush_gen.fetch_add(1, Ordering::AcqRel);
    }

    /// Сброс кольца выполнен.
    fn flushed(&self) -> bool {
        self.flushed_gen.load(Ordering::Acquire) == self.flush_gen.load(Ordering::Acquire)
    }

    /// Запросить сброс кольца pre-roll: колбэк освободит его от кадров
    /// прежнего следующего трека.
    ///
    /// Сброс нужен, когда приложение меняет выбор: `Prefetch` с другим
    /// треком должен готовиться с начала, иначе в переход попали бы кадры
    /// трека, который уже не должен играть (`docs/04-audio.md`, §2).
    fn request_prefill_flush(&self) {
        self.prefill_flush_gen.fetch_add(1, Ordering::AcqRel);
    }

    /// Сброс кольца pre-roll выполнен.
    fn prefill_flushed(&self) -> bool {
        self.prefill_flushed_gen.load(Ordering::Acquire)
            == self.prefill_flush_gen.load(Ordering::Acquire)
    }
}

/// Анализатор спектра в декодер-потоке и признак его включения.
///
/// Живёт вне `DecoderState`: команда `SetSpectrum` действует и до загрузки
/// трека, а при выключении анализатор освобождается (D8).
struct SpectrumFeed {
    /// Включён ли спектр последней командой `SetSpectrum`.
    enabled: bool,
    /// Анализатор; `None` — выключен и освобождён.
    analyzer: Option<SpectrumAnalyzer>,
}

impl SpectrumFeed {
    /// Выключенный анализатор.
    fn new() -> Self {
        Self {
            enabled: false,
            analyzer: None,
        }
    }

    /// Применить команду `SetSpectrum`: создать/сбросить или освободить.
    fn set_enabled(&mut self, enabled: bool, sample_rate: u32) {
        self.enabled = enabled;
        if enabled {
            match self.analyzer.as_mut() {
                Some(analyzer) => analyzer.reset(),
                None => self.analyzer = Some(SpectrumAnalyzer::new(sample_rate)),
            }
        } else {
            self.analyzer = None;
        }
    }

    /// Сбросить буфер и сглаживание при загрузке, перемотке и остановке.
    fn reset(&mut self) {
        if let Some(analyzer) = self.analyzer.as_mut() {
            analyzer.reset();
        }
    }

    /// Подать кадры текущего трека (не больше интервала за вызов).
    ///
    /// Темп событий задаёт сам анализатор — один расчёт на интервал
    /// `rate / 30` сэмплов (`RATE_HZ`), то есть ≈ 30 Гц.
    fn push(&mut self, frames: &[f32], channels: usize) -> Option<[f32; SPECTRUM_BINS]> {
        if !self.enabled {
            return None;
        }
        self.analyzer.as_mut()?.push(frames, channels)
    }
}

/// RAII-страж живости декодер-потока: гарантированно снимает флаг при любом
/// выходе из `decoder_loop`, включая раскрутку паники.
struct AliveGuard(Arc<AtomicBool>);

impl Drop for AliveGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Главный цикл декодер-потока.
fn decoder_loop(context: DecoderContext, mut backend: Box<dyn OutputBackend>) {
    let DecoderContext {
        commands,
        events,
        events_in,
        running,
        stop,
        position_us,
        track_position_us,
        decoder_alive,
        eq,
        resampler_fast,
        gapless,
        volume_bits,
        spectrum_enabled,
    } = context;
    // Пока поток жив, команды принимаются. Страж снимет флаг при любом выходе.
    decoder_alive.store(true, Ordering::Release);
    let _alive_guard = AliveGuard(decoder_alive);
    // Устройство может быть занято или ещё появляться: и частота, и поток
    // открываются с повторными попытками — та же политика, что при смене
    // устройства (`docs/04-audio.md`, §4). Без повторов один неудачный момент
    // запуска лишал бы приложение звука до перезапуска.
    let cancelled = || stop.load(Ordering::Relaxed) || !running.load(Ordering::Relaxed);
    let sample_rate = match with_device_retries(|| backend.output_sample_rate(), cancelled) {
        Ok(rate) if rate > 0 => rate,
        Ok(_) => {
            if !cancelled() {
                send_event(
                    &events,
                    &events_in,
                    Event::Error(AudioError::Device(
                        "устройство вернуло нулевую частоту дискретизации".to_owned(),
                    )),
                );
            }
            return;
        }
        Err(err) => {
            if !cancelled() {
                // Движок жив: устройство так и не открылось — сообщаем.
                send_event(&events, &events_in, Event::Error(err));
            }
            return;
        }
    };
    let spec = StreamSpec {
        sample_rate,
        channels: OUTPUT_CHANNELS,
    };
    let channels = usize::from(spec.channels);
    let started = Instant::now();
    // Кольца и колбэк строятся на каждой попытке: `open` забирает замыкание
    // рендера себе, и после неудачи его нужно собрать заново. Общее с движком
    // (счётчики позиции, эквалайзер) переиспользуется, локальное — создаётся.
    let opened = with_device_retries(
        || {
            let (producer, consumer) = RingProducer::new(channels);
            // Второе кольцо — pre-roll следующего трека (`docs/04-audio.md`, §5).
            let (prefill_producer, prefill_consumer) = RingProducer::new(channels);

            let mixer = Arc::new(Mixer::new(channels));
            mixer.set_volume(f32::from_bits(volume_bits.load(Ordering::Acquire)));

            let shared = Shared {
                mixer,
                // Ручка параметров эквалайзера — из контекста декодер-потока,
                // а тот — из каналов движка: одна ручка на движок, поэтому
                // опубликованные значения переживают смену устройства вывода
                // (`docs/04-audio.md`, §7).
                eq: Arc::clone(&eq),
                played: Arc::new(AtomicU64::new(0)),
                eq_recalcs: Arc::new(AtomicU32::new(0)),
                underruns: consumer.underruns().clone(),
                mode: Arc::new(AtomicU8::new(RING_HOLD)),
                flush_gen: Arc::new(AtomicU64::new(0)),
                flushed_gen: Arc::new(AtomicU64::new(0)),
                output_rate: sample_rate,
                position_us: Arc::clone(&position_us),
                track_position_us: Arc::clone(&track_position_us),
                eof: [
                    Arc::new(AtomicBool::new(false)),
                    Arc::new(AtomicBool::new(false)),
                ],
                ready: [
                    Arc::new(AtomicBool::new(false)),
                    Arc::new(AtomicBool::new(false)),
                ],
                prefill_flush_gen: Arc::new(AtomicU64::new(0)),
                prefill_flushed_gen: Arc::new(AtomicU64::new(0)),
                active: Arc::new(AtomicUsize::new(0)),
                // Правила воспроизведения: те же атомики каналов — публикует
                // движок, декодер читает при открытии трека (M5-R9).
                resampler_fast: Arc::clone(&resampler_fast),
                gapless: Arc::clone(&gapless),
            };
            let render = build_render(consumer, prefill_consumer, &shared, channels);
            backend
                .open(spec, render)
                .map(|handle| (handle, shared, producer, prefill_producer))
        },
        cancelled,
    );
    let (mut render_handle, shared, mut producer, mut prefill_producer) = match opened {
        Ok(parts) => parts,
        Err(err) => {
            if !cancelled() {
                send_event(&events, &events_in, Event::Error(err));
            }
            return;
        }
    };
    // Длительность открытия — в лог: медленное открытие устройства тормозит
    // первый запуск воспроизведения, и без замера его не найти.
    tracing::info!("устройство вывода открыто за {:?}", started.elapsed());

    // Сколько кадров декодировано и записано в кольцо.
    let decoded = AtomicU64::new(0);
    // Кольцо, в которое декодер пишет текущий трек: 0 — основное,
    // 1 — pre-roll. После перехода роли колец меняются.
    let mut write_ring = 0usize;

    let mut state: Option<DecoderState> = None;
    let mut spectrum = SpectrumFeed::new();
    if spectrum_enabled.load(Ordering::Acquire) {
        spectrum.set_enabled(true, sample_rate);
    }
    let mut last_position = Instant::now();
    let mut last_underrun = Instant::now();

    loop {
        // 1. Команды — без блокировки. Разбор идёт **до** проверки флагов:
        //    команда, поставленная в очередь, не должна остаться
        //    непрочитанной, когда поток выходит по флагу «пора остановиться».
        while let Ok(command) = commands.try_recv() {
            apply(
                command,
                &mut state,
                &mut write_ring,
                &decoded,
                &mut spectrum,
                &shared,
                &events,
                &events_in,
            );
        }
        if !running.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
            break;
        }

        // 2. Декодирование — пока кольцо не заполнено. Пока кольцо не сброшено
        //    декодировать нельзя: в кольце может лежать хвост прошлого трека.
        let mut loading_progress = false;
        if shared.flushed() {
            // 2a. Текущий трек — в своё кольцо с приоритетом перед pre-roll:
            //     во время старта трек обязан добрать `PREFILL_FRAMES` первым.
            {
                let current = if write_ring == 0 {
                    &mut producer
                } else {
                    &mut prefill_producer
                };
                loading_progress = decode_step(
                    &mut state,
                    current,
                    &decoded,
                    channels,
                    &mut spectrum,
                    &shared,
                    &events,
                    &events_in,
                );
            }
            // Как только текущий трек начал играть (или кончился раньше
            // prefill), открываем отложенный `Prefetch` следующего трека.
            let ready_for_prefetch = state.as_ref().is_some_and(|current| {
                current.transport != Transport::Loading || current.source_eof
            });
            if ready_for_prefetch {
                let pending_source = state
                    .as_mut()
                    .and_then(|current| current.pending_prefetch.take());
                if let Some(source) = pending_source {
                    apply_prefetch(source, &mut state, &shared, &events, &events_in);
                }
                // 2b. Pre-roll следующего трека: кольцо заполняется, когда
                //     текущий уже играет и роли колец совпали — иначе в кольцо,
                //     из которого ещё читает колбэк, попал бы начальный кусок
                //     следующего трека.
                let active = shared.active.load(Ordering::Acquire);
                if active == write_ring {
                    let prefill = if write_ring == 0 {
                        &mut prefill_producer
                    } else {
                        &mut producer
                    };
                    fill_prefill(
                        &mut state,
                        prefill,
                        channels,
                        &shared,
                        1 - active,
                        &events,
                        &events_in,
                    );
                }
            }
            // Источник текущего трека исчерпан: Release гарантирует, что все
            // последние кадры видны в кольце до чтения `eof == true` колбэком.
            if state.as_ref().is_some_and(|current| current.source_eof) {
                shared.eof[write_ring].store(true, Ordering::Release);
            }
            // 2c. Конец трека — по факту: когда кольцо уходящего трека
            //     опустело, а значит его кадры дошли до устройства.
            //     При активном gapless-переходе единственным писателем `active`
            //     является RT-колбэк: декодер ждёт `active != write_ring`, чтобы
            //     не снять `eof[write_ring]` раньше колбэка и не пропустить
            //     сброс EQ на точной границе блока.
            let finished = state
                .as_ref()
                .is_some_and(|current| current.source_eof && !current.ended_sent);
            if finished {
                let in_ring = frames_used(write_ring, &producer, &prefill_producer);
                let never_started = state
                    .as_ref()
                    .is_some_and(|current| current.transport == Transport::Loading);
                let ready = shared.ready[1 - write_ring].load(Ordering::Acquire);
                let has_next = state.as_ref().is_some_and(|current| current.next.is_some());
                let switched_by_rt = shared.active.load(Ordering::Acquire) != write_ring;
                let can_finish = if ready && has_next && !never_started {
                    in_ring == 0 && switched_by_rt
                } else {
                    in_ring == 0 || never_started
                };
                if can_finish {
                    if let Some(current) = state.as_mut() {
                        current.ended_sent = true;
                    }
                    send_event(
                        &events,
                        &events_in,
                        Event::TrackEnded {
                            reason: EndReason::Eof,
                        },
                    );
                    if ready && has_next {
                        // Переход: следующий трек становится текущим, кольца
                        // меняются ролями.
                        if let Some(info) = switch_to_prefill(
                            &mut state,
                            &mut write_ring,
                            &decoded,
                            &producer,
                            &prefill_producer,
                            &shared,
                        ) {
                            // Новый трек: сглаживание и кольцо анализатора
                            // начинаются заново (D8).
                            spectrum.reset();
                            // Событие загрузки — на каждый трек: и при явной
                            // загрузке, и при авто-переходе. Без него
                            // длительность и кодек в интерфейсе остались бы
                            // от прежнего трека (`docs/04-audio.md`, §5).
                            send_event(
                                &events,
                                &events_in,
                                Event::Loaded {
                                    duration: info.duration,
                                    sample_rate: info.sample_rate,
                                    channels: OUTPUT_CHANNELS as u8,
                                    codec: info.codec,
                                },
                            );
                        }
                    } else {
                        // Следующего трека нет: движок встаёт — приложение
                        // пришлёт `Load` (`docs/04-audio.md`, §10).
                        if let Some(current) = state.as_mut() {
                            current.transport = Transport::Stopped;
                        }
                        shared.mode.store(RING_HOLD, Ordering::Release);
                        send_event(&events, &events_in, Event::StateChanged(Transport::Stopped));
                    }
                }
            }
        }

        // 3. Позиция — 20 Гц.
        if last_position.elapsed() >= POSITION_RATE {
            last_position = Instant::now();
            // Позиция: `frames_decoded - frames_in_ring` (docs/04-audio.md, §2).
            // В счёт идёт то кольцо, в которое пишет декодер: после перехода
            // это бывшее pre-roll.
            let in_ring = frames_used(write_ring, &producer, &prefill_producer) as u64;
            let frames = decoded.load(Ordering::Relaxed).saturating_sub(in_ring);
            let elapsed = Duration::from_secs_f64(frames as f64 / f64::from(spec.sample_rate));
            // Точка отсчёта: при смене устройства позиция переносится в новый
            // поток (`docs/04-audio.md`, §4).
            let base = state
                .as_ref()
                .map_or(Duration::ZERO, |current| current.position_base);
            let position = base.saturating_add(elapsed);
            position_us.store(position.as_micros() as u64, Ordering::Relaxed);
            // Позиция звука внутри трека: кадры от начала файла. При продолжении
            // с сохранённой точки к времени от точки возобновления добавляется
            // сама точка — иначе тик затирал бы её значением от нуля.
            track_position_us.store(position.as_micros() as u64, Ordering::Relaxed);
            send_event(&events, &events_in, Event::Position(position));
        }

        // 4. Счётчик underrun — раз в секунду (docs/04-audio.md, §5).
        if last_underrun.elapsed() >= UNDERRUN_RATE {
            last_underrun = Instant::now();
            let count = shared.underruns.get();
            if count > 0 {
                send_event(&events, &events_in, Event::Underrun { count });
            }
            // Ошибки вывода: колбэк драйвера их только считает (INV-3), лог
            // пишется здесь, из обычного потока.
            let errors = backend.take_output_errors();
            if errors > 0 {
                tracing::warn!("ошибка вывода устройства: {errors}");
                send_event(
                    &events,
                    &events_in,
                    Event::Error(AudioError::Device(format!(
                        "ошибка вывода устройства: {errors}"
                    ))),
                );
            }
        }

        // 5. Пауза между итерациями: декодер-поток не крутится вхолостую.
        //    Пока текущий трек набирает prefill и делает прогресс, паузу не
        //    берём — заполняем кольцо подряд, без лишних задержек `IDLE_WAIT`.
        if loading_progress
            && state.as_ref().is_some_and(|current| {
                current.transport == Transport::Loading
                    && current.pending.is_empty()
                    && !current.source_eof
            })
        {
            continue;
        }
        //    Ждём команду в канале команд с таймаутом `IDLE_WAIT` (2 мс):
        //    таймаут нужен, чтобы вовремя проверить флаг «пора остановиться»
        //    (docs/03-architecture.md, §2).
        match commands.recv_timeout(IDLE_WAIT) {
            Ok(command) => apply(
                command,
                &mut state,
                &mut write_ring,
                &decoded,
                &mut spectrum,
                &shared,
                &events,
                &events_in,
            ),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    // Финальный разбор команд: команда, пришедшая перед выходом потока, не
    // должна потеряться — иначе событие `StateChanged(Stopped)` не придёт.
    while let Ok(command) = commands.try_recv() {
        apply(
            command,
            &mut state,
            &mut write_ring,
            &decoded,
            &mut spectrum,
            &shared,
            &events,
            &events_in,
        );
    }

    render_handle.stop();
    // Страж `_alive_guard` снимет `decoder_alive` при выходе из функции.
}

/// Собрать RT-колбэк: чтение кольца, сведение и счётчики.
///
/// Колбэк не аллоцирует, не блокируется и не логирует (INV-3): буфер
/// выделен здесь, до колбэка, а в пути — только атомики и кольцо.
///
/// Отдельная функция — чтобы профиль аллокаций (`dhat`) измерял ровно тот
/// колбэк, который отдаётся драйверу.
fn build_render(
    mut consumer: RingConsumer,
    mut prefill_consumer: RingConsumer,
    shared: &Shared,
    channels: usize,
) -> RenderFn {
    // Перемеженный буфер выделяется здесь, до колбэка: внутри колбэка
    // аллокаций быть не должно (INV-3).
    let mut interleaved = vec![0.0_f32; MAX_BLOCK_FRAMES * channels];
    let render_mixer = Arc::clone(&shared.mixer);
    let render_eq = Arc::clone(&shared.eq);
    // Процессор эквалайзера живёт в замыкании: состояние фильтров переживает
    // вызовы, аллокаций внутри нет (INV-3).
    let mut eq = EqProcessor::new(shared.output_rate as f32);
    let mut eq_values = EqValues::default();
    let mut eq_cached = EqValues::default();
    let mut eq_reset = render_eq.reset_gen();
    let render_eq_recalcs = Arc::clone(&shared.eq_recalcs);
    let render_played = Arc::clone(&shared.played);
    let render_underruns = shared.underruns.clone();
    let render_mode = Arc::clone(&shared.mode);
    let render_flush = Arc::clone(&shared.flush_gen);
    let render_flushed = Arc::clone(&shared.flushed_gen);
    let render_prefill_flush = Arc::clone(&shared.prefill_flush_gen);
    let render_prefill_flushed = Arc::clone(&shared.prefill_flushed_gen);
    let render_eof = [Arc::clone(&shared.eof[0]), Arc::clone(&shared.eof[1])];
    let render_ready = [Arc::clone(&shared.ready[0]), Arc::clone(&shared.ready[1])];
    let render_active = Arc::clone(&shared.active);
    Box::new(move |out: &mut [f32]| {
        // Сброс кольца по запросу декодера: хвост прошлого трека — вон.
        let want = render_flush.load(Ordering::Acquire);
        if want != render_flushed.load(Ordering::Acquire) {
            consumer.flush();
            prefill_consumer.flush();
            render_flushed.store(want, Ordering::Release);
            // Общий сброс освободил и кольцо pre-roll: отдельный запрос
            // считаем выполненным, иначе декодер ждал бы его зря.
            render_prefill_flushed.store(
                render_prefill_flush.load(Ordering::Acquire),
                Ordering::Release,
            );
            out.fill(0.0);
            return;
        }
        // Сброс кольца pre-roll: прежний следующий трек больше не играет, и
        // его кадры не должны попасть в переход. Тишины здесь нет: текущий
        // трек играет.
        //
        // Сбрасывается кольцо, из которого колбэк **не** читает: после смены
        // ролей pre-roll — это не то же кольцо, что было им до перехода.
        // Сброс по физическому индексу попадал бы в кольцо текущего трека, и
        // его начало терялось бы на стыке.
        let want = render_prefill_flush.load(Ordering::Acquire);
        if want != render_prefill_flushed.load(Ordering::Acquire) {
            if render_active.load(Ordering::Relaxed) == 0 {
                prefill_consumer.flush();
            } else {
                consumer.flush();
            }
            render_prefill_flushed.store(want, Ordering::Release);
        }
        if render_mode.load(Ordering::Acquire) != RING_PLAY {
            // Кольцо не трогаем: идёт prefill или пауза.
            out.fill(0.0);
            return;
        }
        let frames = (out.len() / channels).min(MAX_BLOCK_FRAMES);
        let mut active = render_active.load(Ordering::Acquire);
        let mut read = read_ring(
            &mut consumer,
            &mut prefill_consumer,
            active,
            &mut interleaved[..frames * channels],
        );
        // Кольцо текущего трека опустело, конец трека подтверждён, а pre-roll
        // готов — переходим на следующий трек без разрыва (спека M1, §8).
        //
        // Сначала делаем повторное чтение старого кольца после Acquire-чтения
        // `eof == true`: декодер кладёт последние кадры строго до Release-записи
        // `eof`, поэтому повторное чтение гарантирует, что хвост трека не будет
        // брошен в кольце при гонке.
        let mut ended = false;
        let mut boundary: Option<usize> = None;
        if read < frames && render_eof[active].load(Ordering::Acquire) {
            read += read_ring(
                &mut consumer,
                &mut prefill_consumer,
                active,
                &mut interleaved[read * channels..frames * channels],
            );
            if read < frames {
                if render_ready[1 - active].load(Ordering::Acquire) {
                    let tail = read;
                    active = 1 - active;
                    render_active.store(active, Ordering::Release);
                    boundary = Some(tail);
                    read += read_ring(
                        &mut consumer,
                        &mut prefill_consumer,
                        active,
                        &mut interleaved[tail * channels..frames * channels],
                    );
                    if read < frames && render_eof[active].load(Ordering::Acquire) {
                        read += read_ring(
                            &mut consumer,
                            &mut prefill_consumer,
                            active,
                            &mut interleaved[read * channels..frames * channels],
                        );
                        if read < frames {
                            // Следующего трека нет: тишина — это не голодание.
                            ended = true;
                        }
                    }
                } else {
                    // Трек доигран, а следующего нет: тишина — не голодание.
                    ended = true;
                }
            }
        }
        if read < frames && !ended {
            // Кольцо не дало кадров — считаем голодание (INV-3: без логов).
            render_underruns.add((frames - read) as u64);
        }
        // Параметры эквалайзера: чтение без блокировок (INV-3).
        // Сброс состояния — по поколению: движок увеличивает счётчик вместе с
        // запросом очистки кольца, и обнуление случается до первого кадра блока.
        let generation = render_eq.reset_gen();
        if generation != eq_reset {
            eq.reset();
            eq_reset = generation;
        }
        if render_eq.read(&mut eq_values) && eq_values != eq_cached {
            eq.set_bands(&EqBands {
                enabled: eq_values.enabled,
                preamp_db: eq_values.preamp_db,
                bands: eq_values.bands,
            });
            eq_cached = eq_values;
            // Пересчёт посчитан: профиль INV-3 требует, чтобы он попал в окно
            // измерения (`docs/03-architecture.md`, §5).
            render_eq_recalcs.fetch_add(1, Ordering::Relaxed);
        }
        // DSP между кольцом и микшером (`docs/04-audio.md`, §1).
        //
        // На границе трека блок состоит из двух частей: хвост прежнего трека и
        // начало следующего. Состояние фильтров прежнего трека обнуляется
        // ровно на границе (`docs/04-audio.md`, §7; `docs/03-architecture.md`, §5).
        //
        // Границу знает только колбэк: сброс по поколению пришёл бы в середину трека.
        match boundary {
            Some(tail) => {
                // Прежний трек — со своим состоянием фильтров; на границе
                // состояние обнуляется; следующий трек — с чистым состоянием.
                if tail > 0 {
                    eq.process(&mut interleaved[..tail * channels], tail, channels);
                }
                eq.reset();
                eq.process(
                    &mut interleaved[tail * channels..read * channels],
                    read - tail,
                    channels,
                );
            }
            None => eq.process(&mut interleaved[..read * channels], read, channels),
        }
        render_mixer.mix(&interleaved[..read * channels], read, out);
        render_played.fetch_add(read as u64, Ordering::Relaxed);
    })
}

/// Прочитать кадры из кольца по индексу: 0 — основное, 1 — pre-roll.
fn read_ring(
    consumer: &mut RingConsumer,
    prefill_consumer: &mut RingConsumer,
    ring: usize,
    buffer: &mut [f32],
) -> usize {
    if ring == 0 {
        consumer.read_frames(buffer)
    } else {
        prefill_consumer.read_frames(buffer)
    }
}

/// Сколько кадров лежит в кольце по индексу: 0 — основное, 1 — pre-roll.
fn frames_used(ring: usize, producer: &RingProducer, prefill_producer: &RingProducer) -> usize {
    if ring == 0 {
        producer.frames_used()
    } else {
        prefill_producer.frames_used()
    }
}

/// Декодировать очередной блок и записать его в кольцо.
///
/// Возвращает `true`, если в кольцо удалось дописать кадры (признак прогресса
/// при наборе prefill).
// Восемь аргументов — части одного контекста декодер-потока (состояние,
// кольцо, счётчик, спектр, общий контекст и канал событий); структура-обёртка
// только раздувает сигнатуры вызовов.
#[allow(clippy::too_many_arguments)]
fn decode_step(
    state: &mut Option<DecoderState>,
    producer: &mut RingProducer,
    decoded: &AtomicU64,
    channels: usize,
    spectrum: &mut SpectrumFeed,
    shared: &Shared,
    events: &Sender<Event>,
    events_in: &Receiver<Event>,
) -> bool {
    let Some(current) = state.as_mut() else {
        return false;
    };
    // 1. Хвост прошлого блока, не поместившийся в кольцо.
    let mut written = flush_pending(producer, &mut current.pending, channels);
    decoded.fetch_add(written as u64, Ordering::Relaxed);

    // 2. Prefill: звук начинается, только когда в кольце есть запас кадров.
    maybe_start_playing(current, producer, shared, events, events_in);

    if !current.pending.is_empty() {
        // Кольцо полно — блок уйдёт в кольцо позже.
        return written > 0;
    }
    if current.transport != Transport::Playing && current.transport != Transport::Loading {
        return written > 0;
    }
    if current.source_eof {
        // Источник исчерпан: новых кадров не будет — ждём, пока кольцо
        // допишется. После перемотки флаг сбрасывается, и трек снова
        // играет (`docs/04-audio.md`, §2).
        return written > 0;
    }

    // 3. Новый блок — когда предыдущий ушёл целиком.
    match decode_block(current) {
        Ok(Some(block)) => {
            current.pending = block;
            // Спектр — только для текущего трека (pre-roll в анализатор не
            // попадает): его кадры идут в отдельный `fill_prefill` (D8).
            // Порция не больше интервала `rate / 30`: иначе блок FLAC на
            // 4096 кадров давал бы один расчёт вместо двух-трёх.
            let chunk = (shared.output_rate as usize / SPECTRUM_RATE_HZ as usize).max(1) * channels;
            for part in current.pending.chunks(chunk) {
                if let Some(bins) = spectrum.push(part, channels) {
                    send_event(events, events_in, Event::Spectrum { bins });
                }
            }
            let added = flush_pending(producer, &mut current.pending, channels);
            decoded.fetch_add(added as u64, Ordering::Relaxed);
            written += added;
            // Если блок только что добрал `PREFILL_FRAMES`, переходим в
            // `Playing` сразу, не откладывая до следующей итерации цикла.
            maybe_start_playing(current, producer, shared, events, events_in);
        }
        Ok(None) => {
            // Источник исчерпан: новых кадров не будет. Событие «трек
            // доигран» уходит по факту — когда кольцо опустеет и кадры
            // дойдут до устройства (`docs/04-audio.md`, §2). Раньше оно
            // уходило здесь, и приложение получало «конец трека» и позицию
            // 0:00, пока ещё звучал прежний трек.
            current.source_eof = true;
        }
        Err(err) => {
            send_event(events, events_in, Event::Error(err));
            current.transport = Transport::Stopped;
            shared.mode.store(RING_HOLD, Ordering::Release);
            send_event(events, events_in, Event::StateChanged(Transport::Stopped));
        }
    }
    written > 0
}

/// Перевести состояние из `Loading` в `Playing`, когда в кольце набран запас
/// кадров `PREFILL_FRAMES`.
fn maybe_start_playing(
    current: &mut DecoderState,
    producer: &RingProducer,
    shared: &Shared,
    events: &Sender<Event>,
    events_in: &Receiver<Event>,
) {
    if current.transport == Transport::Loading && producer.frames_used() >= PREFILL_FRAMES {
        current.transport = Transport::Playing;
        shared.mode.store(RING_PLAY, Ordering::Release);
        send_event(events, events_in, Event::StateChanged(Transport::Playing));
    }
}

/// Записать в кольцо столько кадров из `pending`, сколько поместится.
///
/// Каждая запись — «всё или ничего» (`push_entire_slice`): если места не
/// хватило, не записывается ничего, блок остаётся в `pending` целиком и уйдёт
/// в кольцо позже. Счётчик `decoded` растёт только по фактически записанным
/// кадрам.
fn flush_pending(producer: &mut RingProducer, pending: &mut Vec<f32>, channels: usize) -> usize {
    let mut written = 0usize;
    loop {
        let frames = (pending.len() / channels).min(RING_WRITE_FRAMES);
        if frames == 0 {
            break;
        }
        if producer.slots_free() < frames {
            break;
        }
        let take = frames * channels;
        match producer.push_frames(&pending[..take]) {
            Ok(count) => {
                written += count;
                pending.drain(..take);
            }
            Err(RingFull) => break,
        }
    }
    written
}

/// Записать в кольцо pre-roll столько кадров из остатка, сколько помещается.
///
/// Отличие от `flush_pending` (хвост текущего трека): здесь пишем мельче
/// `RING_WRITE_FRAMES` — столько, сколько в кольце осталось. Иначе остаток
/// блока (например, 1152 кадра при свободных 640) не влезает никогда, кольцо
/// pre-roll не наполняется целиком и перехода на следующий трек не будет
/// (`docs/04-audio.md`, §5).
fn flush_prefill_pending(
    producer: &mut RingProducer,
    pending: &mut Vec<f32>,
    channels: usize,
) -> usize {
    let mut written = 0usize;
    loop {
        let frames = (pending.len() / channels).min(producer.slots_free());
        if frames == 0 {
            break;
        }
        let take = frames * channels;
        match producer.push_frames(&pending[..take]) {
            Ok(count) => {
                written += count;
                pending.drain(..take);
            }
            Err(RingFull) => break,
        }
    }
    written
}

/// Наполнить кольцо pre-roll кадрами следующего трека.
///
/// Кольцо заполняется, пока играет текущий трек (`docs/04-audio.md`, §5).
/// Блок, который не поместился, ждёт целиком: терять начало следующего трека
/// нельзя — на стыке получится тишина.
fn fill_prefill(
    state: &mut Option<DecoderState>,
    producer: &mut RingProducer,
    channels: usize,
    shared: &Shared,
    prefill_ring: usize,
    events: &Sender<Event>,
    events_in: &Receiver<Event>,
) {
    let Some(current) = state.as_mut() else {
        return;
    };
    // Новый следующий трек: прежние флаги кольца к нему не относятся.
    if !current.prefill_started {
        // Кольцо освобождается от кадров прежнего следующего трека: иначе
        // новый трек встал бы в конец старых кадров и в переход попал бы
        // трек, который приложение уже заменило.
        if !shared.prefill_flushed() {
            // Кольцо ещё не освобождено: колбэк освободит его на своём
            // следующем вызове, а писать в кольцо до этого нельзя.
            return;
        }
        current.prefill_started = true;
        current.next_eof = false;
        shared.eof[prefill_ring].store(false, Ordering::Release);
        shared.ready[prefill_ring].store(false, Ordering::Release);
    }
    // 1. Добиваем блок, который не поместился раньше.
    flush_prefill_pending(producer, &mut current.prefill_pending, channels);
    if producer.slots_free() == 0 {
        // Кольцо полно — переход можно делать.
        shared.ready[prefill_ring].store(true, Ordering::Release);
        return;
    }
    if !current.prefill_pending.is_empty() {
        return;
    }
    // 2. Декодируем следующий блок следующего трека.
    let decoded = match current.next.as_mut() {
        Some(next) => decode_next_of(next),
        None => return,
    };
    match decoded {
        Ok(Some(block)) => {
            let frames = block.len() / channels;
            if producer.slots_free() < frames {
                // Места нет — блок ждёт целиком.
                current.prefill_pending = block;
                return;
            }
            if producer.push_frames(&block).is_err() {
                // Кольцо переполнилось между проверкой и записью: блок ждёт.
                current.prefill_pending = block;
                return;
            }
            if producer.slots_free() == 0 {
                shared.ready[prefill_ring].store(true, Ordering::Release);
            }
        }
        Ok(None) => {
            // Следующий трек короче кольца: в кольце всё, что у него есть.
            current.next_eof = true;
            shared.eof[prefill_ring].store(true, Ordering::Release);
            shared.ready[prefill_ring].store(true, Ordering::Release);
        }
        Err(err) => {
            // Следующий трек не читается: перехода не будет.
            send_event(events, events_in, Event::Error(err));
            current.next = None;
            current.prefill_pending.clear();
            shared.ready[prefill_ring].store(false, Ordering::Release);
        }
    }
}

/// Декодировать блок. Паника перехватывается: поток не должен умирать молча
/// (`docs/03-architecture.md`, §7).
fn decode_block(state: &mut DecoderState) -> Result<Option<Vec<f32>>, AudioError> {
    match std::panic::catch_unwind(AssertUnwindSafe(|| state.decoder.decode_next())) {
        Ok(result) => result,
        Err(_) => Err(AudioError::Decode("декодер упал".to_owned())),
    }
}

/// Сведения о треке, который стал текущим после перехода.
///
/// Движок отдаёт их приложению событием `Event::Loaded`: без этого в
/// интерфейсе остались бы длительность и кодек прежнего трека, а играет уже
/// следующий (`docs/04-audio.md`, §5).
#[derive(Clone, Copy, Debug)]
struct TrackInfo {
    /// Оценка длительности, если известна.
    duration: Option<Duration>,
    /// Частота файла, Гц.
    sample_rate: u32,
    /// Кодек файла — для бейджа в интерфейсе.
    codec: &'static str,
}

/// Переход на следующий трек: pre-roll становится текущим.
///
/// Кольца меняются ролями, декодер следующего трека становится текущим,
/// позиция отсчёта — с нуля (новый трек).
///
/// Переход происходит, когда кольцо уходящего трека опустело: его кадры
/// дошли до устройства, и только теперь «конец трека» — факт, а не намёк
/// (`docs/04-audio.md`, §2).
///
/// Возвращает сведения о новом текущем треке: их отдаёт приложению вызывающий
/// код событием `Event::Loaded`. `None` — перехода не было.
fn switch_to_prefill(
    state: &mut Option<DecoderState>,
    write_ring: &mut usize,
    decoded: &AtomicU64,
    producer: &RingProducer,
    prefill_producer: &RingProducer,
    shared: &Shared,
) -> Option<TrackInfo> {
    let current = state.as_mut()?;
    let next = current.next.take()?;
    let old_ring = *write_ring;
    current.decoder = next;
    // Состояние фильтров обнуляет колбэк на границе трека (`docs/04-audio.md`, §7).
    // Сведения о новом текущем треке: их отдаёт приложению вызывающий код
    // событием `Event::Loaded`. Длительность и кодек — от нового декодера,
    // а не от прежнего: в интерфейсе показывается играющий трек.
    let info = TrackInfo {
        duration: current.decoder.duration_hint(),
        sample_rate: current.decoder.sample_rate(),
        codec: current.decoder.codec(),
    };
    // Хвост следующего трека — блок, который не поместился в кольцо
    // pre-roll, — не теряется: он переходит в хвост нового текущего трека
    // и будет записан в кольцо, когда в нём освободится место. Иначе на
    // стыке получится тишина (`docs/04-audio.md`, §5).
    current.pending = std::mem::take(&mut current.prefill_pending);
    current.position_base = Duration::ZERO;
    // Источник нового трека мог исчерпаться ещё в pre-roll: тогда конец
    // трека наступит, когда его кольцо опустеет.
    current.source_eof = current.next_eof;
    current.ended_sent = false;
    // Кольца меняются ролями: кольцо pre-roll теперь основное.
    //
    // Роль кольца объявляет `shared.active` — индекс кольца, из которого
    // читает колбэк. Меняем его здесь же: иначе декодер и колбэк смотрят на
    // разные кольца, и сброс кольца pre-roll (с его флагами) попадал бы в
    // кольцо, из которого читает колбэк. Колбэк меняет роль и сам — на
    // стыке, — и обе стороны берут новым кольцо «другое», поэтому лишней
    // смены роли не выходит.
    *write_ring = 1 - *write_ring;
    shared.active.store(*write_ring, Ordering::Release);
    // Счётчик позиции — по кадрам, уже лежащим в новом кольце: они играют
    // первыми, а позиция нового трека начинается с нуля.
    let buffered = frames_used(*write_ring, producer, prefill_producer);
    decoded.store(buffered as u64, Ordering::Relaxed);
    // Прежнее кольцо становится кольцом pre-roll: его готовность и конец
    // источника относились к другому следующему треку.
    shared.ready[old_ring].store(false, Ordering::Release);
    shared.eof[old_ring].store(false, Ordering::Release);
    if frames_used(old_ring, producer, prefill_producer) > 0 {
        // В прежнем кольце остались кадры: их нужно выбросить, иначе они
        // попадут в следующий переход.
        current.prefill_started = false;
        shared.request_prefill_flush();
    }
    // Отложенный следующий трек: он пришёл, когда переход уже начался, и
    // ждал своего места. Теперь место освободилось — он становится следующим.
    if let Some(deferred) = current.deferred_next.take() {
        current.next = Some(deferred);
        current.next_eof = false;
        current.prefill_started = false;
        shared.request_prefill_flush();
    }
    Some(info)
}

/// Декодировать блок у указанного декодера. Паника перехватывается: поток не
/// должен умирать молча (`docs/03-architecture.md`, §7).
fn decode_next_of(decoder: &mut Box<dyn TrackDecoder>) -> Result<Option<Vec<f32>>, AudioError> {
    match std::panic::catch_unwind(AssertUnwindSafe(|| decoder.decode_next())) {
        Ok(result) => result,
        Err(_) => Err(AudioError::Decode("декодер упал".to_owned())),
    }
}

/// Применить команду к состоянию декодера.
// Восемь аргументов — части одного контекста декодер-потока (состояние,
// кольцо, счётчик, спектр, общий контекст и канал событий); структура-обёртка
// только раздувает сигнатуры вызовов.
#[allow(clippy::too_many_arguments)]
fn apply(
    command: Command,
    state: &mut Option<DecoderState>,
    write_ring: &mut usize,
    decoded: &AtomicU64,
    spectrum: &mut SpectrumFeed,
    shared: &Shared,
    events: &Sender<Event>,
    events_in: &Receiver<Event>,
) {
    match command {
        // Правила воспроизведения публикуются в каналы движком
        // (`Engine::send`) и до декодер-потока не доходят: декодер читает
        // их при открытии трека из `shared` (M5-R9).
        Command::SetResampler { .. } | Command::SetGapless { .. } => {}
        Command::Load { source, position } => {
            let mut decoder = match open_decoder(&source, shared.output_rate, shared) {
                Ok(decoder) => decoder,
                Err(err) => {
                    send_event(events, events_in, Event::Error(err));
                    return;
                }
            };
            // Продолжение с сохранённой позиции (`docs/04-audio.md`, §4):
            // трек открывается и перематывается на ту же точку, с которой он
            // играл. Нулевая позиция — обычная загрузка с начала.
            let target = decoder
                .duration_hint()
                .map_or(position, |duration| position.min(duration));
            if !target.is_zero()
                && let Err(err) = seek_decoder(&mut decoder, target)
            {
                send_event(events, events_in, Event::Error(err));
                return;
            }
            // Сначала переводим колбэк в `RING_HOLD`, затем просим сброс:
            // иначе между очисткой и `RING_HOLD` колбэк может увидеть пустое
            // кольцо в режиме `RING_PLAY` и насчитать ложный underrun.
            shared.mode.store(RING_HOLD, Ordering::Release);
            if state.is_some() {
                shared.request_flush();
            }
            // Состояние фильтров эквалайзера обнуляется: «хвост» прежнего
            // трека в новом не нужен (`docs/04-audio.md`, §7).
            shared.eq.request_reset();
            spectrum.reset();
            decoded.store(0, Ordering::Relaxed);
            shared.played.store(0, Ordering::Relaxed);
            shared
                .position_us
                .store(target.as_micros() as u64, Ordering::Relaxed);
            shared
                .track_position_us
                .store(target.as_micros() as u64, Ordering::Relaxed);
            // Роли колец сбрасываются: новый трек начинается с основного
            // кольца, а флаги колец относятся к прежним трекам.
            reset_rings(shared, write_ring);
            let duration = decoder.duration_hint();
            send_event(
                events,
                events_in,
                Event::Loaded {
                    duration,
                    sample_rate: decoder.sample_rate(),
                    channels: OUTPUT_CHANNELS as u8,
                    codec: decoder.codec(),
                },
            );
            *state = Some(DecoderState {
                decoder,
                transport: Transport::Loading,
                pending: Vec::new(),
                position_base: target,
                next: None,
                prefill_pending: Vec::new(),
                next_eof: false,
                source_eof: false,
                ended_sent: false,
                deferred_next: None,
                prefill_started: false,
                pending_prefetch: None,
            });
            send_event(events, events_in, Event::StateChanged(Transport::Loading));
        }
        Command::Play => {
            let Some(current) = state.as_mut() else {
                return;
            };
            if current.transport != Transport::Paused {
                return;
            }
            // Возобновление: снова набираем prefill, чтобы не было underrun.
            current.transport = Transport::Loading;
            shared.mode.store(RING_HOLD, Ordering::Release);
            send_event(events, events_in, Event::StateChanged(Transport::Loading));
        }
        Command::Pause => {
            let Some(current) = state.as_mut() else {
                return;
            };
            if !matches!(current.transport, Transport::Playing | Transport::Loading) {
                return;
            }
            current.transport = Transport::Paused;
            shared.mode.store(RING_HOLD, Ordering::Release);
            send_event(events, events_in, Event::StateChanged(Transport::Paused));
        }
        Command::Stop => {
            if let Some(current) = state.as_mut() {
                current.transport = Transport::Stopped;
                current.pending.clear();
                current.next = None;
                current.prefill_pending.clear();
                current.next_eof = false;
                current.source_eof = false;
                current.ended_sent = false;
                current.deferred_next = None;
                current.prefill_started = false;
                current.pending_prefetch = None;
                current.position_base = Duration::ZERO;
            }
            shared.mode.store(RING_HOLD, Ordering::Release);
            shared.request_flush();
            // Сигнал обрывается: состояние фильтров не переживает обрыв
            // (`docs/04-audio.md`, §7).
            shared.eq.request_reset();
            spectrum.reset();
            decoded.store(0, Ordering::Relaxed);
            shared.played.store(0, Ordering::Relaxed);
            shared.position_us.store(0, Ordering::Relaxed);
            shared.track_position_us.store(0, Ordering::Relaxed);
            reset_rings(shared, write_ring);
            send_event(events, events_in, Event::StateChanged(Transport::Stopped));
        }
        Command::SetVolume(volume) => {
            // Громкость живёт в микшере: колбэк читает её из атомиков, без
            // блокировки в RT-пути (INV-3).
            shared.mixer.set_volume(volume);
        }
        Command::SetSpectrum { enabled } => {
            // Анализатор создаётся и освобождается здесь, в потоке декодера:
            // RT-колбэк и INV-3 не затрагиваются (D8).
            spectrum.set_enabled(enabled, shared.output_rate);
        }
        Command::Seek { position } => {
            let Some(current) = state.as_mut() else {
                return;
            };
            let target = current
                .decoder
                .duration_hint()
                .map_or(position, |duration| position.min(duration));
            if let Err(err) = seek_decoder(&mut current.decoder, target) {
                send_event(events, events_in, Event::Error(err));
                return;
            }
            // Кольцо освобождаем от кадров старой позиции, счётчик — с нуля:
            // иначе `base + elapsed` посчитал бы уже пройденное дважды
            // (`docs/04-audio.md`, §2).
            current.pending.clear();
            // Хвост прежнего pre-roll больше не нужен: следующий трек
            // готовится заново, с начала.
            current.prefill_pending.clear();
            current.next_eof = false;
            current.prefill_started = false;
            // Источник текущего трека после перемотки снова даёт кадры: без
            // сброса флага декодер молчал бы до конца файла и перемотка не
            // возобновила бы звук (`docs/04-audio.md`, §2).
            current.source_eof = false;
            current.ended_sent = false;
            // Декодер следующего трека перематывается на ноль: без перемотки
            // pre-roll продолжился бы с середины, и переход начался бы не там.
            let mut next_error = None;
            if let Some(next) = current.next.as_mut()
                && let Err(err) = seek_decoder(next, Duration::ZERO)
            {
                next_error = Some(err);
            }
            if let Some(err) = next_error {
                send_event(events, events_in, Event::Error(err));
                // Перемотка не удалась — следующего трека не будет: переход
                // не состоится, приложение пришлёт `Load` (§10).
                current.next = None;
            }
            // Пауза сохраняется: перемотка не включает звук. После окончания
            // трека (Stopped) перемотка возобновляет воспроизведение с новой точки.
            if current.transport != Transport::Paused {
                current.transport = Transport::Loading;
            }
            // Точка отсчёта позиции — цель перемотки: от неё считается
            // время, прошедшее после перемотки (`docs/04-audio.md`, §2).
            current.position_base = target;
            shared.mode.store(RING_HOLD, Ordering::Release);
            shared.request_flush();
            // После перемотки прежний «хвост» фильтров не нужен.
            shared.eq.request_reset();
            spectrum.reset();
            decoded.store(0, Ordering::Relaxed);
            shared.played.store(0, Ordering::Relaxed);
            shared
                .position_us
                .store(target.as_micros() as u64, Ordering::Relaxed);
            shared
                .track_position_us
                .store(target.as_micros() as u64, Ordering::Relaxed);
            // Синхронизируем `write_ring` и `shared.active` в 0, чтобы после
            // перехода колбэка и немедленного `Seek` декодер и колбэк не
            // разошлись по разным кольцам.
            reset_rings(shared, write_ring);
        }
        Command::CancelPrefetch => {
            if let Some(current) = state.as_mut() {
                current.pending_prefetch = None;
                current.next = None;
                current.deferred_next = None;
                current.prefill_pending.clear();
                current.next_eof = false;
                current.prefill_started = false;
            }
            let prefill_ring = 1 - shared.active.load(Ordering::Acquire);
            shared.ready[prefill_ring].store(false, Ordering::Release);
            shared.eof[prefill_ring].store(false, Ordering::Release);
            shared.request_prefill_flush();
        }
        Command::Prefetch { source } => {
            if let Some(current) = state.as_mut()
                && current.transport == Transport::Loading
                && !current.source_eof
            {
                // Текущий трек ещё не начал звучать: откладываем открытие
                // следующего файла до `Playing`, чтобы не удваивать задержку
                // старта.
                current.pending_prefetch = Some(source);
                return;
            }
            apply_prefetch(source, state, shared, events, events_in);
        }
        Command::SetEq { bands } => {
            // Колбэк читает параметры без блокировок (INV-3) и сам пересчитывает
            // коэффициенты (`docs/04-audio.md`, §7).
            shared.eq.set(&bands);
        }
        Command::Next | Command::Prev | Command::SetOutput { .. } => {}
    }
}

/// Открыть следующий трек для pre-roll и запросить сброс кольца pre-roll.
fn apply_prefetch(
    source: TrackSource,
    state: &mut Option<DecoderState>,
    shared: &Shared,
    events: &Sender<Event>,
    events_in: &Receiver<Event>,
) {
    let decoder = match open_decoder(&source, shared.output_rate, shared) {
        Ok(decoder) => decoder,
        Err(err) => {
            // Файл не читается: приложение должно узнать об этом
            // (`docs/04-audio.md`, §10).
            send_event(events, events_in, Event::Error(err));
            return;
        }
    };
    let Some(current) = state.as_mut() else {
        return;
    };
    // Переход начался: кольцо pre-roll занято следующим треком, и
    // новый запрос — это трек после него. Он ждёт своего места.
    if current.source_eof {
        current.deferred_next = Some(decoder);
        return;
    }
    // Следующий трек готовится в кольце pre-roll. Данные прежнего
    // pre-roll больше не нужны: приложение сменило выбор, и новый
    // трек должен играть вместо прежнего.
    current.next = Some(decoder);
    current.prefill_pending.clear();
    current.next_eof = false;
    current.prefill_started = false;
    // Готовность прежнего pre-roll сброшена: переход по нему
    // состояться не должен — в кольце лежат кадры другого трека.
    //
    // Кольцо pre-roll берётся по роли: это кольцо, из которого колбэк
    // не читает. Физический индекс после смены ролей указывал бы на
    // кольцо текущего трека: сброс уничтожил бы его кадры, а флаги
    // выбили бы подтверждение «прежний трек доигран».
    let prefill_ring = 1 - shared.active.load(Ordering::Acquire);
    shared.ready[prefill_ring].store(false, Ordering::Release);
    shared.eof[prefill_ring].store(false, Ordering::Release);
    // Кольцо освобождает колбэк: пока оно полно прежними кадрами,
    // новый трек в него не поместится.
    shared.request_prefill_flush();
}

/// Сбросить роли колец и их флаги: новый трек начинается с основного кольца.
fn reset_rings(shared: &Shared, write_ring: &mut usize) {
    *write_ring = 0;
    shared.active.store(0, Ordering::Release);
    for ring in 0..2 {
        shared.eof[ring].store(false, Ordering::Release);
        shared.ready[ring].store(false, Ordering::Release);
    }
}

/// Отправить событие в канал событий.
///
/// При переполнении канала вытесняется самое старое событие
/// (`docs/03-architecture.md`, §3): декодер-поток держит копию приёмника и
/// убирает из очереди самый старый элемент.
fn send_event(events: &Sender<Event>, events_in: &Receiver<Event>, event: Event) {
    let mut event = event;
    for _ in 0..MAX_EVENT_RETRIES {
        match events.try_send(event) {
            Ok(()) => return,
            Err(TrySendError::Full(returned)) => {
                event = returned;
                // Вытесняем самое старое событие из очереди.
                if events_in.try_recv().is_err() {
                    // Очередь уже пуста — повторяем отправку.
                    continue;
                }
            }
            Err(TrySendError::Disconnected(_)) => return,
        }
    }
}

/// Перемотать декодер с перехватом паники (`docs/03-architecture.md`, §7).
fn seek_decoder(decoder: &mut Box<dyn TrackDecoder>, position: Duration) -> Result<(), AudioError> {
    match std::panic::catch_unwind(AssertUnwindSafe(|| decoder.seek(position))) {
        Ok(result) => result,
        Err(_) => Err(AudioError::Decode("декодер упал при перемотке".to_owned())),
    }
}

/// Открыть декодер для источника с перехватом паники (`docs/03-architecture.md`, §7).
///
/// `output_rate` — частота потока вывода: по ней ресемплер считает
/// соотношение, а не по константе 48 000 (`docs/04-audio.md`, §3 и §4).
fn open_decoder(
    source: &TrackSource,
    output_rate: u32,
    shared: &Shared,
) -> Result<Box<dyn TrackDecoder>, AudioError> {
    // Правила воспроизведения (M5-R9): читаются при открытии, играющий
    // трек задним числом не пересоздаётся.
    let options = DecodeOptions {
        gapless: shared.gapless.load(Ordering::Acquire),
        resampler_fast: shared.resampler_fast.load(Ordering::Acquire),
    };
    match std::panic::catch_unwind(AssertUnwindSafe(|| match source {
        TrackSource::Silent { duration } => {
            Ok(Box::new(SilenceDecoder::new(*duration, output_rate)) as Box<dyn TrackDecoder>)
        }
        TrackSource::Path(path) => SymphoniaDecoder::open_with(path, output_rate, options)
            .map(|decoder| Box::new(decoder) as Box<dyn TrackDecoder>),
    })) {
        Ok(result) => result,
        Err(_) => Err(AudioError::Decode("декодер упал при открытии".to_owned())),
    }
}

#[cfg(test)]
mod rt_profile {
    //! Профиль INV-3 полного RT-пути: колбэк, который отдаётся драйверу.
    //!
    //! Измеряется ровно то, что есть в нашем коде: чтение кольца, сведение и
    //! счётчики в замыкании колбэка (`build_render`), а также перевод в `i16`
    //! с дизерингом (`output::cpal::Dither`).
    //!
    //! **Что профилем не покрывается:** внутренние аллокации самого `cpal` —
    //! прежде всего буфер, который драйвер выделяет при открытии потока.
    //! Они находятся вне нашего кода и в колбэк не входят.
    //!
    //! Тест детерминирован и не требует звукового устройства: драйвером
    //! работает null-бэкенд (он зовёт колбэк так же, как драйвер устройства),
    //! а кольцо наполняет сам тест. Наличие устройства — отдельная проверка
    //! (`audio/tests/devices.rs`).
    //!
    //! **Измерение идёт в отдельном процессе:** счётчик `dhat` считает
    //! аллокации всего процесса, а тесты бинарника идут параллельно — их
    //! аллокации попали бы в окно измерения. Поэтому тест запускает сам себя
    //! с переменной окружения и измеряет уже в отдельном процессе.
    //!
    //! **Харнесс в измеряющем процессе — однопоточный:** при нескольких
    //! потоках `libtest` после запуска потока теста аллоцирует свои учётные
    //! записи, и эти аллокации приходятся на окно измерения. Подробнее — в
    //! `measure_in_child` и `wait_for_quiescence`.

    use std::time::{Duration, Instant};

    use super::{RING_PLAY, Shared, build_render};
    use crate::eq::EqShared;
    use crate::mixer::Mixer;
    use crate::output::cpal::Dither;
    use crate::output::null::{NullBackend, NullMode};
    use crate::output::{OutputBackend, RenderFn, StreamSpec};
    use crate::ring::RingProducer;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};

    /// Переменная окружения: тест запущен как «ребёнок» профиля.
    const PROFILE_CHILD: &str = "GLADPLAYER_PROFILE_CHILD";

    /// Кадров в одном блоке колбэка null-бэкенда.
    const BLOCK_FRAMES: usize = 512;

    /// Кадров в хвосте текущего трека: меньше блока, чтобы колбэк увидел
    /// пустое кольцо и перешёл на pre-roll.
    const TAIL_FRAMES: usize = 100;

    /// Окно ожидания первого вызова колбэка: щедрое, чтобы тест не зависел
    /// от планировщика ОС.
    const WAIT: Duration = Duration::from_secs(3);

    /// Шаг опроса при ожидании первого вызова колбэка.
    const POLL: Duration = Duration::from_millis(5);

    /// Окно измерения: сколько времени колбэк работает под профилем.
    const WINDOW: Duration = Duration::from_millis(200);

    /// Усиление preamp в профиле, дБ: во столько раз выход больше сухого.
    const BOOST_DB: f32 = 20.0;

    /// Порог пика выхода: выше него эквалайзер в измеренном блоке сработал.
    /// Сухой сигнал при громкости 0.1 даёт 0.0005, усиленный — 0.005.
    const PEAK_FLOOR: f32 = 1e-3;

    /// Шг ожидания тишины в аллокациях.
    const QUIESCENCE_STEP: Duration = Duration::from_millis(10);

    /// Сколько одинаковых проб подряд считается тишиной.
    const QUIESCENCE_STABLE: u32 = 3;

    /// Сколько шагов ждать тишины, пока не сдаться.
    const QUIESCENCE_STEPS: u32 = 200;

    /// Дождаться, пока процесс перестанет аллоцировать.
    ///
    /// `libtest` после старта потока теста аллоцирует свои учётные записи —
    /// таблицу running-тестов (`HashMap`) и очередь таймаутов (`VecDeque`).
    /// Эти аллокации идут в потоке харнесса параллельно тесту, и если окно
    /// измерения открыть раньше, они попадают в него: профиль падает, хотя наш
    /// код не аллоцирует (наблюдалось в CI на macOS и на Ubuntu: «перевод в i16
    /// с дизерингом аллоцировал 2 блок(ов)»).
    ///
    /// Поэтому перед снимком счётчика ждём, пока число выделенных блоков
    /// перестанет меняться: три одинаковые пробы подряд означают, что харнесс
    /// закончил свои аллокации и окно измерения можно открывать.
    ///
    /// `dhat::HeapStats::get()` внутри подавляет учёт собственных аллокаций,
    /// поэтому счётчик меняется только от чужого кода.
    fn wait_for_quiescence() {
        let mut previous = dhat::HeapStats::get().total_blocks;
        let mut stable = 0u32;
        for _ in 0..QUIESCENCE_STEPS {
            std::thread::sleep(QUIESCENCE_STEP);
            let current = dhat::HeapStats::get().total_blocks;
            if current == previous {
                stable += 1;
                if stable >= QUIESCENCE_STABLE {
                    return;
                }
            } else {
                stable = 0;
                previous = current;
            }
        }
    }

    /// Измерить в отдельном процессе: запустить тот же тест с переменной
    /// окружения и дождаться его результата.
    ///
    /// Одного кода возврата мало: `libtest` при имени, не совпадающем ни с
    /// одним тестом, печатает «running 0 tests» и выходит с кодом 0. Поэтому
    /// проверяем, что дочерний процесс выполнил **ровно один** нужный тест.
    ///
    /// `--test-threads=1` обязателен. При нескольких потоках `libtest` после
    /// запуска потока теста аллоцирует свои учётные записи — таблицу
    /// running-тестов (`HashMap`) и очередь таймаутов (`VecDeque`). Эти две
    /// аллокации идут уже после старта потока теста, поэтому приходятся на
    /// окно измерения: профиль падал, хотя наш код не аллоцирует (наблюдалось
    /// в CI на macOS: «перевод в i16 с дизерингом аллоцировал 2 блок(ов)»).
    /// С одним потоком харнесс идёт по последовательной ветке и ждёт результат
    /// теста в `recv()` — не аллоцируя ничего.
    fn measure_in_child(test_name: &str) {
        let exe = std::env::current_exe().expect("путь к тестовому бинарнику");
        let output = std::process::Command::new(exe)
            .args(["--exact", test_name, "--nocapture", "--test-threads=1"])
            .env(PROFILE_CHILD, "1")
            .output()
            .expect("профиль запускается в отдельном процессе");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "профиль INV-3 не прошёл:\n{stdout}\n{stderr}"
        );
        assert!(
            ran_single_test(test_name, &stdout),
            "профиль INV-3 не измерен: дочерний процесс не выполнил ровно один \
             тест `{test_name}`\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
    }

    /// Проверить, что в выводе дочернего процесса — ровно один пройденный тест
    /// с нужным именем.
    ///
    /// `libtest` печатает «test <имя> ... ok» и итог «test result: ok. 1 passed;
    /// 0 failed; …». Нужны оба признака: первый — что тест был, второй — что
    /// он прошёл и он единственный.
    fn ran_single_test(test_name: &str, stdout: &str) -> bool {
        let ran = stdout.lines().any(|line| {
            let line = line.trim();
            line.starts_with("test ") && line.contains(test_name) && line.ends_with(" ok")
        });
        let single = stdout.lines().any(|line| {
            line.starts_with("test result:")
                && line.contains("1 passed")
                && line.contains("0 failed")
                && line.contains("0 ignored")
        });
        ran && single
    }

    /// Тест запущен как «ребёнок» профиля: пора измерять.
    fn is_profile_child() -> bool {
        std::env::var_os(PROFILE_CHILD).is_some()
    }

    /// Дождаться выполнения условия, но не дольше `WAIT`.
    fn wait_until(mut condition: impl FnMut() -> bool, what: &str) {
        let deadline = Instant::now() + WAIT;
        while !condition() {
            assert!(
                Instant::now() < deadline,
                "{what} не выполнилось за {WAIT:?}"
            );
            std::thread::sleep(POLL);
        }
    }

    /// Состояние, общее для колбэка и теста.
    fn shared() -> Shared {
        Shared {
            mixer: Arc::new(Mixer::new(2)),
            eq: Arc::new(EqShared::new()),
            played: Arc::new(AtomicU64::new(0)),
            eq_recalcs: Arc::new(AtomicU32::new(0)),
            underruns: crate::ring::UnderrunCounter::new(),
            mode: Arc::new(AtomicU8::new(RING_PLAY)),
            flush_gen: Arc::new(AtomicU64::new(0)),
            flushed_gen: Arc::new(AtomicU64::new(0)),
            output_rate: crate::output::DEFAULT_SAMPLE_RATE,
            position_us: Arc::new(AtomicU64::new(0)),
            track_position_us: Arc::new(AtomicU64::new(0)),
            eof: [
                Arc::new(AtomicBool::new(false)),
                Arc::new(AtomicBool::new(false)),
            ],
            ready: [
                Arc::new(AtomicBool::new(false)),
                Arc::new(AtomicBool::new(false)),
            ],
            prefill_flush_gen: Arc::new(AtomicU64::new(0)),
            prefill_flushed_gen: Arc::new(AtomicU64::new(0)),
            active: Arc::new(AtomicUsize::new(0)),
            resampler_fast: Arc::new(AtomicBool::new(false)),
            gapless: Arc::new(AtomicBool::new(true)),
        }
    }

    #[test]
    fn render_callback_does_not_allocate() {
        if is_profile_child() {
            measure_render_callback();
            return;
        }
        measure_in_child("engine::rt_profile::render_callback_does_not_allocate");
    }

    /// Измерение: колбэк движка не аллоцирует.
    ///
    /// Измеряется и ветка смены колец: конец текущего трека подтверждён,
    /// pre-roll готов — колбэк переходит на кольцо следующего трека прямо в
    /// окне измерения. Раньше эта ветка в измерение не попадала, и INV-3 для
    /// неё не был доказан.
    ///
    /// **Параметры эквалайзера публикуются внутри окна измерения:** пересчёт
    /// коэффициентов попадает в измерение. Это закреплено флагом окна: колбэк
    /// засчитывает пересчёт, только если окно открыто. Пересчётов ноль —
    /// публикация уехала до окна; больше одного — снят кэш коэффициентов.
    fn measure_render_callback() {
        let _profiler = dhat::Profiler::builder().testing().build();

        let (mut producer, consumer) = RingProducer::new(2);
        let (mut prefill_producer, prefill_consumer) = RingProducer::new(2);
        let shared = shared();
        // Громкость микшера уменьшена: усиление эквалайзера видно на фоне
        // сухого сигнала (сухой выход — 0.5 · 0.001 = 0.0005).
        shared.mixer.set_volume(0.1);
        let mut render = build_render(consumer, prefill_consumer, &shared, 2);
        // Пик выхода: профиль проверяет, что в измеренном блоке эквалайзер
        // считается, а не обходится.
        let peak = Arc::new(AtomicU32::new(0));
        let peak_capture = Arc::clone(&peak);
        // Пересчёты коэффициентов, случившиеся при открытом окне измерения.
        let recalcs = Arc::new(AtomicU32::new(0));
        let recalcs_capture = Arc::clone(&recalcs);
        let window = Arc::new(AtomicBool::new(false));
        let window_capture = Arc::clone(&window);
        let eq_recalcs = Arc::clone(&shared.eq_recalcs);
        let render: RenderFn = Box::new(move |out: &mut [f32]| {
            let recalcs_before = eq_recalcs.load(Ordering::Relaxed);
            render(out);
            // Пересчёт засчитывается, только если окно измерения открыто.
            if eq_recalcs.load(Ordering::Relaxed) > recalcs_before
                && window_capture.load(Ordering::Acquire)
            {
                recalcs_capture.fetch_add(1, Ordering::Relaxed);
            }
            for value in out {
                peak_capture.fetch_max(value.abs().to_bits(), Ordering::Relaxed);
            }
        });
        // Кольцо текущего трека: меньше блока, чтобы колбэк увидел пустое
        // кольцо и перешёл на pre-roll.
        let tail = vec![0.25_f32; TAIL_FRAMES * 2];
        producer
            .push_frames(&tail)
            .expect("кольцо пусто: есть место");
        // Кольцо pre-roll: полный блок следующего трека.
        let next = vec![0.5_f32; BLOCK_FRAMES * 2];
        prefill_producer
            .push_frames(&next)
            .expect("кольцо пусто: есть место");

        // Драйвер — null-бэкенд: он зовёт колбэк так же, как драйвер
        // устройства, но без звука.
        let mut backend = NullBackend::new(NullMode::Realtime);
        let mut handle = backend
            .open(
                StreamSpec {
                    sample_rate: crate::output::DEFAULT_SAMPLE_RATE,
                    channels: 2,
                },
                render,
            )
            .expect("null-бэкенд открывается");

        // Ждём первого вызова: к этому моменту буфер драйвера уже выделен,
        // и в окно измерения он не попадёт.
        wait_until(
            || shared.played.load(Ordering::Relaxed) > 0,
            "колбэк не отработал ни разу",
        );

        // Тишина в аллокациях: харнесс должен закончить свои учётные записи
        // до открытия окна измерения.
        wait_for_quiescence();

        // Разогрев: ровный эквалайзер публикуется до окна и дожидается
        // пересчёта. Иначе пересчёт после публикации мог бы попасть в окно,
        // и профиль не отличил бы его от пересчёта внутри окна.
        shared.eq.set(&crate::eq::EqBands {
            enabled: true,
            preamp_db: 0.0,
            bands: [0.0; crate::eq::BAND_COUNT],
        });
        wait_until(
            || shared.eq_recalcs.load(Ordering::Relaxed) > 0,
            "коэффициенты эквалайзера не пересчитаны",
        );

        // Окно измерения открыто: флаг окна поднимается вместе с ним.
        window.store(true, Ordering::Release);
        let before = dhat::HeapStats::get().total_blocks;
        // Параметры эквалайзера публикуются **внутри окна измерения**: пересчёт
        // коэффициентов попадает в измерение, иначе профиль не защищает его от
        // аллокаций.
        shared.eq.set(&crate::eq::EqBands {
            enabled: true,
            preamp_db: BOOST_DB,
            bands: [0.0; crate::eq::BAND_COUNT],
        });
        wait_until(
            || recalcs.load(Ordering::Relaxed) > 0,
            "коэффициенты эквалайзера не пересчитаны внутри окна измерения",
        );
        // Окно измерения отсчитывается после пересчёта: в его попадает выбор
        // колец — ветка, ради которой профиль и написан.
        let deadline = Instant::now() + WINDOW;
        while Instant::now() < deadline {
            // Кольцо pre-roll не пустеет: колбэк читает кадры и сводит их.
            let _ = prefill_producer.push_frames(&next);
            std::thread::sleep(POLL);
            // Смена колец — внутри окна измерения: конец текущего трека
            // подтверждён, pre-roll готов.
            shared.eof[0].store(true, Ordering::Relaxed);
            shared.ready[1].store(true, Ordering::Relaxed);
        }
        let after = dhat::HeapStats::get().total_blocks;
        window.store(false, Ordering::Release);

        handle.stop();
        let allocated = after - before;
        assert_eq!(allocated, 0, "RT-колбэк аллоцировал {allocated} блок(ов)");
        assert_eq!(
            shared.active.load(Ordering::Relaxed),
            1,
            "колбэк не перешёл на кольцо pre-roll: ветка смены колец не измерена"
        );
        // Эквалайзер в измеренном блоке сработал: выход усилен. Без усиления
        // выход равен сухому сигналу (0.5 · 0.001 = 0.0005).
        let measured = f32::from_bits(peak.load(Ordering::Relaxed));
        assert!(
            measured > PEAK_FLOOR,
            "эквалайзер в измеренном блоке не сработал: пик {measured}"
        );
        // Пересчёт коэффициентов был ровно один — внутри окна измерения. Ноль —
        // параметры опубликованы до окна; больше одного — кэш коэффициентов
        // снят, и пересчёт идёт каждый блок (а он должен быть один).
        let recalcs = recalcs.load(Ordering::Relaxed);
        assert_eq!(
            recalcs, 1,
            "пересчёт коэффициентов эквалайзера вне окна измерения: \
             пересчётов в окне {recalcs}"
        );
    }

    #[test]
    fn i16_conversion_does_not_allocate() {
        if is_profile_child() {
            measure_i16_conversion();
            return;
        }
        measure_in_child("engine::rt_profile::i16_conversion_does_not_allocate");
    }

    /// Измерение: перевод в `i16` с дизерингом не аллоцирует.
    fn measure_i16_conversion() {
        let _profiler = dhat::Profiler::builder().testing().build();

        let input = vec![0.25_f32; BLOCK_FRAMES * 2];
        let mut output = vec![0_i16; BLOCK_FRAMES * 2];
        let mut dither = Dither::default();

        // Прогрев: состояние дизеринга готово до окна измерения.
        dither.convert(&input, &mut output);

        // Тишина в аллокациях: харнесс должен закончить свои учётные записи
        // до открытия окна измерения.
        wait_for_quiescence();

        let before = dhat::HeapStats::get().total_blocks;
        for _ in 0..64 {
            dither.convert(&input, &mut output);
        }
        let after = dhat::HeapStats::get().total_blocks;

        let allocated = after - before;
        assert_eq!(
            allocated, 0,
            "перевод в i16 с дизерингом аллоцировал {allocated} блок(ов)"
        );
    }
}

#[cfg(test)]
mod switch_lifecycle {
    //! Воркер смены устройства не переживает движок.
    //!
    //! Воркер отменяется флагом остановки и присоединяется в `Drop`: поток не
    //! остаётся отсоединённым и не трогает устройство после уничтожения
    //! движка.

    use std::time::Duration;

    use crossbeam_channel::RecvTimeoutError;

    use super::Engine;
    use crate::command::Command;
    use crate::output::null::{NullBackend, NullMode};

    /// Устройства с таким именем нет: воркер пройдёт три попытки с паузой.
    const MISSING_DEVICE: &str = "no-such-device";

    #[test]
    fn worker_does_not_outlive_the_engine() {
        let mut engine =
            Engine::start(Box::new(NullBackend::new(NullMode::Fast))).expect("движок запустился");
        // Копия приёмника событий: канал жив, пока жив поток воркера, — по
        // разрыву канала видно, что воркер закончился.
        let events = (*engine.events()).clone();
        engine
            .send(Command::SetOutput {
                device: Some(MISSING_DEVICE.to_owned()),
            })
            .expect("команда принята");
        // Handle воркера хранится в движке: без этого `Drop` не сможет
        // присоединить поток — воркер пережил бы движок и мог бы открыть
        // устройство после его уничтожения.
        assert!(
            engine.switch_worker.is_some(),
            "движок не хранит handle воркера смены устройства"
        );
        drop(engine);
        // Остановка движка присылает события — они не важны; важно, что после
        // них канал разрывается: значит, воркер закончился вместе с движком.
        while events.try_recv().is_ok() {}
        // Воркер отменён и присоединён в `Drop`: все отправители событий
        // уничтожены, и приёмник сразу сообщает о разрыве канала.
        let result = events.recv_timeout(Duration::ZERO);
        assert!(
            matches!(result, Err(RecvTimeoutError::Disconnected)),
            "поток воркера не закончился вместе с движком: {result:?}"
        );
    }
}

#[cfg(test)]
mod dead_decoder {
    //! Мёртвый декодер-поток: честная ошибка вместо тихой потери команд.
    //!
    //! Поток, не открывший устройство, умирает; приёмник команд переживает
    //! его, поэтому без проверок команды уходили бы в канал, который некому
    //! читать. Проверки: отклонение команд мёртвому потоку, запуск
    //! восстановления на `Load` и игра команды из очереди после того, как
    //! устройство открылось с повторной попытки.

    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use super::{BackendFactory, Engine};
    use crate::command::Command;
    use crate::eq::{BAND_COUNT, EqBands};
    use crate::event::{AudioError, Event};
    use crate::output::null::{NullBackend, NullMode};
    use crate::output::{DeviceInfo, OutputBackend, OutputHandle, RenderFn, StreamSpec};
    use crate::track::TrackSource;

    /// Бэкенд, который никогда не открывается: устройство недоступно.
    ///
    /// Ни `cpal`, ни реального устройства не трогает: и частота, и поток
    /// возвращают ошибку сразу.
    struct FailingBackend;

    impl OutputBackend for FailingBackend {
        fn devices(&self) -> Vec<DeviceInfo> {
            Vec::new()
        }

        fn open(&mut self, _: StreamSpec, _: RenderFn) -> Result<OutputHandle, AudioError> {
            Err(AudioError::DeviceUnavailable)
        }

        fn output_sample_rate(&self) -> Result<u32, AudioError> {
            Err(AudioError::DeviceUnavailable)
        }

        fn is_available(&self) -> bool {
            false
        }
    }

    /// Бэкенд, который не открывается первые `failures` попыток, а дальше
    /// работает как null-бэкенд: без устройства и без реального вывода.
    struct FlakyBackend {
        /// Сколько попыток открыть устройство ещё должно провалиться.
        failures: AtomicUsize,
        /// Рабочий бэкенд для успешной попытки.
        null: NullBackend,
    }

    impl FlakyBackend {
        fn new(failures: usize) -> Self {
            Self {
                failures: AtomicUsize::new(failures),
                null: NullBackend::new(NullMode::Fast),
            }
        }
    }

    impl OutputBackend for FlakyBackend {
        fn devices(&self) -> Vec<DeviceInfo> {
            self.null.devices()
        }

        fn open(&mut self, spec: StreamSpec, render: RenderFn) -> Result<OutputHandle, AudioError> {
            let left = self.failures.fetch_sub(1, Ordering::AcqRel);
            if left > 0 {
                return Err(AudioError::Device("устройство занято".to_owned()));
            }
            self.null.open(spec, render)
        }

        fn is_available(&self) -> bool {
            true
        }
    }

    /// Прокрутить события до конца и сказать, был ли среди них отчёт об ошибке.
    fn drain_errors(engine: &mut Engine) -> bool {
        engine
            .pump_events()
            .iter()
            .any(|event| matches!(event, Event::Error(AudioError::DeviceUnavailable)))
    }

    #[test]
    fn a_dead_decoder_reports_an_error_and_rejects_commands() {
        let mut engine = Engine::start(Box::new(FailingBackend)).expect("движок запустился");
        // Поток умирает после исчерпания попыток: три попытки по нулю и две
        // паузы по 200 мс. Ждём ошибку в событиях — она же видна интерфейсу.
        let deadline = Instant::now() + Duration::from_secs(3);
        let reported = loop {
            if Instant::now() >= deadline {
                break false;
            }
            if drain_errors(&mut engine) {
                break true;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(
            reported,
            "поток, не открывший устройство, не сообщил об ошибке"
        );
        // Команда мёртвому потоку отклоняется сразу, а не уходит в канал,
        // который некому читать.
        let result = engine.send(Command::SetEq {
            bands: EqBands {
                enabled: false,
                preamp_db: 0.0,
                bands: [0.0; BAND_COUNT],
            },
        });
        assert!(
            result.is_err(),
            "команда мёртвому потоку должна вернуть ошибку"
        );
    }

    #[test]
    fn a_load_to_a_dead_decoder_starts_device_recovery() {
        // Фабрика — null-бэкенд: воркер восстановления обязан брать бэкенды
        // у фабрики движка. Без подстановки он открывал бы реальный
        // `select_backend(None)` — на CI-раннере без устройства это краш
        // тест-бинарника (WASAPI без эндпоинтов), наблюдалось на
        // windows-latest 23.12.2026.
        let factory = BackendFactory(Arc::new(|_device| {
            Box::new(NullBackend::new(NullMode::Fast)) as Box<dyn OutputBackend>
        }));
        let mut engine = Engine::start_with_factory(Box::new(FailingBackend), factory)
            .expect("движок запустился");
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && !drain_errors(&mut engine) {
            std::thread::sleep(Duration::from_millis(10));
        }
        // Файла нет: восстановленный поток откроется, но трек не проиграет —
        // ни на какой машине тест не звучит. `Load` при живом восстановлении
        // возвращает `Ok`: команду доставит сам воркер, когда откроет
        // устройство.
        let result = engine.send(Command::Load {
            source: TrackSource::Path("no-such-file.mp3".into()),
            position: Duration::ZERO,
        });
        assert!(
            result.is_ok(),
            "load мёртвому потоку запускает восстановление, а не возвращает ошибку: {result:?}"
        );
        // Восстановление — идущая смена устройства: вторая смена не
        // принимается, пока первая не закончилась.
        let again = engine.send(Command::SetOutput { device: None });
        assert!(
            again.is_err(),
            "автовосстановление не видно как идущая смена устройства"
        );
    }

    #[test]
    fn a_queued_load_is_processed_after_the_device_opens_on_retry() {
        let mut engine = Engine::start(Box::new(FlakyBackend::new(2))).expect("движок запустился");
        // Команда уходит в очередь, пока поток дважды терпит неудачу и паузит:
        // разобрана она будет после третьей, успешной попытки.
        engine
            .send(Command::Load {
                source: TrackSource::Path("no-such-file.mp3".into()),
                position: Duration::ZERO,
            })
            .expect("команда принята в очередь");
        // Файл отсутствует специально: ошибку открытия файла может прислать
        // только разобранная из очереди команда — других событий-ошибок у
        // этого движка быть не должно (бэкенд открылся с третьей попытки).
        // Две паузы по 200 мс плюс открытие: ждём с запасом.
        let deadline = Instant::now() + Duration::from_secs(5);
        let processed = loop {
            if Instant::now() >= deadline {
                break false;
            }
            if engine
                .pump_events()
                .iter()
                .any(|event| matches!(event, Event::Error(_)))
            {
                break true;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(
            processed,
            "команда из очереди не выполнилась после удачной попытки открытия"
        );
    }
}

#[cfg(test)]
mod transition {
    //! Переход между треками: кадры на стыке и смена выбора приложения.

    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};
    use std::time::Duration;

    use super::{
        DecoderState, RING_PLAY, Shared, SpectrumFeed, Transport, apply, build_render,
        fill_prefill, switch_to_prefill,
    };
    use crate::command::Command;
    use crate::decode::{SilenceDecoder, TrackDecoder};
    use crate::eq::{BAND_COUNT, EqBands, EqShared};
    use crate::event::AudioError;
    use crate::mixer::Mixer;
    use crate::ring::{RingProducer, UnderrunCounter};
    use crate::track::TrackSource;

    /// Кадров в блоке, который читает колбэк.
    const BLOCK_FRAMES: usize = 512;

    /// Кадров в хвосте уходящего трека: меньше блока.
    const TAIL_FRAMES: usize = 100;

    /// Блоков прогрева: хватает на кроссфейд wet/dry (50 мс — около пяти
    /// блоков по 512 кадров при 48 кГц) и на накопление состояния фильтров.
    const WARMUP_BLOCKS: usize = 6;

    /// Полоса с усилением: 1000 Гц — средняя полоса каскада.
    const EQ_BAND_INDEX: usize = 4;

    /// Усиление полосы, дБ.
    const EQ_BAND_GAIN_DB: f32 = 20.0;

    /// Допуск «хвоста» фильтров на стыке треков: без обнуления «хвост»
    /// достигает 0.95 (переходная характеристика peaking-фильтра на 1 кГц при
    /// Q = √2), с обнулением — ноль. Допуск на шесть порядков меньше.
    const TAIL_TOLERANCE: f32 = 1e-6;

    /// Состояние, общее для колбэка и теста.
    fn shared() -> Shared {
        Shared {
            mixer: Arc::new(Mixer::new(2)),
            eq: Arc::new(EqShared::new()),
            played: Arc::new(AtomicU64::new(0)),
            eq_recalcs: Arc::new(AtomicU32::new(0)),
            underruns: UnderrunCounter::new(),
            mode: Arc::new(AtomicU8::new(RING_PLAY)),
            flush_gen: Arc::new(AtomicU64::new(0)),
            flushed_gen: Arc::new(AtomicU64::new(0)),
            output_rate: crate::output::DEFAULT_SAMPLE_RATE,
            position_us: Arc::new(AtomicU64::new(0)),
            track_position_us: Arc::new(AtomicU64::new(0)),
            eof: [
                Arc::new(AtomicBool::new(false)),
                Arc::new(AtomicBool::new(false)),
            ],
            ready: [
                Arc::new(AtomicBool::new(false)),
                Arc::new(AtomicBool::new(false)),
            ],
            prefill_flush_gen: Arc::new(AtomicU64::new(0)),
            prefill_flushed_gen: Arc::new(AtomicU64::new(0)),
            active: Arc::new(AtomicUsize::new(0)),
            resampler_fast: Arc::new(AtomicBool::new(false)),
            gapless: Arc::new(AtomicBool::new(true)),
        }
    }

    /// Состояние декодера с подготовленным следующим треком.
    fn state() -> Option<DecoderState> {
        state_with(
            Box::new(SilenceDecoder::new(Duration::from_secs(1), 48_000)),
            Box::new(SilenceDecoder::new(Duration::from_secs(1), 48_000)),
        )
    }

    /// Состояние декодера с заданными текущим и следующим треками.
    fn state_with(
        current: Box<dyn TrackDecoder>,
        next: Box<dyn TrackDecoder>,
    ) -> Option<DecoderState> {
        Some(DecoderState {
            decoder: current,
            transport: Transport::Playing,
            pending: Vec::new(),
            position_base: Duration::ZERO,
            next: Some(next),
            prefill_pending: Vec::new(),
            deferred_next: None,
            next_eof: false,
            source_eof: false,
            ended_sent: false,
            prefill_started: false,
            pending_prefetch: None,
        })
    }

    /// Эквалайзер включён: полоса 1000 Гц поднята на 20 дБ.
    fn boosted_eq() -> EqBands {
        let mut bands = [0.0_f32; BAND_COUNT];
        bands[EQ_BAND_INDEX] = EQ_BAND_GAIN_DB;
        EqBands {
            enabled: true,
            preamp_db: 0.0,
            bands,
        }
    }

    /// Декодер-заглушка: сведения о треке заданы явно.
    ///
    /// Нужен, чтобы у текущего и следующего трека были разные сведения: по
    /// ним видно, чей декодер стал текущим после смены колец.
    struct StubDecoder {
        duration: Duration,
        sample_rate: u32,
        codec: &'static str,
    }

    impl TrackDecoder for StubDecoder {
        fn decode_next(&mut self) -> Result<Option<Vec<f32>>, AudioError> {
            Ok(None)
        }

        fn duration_hint(&self) -> Option<Duration> {
            Some(self.duration)
        }

        fn sample_rate(&self) -> u32 {
            self.sample_rate
        }

        fn codec(&self) -> &'static str {
            self.codec
        }

        fn seek(&mut self, _position: Duration) -> Result<(), AudioError> {
            Ok(())
        }
    }

    /// Хвост уходящего трека доходит до устройства.
    ///
    /// Проба повторяет стык: в кольце текущего трека осталось 100 кадров, в
    /// кольце pre-roll — целый блок. Колбэк должен отдать 512 кадров: 100
    /// уходящего трека и 412 следующего. Раньше второе чтение затирало хвост,
    /// и до устройства доходили только кадры следующего трека — на стыке был
    /// разрыв (`docs/04-audio.md`, §5).
    #[test]
    fn the_tail_of_the_finishing_track_reaches_the_device() {
        let channels = 2;
        let (mut producer, consumer) = RingProducer::new(channels);
        let (mut prefill_producer, prefill_consumer) = RingProducer::new(channels);
        let shared = shared();
        let mut render = build_render(consumer, prefill_consumer, &shared, channels);

        // Хвост текущего трека: 100 кадров по 0.1.
        producer
            .push_frames(&vec![0.1_f32; TAIL_FRAMES * channels])
            .expect("кольцо пусто: есть место");
        // Следующий трек: блок кадров по 0.2.
        prefill_producer
            .push_frames(&vec![0.2_f32; BLOCK_FRAMES * channels])
            .expect("кольцо пусто: есть место");
        // Конец текущего трека подтверждён, pre-roll готов: колбэк переходит
        // на кольцо следующего трека.
        shared.eof[0].store(true, Ordering::Relaxed);
        shared.ready[1].store(true, Ordering::Relaxed);

        let mut out = vec![0.0_f32; BLOCK_FRAMES * channels];
        render(&mut out);

        let tail_ok = out
            .chunks_exact(channels)
            .take(TAIL_FRAMES)
            .all(|frame| (frame[0] - 0.1).abs() < 1e-6);
        let next_ok = out
            .chunks_exact(channels)
            .skip(TAIL_FRAMES)
            .all(|frame| (frame[0] - 0.2).abs() < 1e-6);
        assert!(tail_ok, "хвост уходящего трека потерян: на стыке разрыв");
        assert!(next_ok, "кадры следующего трека не дошли до устройства");
        assert_eq!(
            shared.underruns.get(),
            0,
            "на стыке засчитан голод: кольцо отдало меньше блока"
        );
    }

    /// Смена выбора приложения сбрасывает готовность прежнего pre-roll.
    ///
    /// Приложение присылает `Prefetch` с уже выбранным следующим треком и
    /// может его заменить (`docs/04-audio.md`, §2). Раньше кольцо оставалось
    /// полным кадрами прежнего трека и объявлялось готовым — запрошенный
    /// трек не играл никогда.
    #[test]
    fn a_new_prefetch_drops_the_prepared_one() {
        let channels = 2;
        let (_producer, _consumer) = RingProducer::new(channels);
        let (mut prefill_producer, _prefill_consumer) = RingProducer::new(channels);
        let shared = shared();
        let (events, events_in) = crossbeam_channel::bounded(16);
        let decoded = AtomicU64::new(0);
        let mut write_ring = 0usize;
        let mut state = state();

        // Первая подготовка: кольцо pre-roll наполняется целиком.
        fill_prefill(
            &mut state,
            &mut prefill_producer,
            channels,
            &shared,
            1,
            &events,
            &events_in,
        );
        assert!(
            shared.ready[1].load(Ordering::Relaxed),
            "первый pre-roll не подготовлен"
        );

        // Приложение сменило выбор: пришёл другой трек.
        let mut spectrum = SpectrumFeed::new();
        apply(
            Command::Prefetch {
                source: TrackSource::Silent {
                    duration: Duration::from_millis(20),
                },
            },
            &mut state,
            &mut write_ring,
            &decoded,
            &mut spectrum,
            &shared,
            &events,
            &events_in,
        );

        assert!(
            !shared.ready[1].load(Ordering::Relaxed),
            "готовность прежнего pre-roll не сброшена: переход пошёл бы по старому треку"
        );
        let current = state.as_ref().expect("состояние на месте");
        assert!(
            !current.prefill_started,
            "pre-roll не начали готовить заново: в кольце остались кадры прежнего трека"
        );
    }

    /// Смена колец меняет и роли: кольцо pre-roll становится текущим.
    ///
    /// После перехода индекс кольца pre-roll и `active` должны указывать на
    /// разные кольца — на те, которые ими и стали. Иначе сброс кольца pre-roll
    /// и его флаги попадают в кольцо, из которого читает колбэк: кадры
    /// текущего трека теряются на стыке.
    #[test]
    fn the_ring_roles_are_consistent_after_the_switch() {
        let channels = 2;
        let (producer, _consumer) = RingProducer::new(channels);
        let (prefill_producer, _prefill_consumer) = RingProducer::new(channels);
        let shared = shared();
        let decoded = AtomicU64::new(0);
        let mut write_ring = 0usize;
        let mut state = state();

        switch_to_prefill(
            &mut state,
            &mut write_ring,
            &decoded,
            &producer,
            &prefill_producer,
            &shared,
        );

        let active = shared.active.load(Ordering::Relaxed);
        assert_eq!(
            active, 1,
            "после перехода активным должно стать кольцо pre-roll"
        );
        assert_eq!(
            write_ring, active,
            "декодер пишет в одно кольцо, а колбэк читает из другого"
        );
        assert_ne!(
            1 - active,
            active,
            "кольцо pre-roll совпало с текущим: сброс бьёт по кольцу текущего трека"
        );
    }

    /// У переработанного кольца не остаётся протухшего конца источника.
    ///
    /// Прежнее кольцо становится кольцом pre-roll, и его флаги относятся к
    /// другому треку. Протухший `eof` маскировал бы настоящее голодание:
    /// колбэк принял бы пустое кольцо за конец трека и не посчитал бы его
    /// голодом.
    #[test]
    fn the_recycled_ring_has_no_stale_end_of_source() {
        let channels = 2;
        let (producer, _consumer) = RingProducer::new(channels);
        let (prefill_producer, _prefill_consumer) = RingProducer::new(channels);
        let shared = shared();
        let decoded = AtomicU64::new(0);
        let mut write_ring = 0usize;
        let mut state = state();

        // До перехода прежнее кольцо — кольцо текущего трека: конец источника
        // подтверждён, pre-roll готов.
        shared.eof[0].store(true, Ordering::Relaxed);
        shared.ready[0].store(true, Ordering::Relaxed);

        switch_to_prefill(
            &mut state,
            &mut write_ring,
            &decoded,
            &producer,
            &prefill_producer,
            &shared,
        );

        assert!(
            !shared.eof[0].load(Ordering::Relaxed),
            "у переработанного кольца остался протухший конец источника: \
             пустое кольцо примут за конец трека и не посчитают голодом"
        );
        assert!(
            !shared.ready[0].load(Ordering::Relaxed),
            "у переработанного кольца осталась протухшая готовность: \
             переход пошёл бы по прежнему следующему треку"
        );
    }

    /// После смены колец сведения — от нового текущего трека.
    ///
    /// Сведения о треке движок отдаёт событием `Event::Loaded` при переходе.
    /// Если бы они достались прежнему треку, в интерфейсе остались бы чужие
    /// длительность и кодек — при том, что играет уже следующий трек
    /// (`docs/04-audio.md`, §5).
    #[test]
    fn the_track_info_after_the_switch_belongs_to_the_new_track() {
        let channels = 2;
        let (producer, _consumer) = RingProducer::new(channels);
        let (prefill_producer, _prefill_consumer) = RingProducer::new(channels);
        let shared = shared();
        let decoded = AtomicU64::new(0);
        let mut write_ring = 0usize;
        let mut state = state_with(
            Box::new(StubDecoder {
                duration: Duration::from_secs(1),
                sample_rate: 44_100,
                codec: "MP3",
            }),
            Box::new(StubDecoder {
                duration: Duration::from_secs(7),
                sample_rate: 48_000,
                codec: "FLAC",
            }),
        );

        let info = switch_to_prefill(
            &mut state,
            &mut write_ring,
            &decoded,
            &producer,
            &prefill_producer,
            &shared,
        )
        .expect("переход состоялся: следующий трек был подготовлен");

        assert_eq!(
            info.duration,
            Some(Duration::from_secs(7)),
            "длительность взята от прежнего трека: в интерфейсе она должна \
             быть от нового"
        );
        assert_eq!(info.sample_rate, 48_000, "частота взята от прежнего трека");
        assert_eq!(info.codec, "FLAC", "кодек взят от прежнего трека");

        // Сведения совпадают со сведениями текущего декодера после перехода.
        let current = state.as_ref().expect("состояние на месте");
        assert_eq!(
            current.decoder.duration_hint(),
            info.duration,
            "сведения разошлись с текущим декодером после смены колец"
        );
        assert_eq!(
            current.decoder.sample_rate(),
            info.sample_rate,
            "сведения разошлись с текущим декодером после смены колец"
        );
        assert_eq!(
            current.decoder.codec(),
            info.codec,
            "сведения разошлись с текущим декодером после смены колец"
        );
    }

    /// Смена трека обнуляет состояние фильтров эквалайзера в колбэке.
    ///
    /// «Хвост» фильтров (состояние `z1`, `z2`) не должен переходить на
    /// следующий трек (`docs/04-audio.md`, §7): колбэк обнуляет состояние на
    /// границе трека — в том блоке, где кольцо переключается на pre-roll.
    /// Прежний трек — постоянный и громкий: его выход фильтра не затухает, и
    /// «хвост» после смены трека отчётлив. Следующий трек — тишина.
    #[test]
    fn the_eq_state_does_not_survive_the_track_change() {
        let channels = 2;
        let (mut producer, consumer) = RingProducer::new(channels);
        let (mut prefill_producer, prefill_consumer) = RingProducer::new(channels);
        let shared = shared();
        let mut render = build_render(consumer, prefill_consumer, &shared, channels);

        shared.eq.set(&boosted_eq());

        // Прежний трек: громкий постоянный сигнал. В кольцо кладутся блоки
        // прогрева и хвост: хвост нужен, чтобы граница трека оказалась внутри
        // блока (в бою кольцо на переходе обычно не пусто).
        let loud = vec![1.0_f32; (WARMUP_BLOCKS * BLOCK_FRAMES + TAIL_FRAMES) * channels];
        producer
            .push_frames(&loud)
            .expect("кольцо пусто: есть место");

        // Прогрев: кроссфейд wet/dry доходит до единицы (50 мс — около пяти
        // блоков), а состояние фильтров набирается: иначе в «хвосте» смешались
        // бы недозревшая рампа и состояние фильтров.
        let mut out = vec![0.0_f32; BLOCK_FRAMES * channels];
        for _ in 0..WARMUP_BLOCKS {
            render(&mut out);
        }

        // Следующий трек — тишина. Конец прежнего трека подтверждён,
        // pre-roll готов: колбэк переходит на кольцо следующего трека.
        prefill_producer
            .push_frames(&vec![0.0_f32; BLOCK_FRAMES * channels])
            .expect("кольцо пусто: есть место");
        shared.eof[0].store(true, Ordering::Relaxed);
        shared.ready[1].store(true, Ordering::Relaxed);

        render(&mut out);

        // Кадры следующего трека — после хвоста прежнего.
        let peak = out
            .chunks_exact(channels)
            .skip(TAIL_FRAMES)
            .flat_map(|frame| frame.iter())
            .fold(0.0_f32, |peak, value| peak.max(value.abs()));
        assert!(
            peak < TAIL_TOLERANCE,
            "состояние фильтров перешло на следующий трек: «хвост» {peak}"
        );
    }

    /// Состояние фильтров не переживает обрыв звука: кольцо очищается, и
    /// «хвост» прежнего сигнала не попадает в новое место (`docs/04-audio.md`, §7).
    #[test]
    fn the_eq_state_does_not_survive_the_interruption() {
        for command in [
            Command::Stop,
            Command::Seek {
                position: Duration::from_millis(100),
            },
            Command::Load {
                source: TrackSource::Silent {
                    duration: Duration::from_secs(1),
                },
                position: Duration::ZERO,
            },
        ] {
            let channels = 2;
            let (mut producer, consumer) = RingProducer::new(channels);
            let (_prefill_producer, prefill_consumer) = RingProducer::new(channels);
            let shared = shared();
            let mut render = build_render(consumer, prefill_consumer, &shared, channels);
            shared.eq.set(&boosted_eq());

            let loud = vec![1.0_f32; WARMUP_BLOCKS * BLOCK_FRAMES * channels];
            producer
                .push_frames(&loud)
                .expect("кольцо пусто: есть место");

            // Прогрев: кроссфейд доходит до единицы, состояние фильтров набирается.
            let mut out = vec![0.0_f32; BLOCK_FRAMES * channels];
            for _ in 0..WARMUP_BLOCKS {
                render(&mut out);
            }

            let mut state = state();
            let mut write_ring = 0usize;
            let decoded = AtomicU64::new(0);
            let mut spectrum = SpectrumFeed::new();
            let (events, events_in) = crossbeam_channel::bounded(16);
            apply(
                command,
                &mut state,
                &mut write_ring,
                &decoded,
                &mut spectrum,
                &shared,
                &events,
                &events_in,
            );
            render(&mut out);

            // После обрыва в кольце нули: выход должен быть тихим.
            let silence = vec![0.0_f32; BLOCK_FRAMES * channels];
            producer
                .push_frames(&silence)
                .expect("кольцо пусто: есть место");
            shared.mode.store(RING_PLAY, Ordering::Relaxed);
            render(&mut out);

            let peak = out.iter().map(|v| v.abs()).fold(0.0_f32, f32::max);
            assert!(
                peak < TAIL_TOLERANCE,
                "состояние фильтров пережило обрыв: «хвост» {peak}"
            );
        }
    }

    /// Смена трека не запрашивает сброс: запрос пришёл бы в середину нового трека.
    #[test]
    fn the_track_switch_does_not_request_the_eq_reset() {
        let (producer, _) = RingProducer::new(2);
        let (prefill, _) = RingProducer::new(2);
        let shared = shared();
        let mut state = state();
        let mut ring = 0usize;
        let decoded = AtomicU64::new(0);
        switch_to_prefill(
            &mut state, &mut ring, &decoded, &producer, &prefill, &shared,
        );
        assert_eq!(shared.eq.reset_gen(), 0, "смена трека запросила сброс");
    }
}

#[cfg(test)]
mod eq_handle {
    //! Ручка параметров эквалайзера — одна на движок.

    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use super::{Engine, decoder_context};
    use crate::eq::{BAND_COUNT, EqBands, EqValues};
    use crate::output::null::{NullBackend, NullMode};

    /// Параметры эквалайзера переживают перезапуск декодер-потока: ручка одна
    /// на движок, и при смене устройства вывода новый поток читает те же
    /// значения (`docs/04-audio.md`, §7).
    #[test]
    fn the_eq_parameters_survive_the_decoder_restart() {
        // Каналы берём у настоящего движка: так проверяется вся цепочка
        // «`Engine::start` → каналы → контекст декодер-потока → колбэк».
        let engine =
            Engine::start(Box::new(NullBackend::new(NullMode::Fast))).expect("движок запустился");
        let channels = engine.channels.clone();
        let first = decoder_context(&channels, Arc::new(AtomicBool::new(false)));
        // Ручка одна на движок: контекст декодер-потока берёт её у каналов, а не
        // создаёт свою — иначе параметры потеряны.
        assert!(
            Arc::ptr_eq(&channels.eq, &first.eq),
            "декодер-поток получил другую ручку эквалайзера"
        );
        // Движок публикует параметры.
        first.eq.set(&EqBands {
            enabled: true,
            preamp_db: 6.0,
            bands: [0.0; BAND_COUNT],
        });
        // Смена устройства вывода: новый декодер-поток из тех же каналов.
        let second = decoder_context(&channels, Arc::new(AtomicBool::new(false)));
        assert!(
            Arc::ptr_eq(&first.eq, &second.eq),
            "ручка эквалайзера пересоздана"
        );
        // Новый читатель видит опубликованные значения.
        let mut values = EqValues::default();
        assert!(second.eq.read(&mut values), "параметры не прочитаны");
        assert!(values.enabled, "эквалайзер выключен");
        assert_eq!(values.preamp_db, 6.0);
    }
}
