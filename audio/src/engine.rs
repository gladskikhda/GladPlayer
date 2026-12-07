//! Движок: декодер-поток, кольцо, вывод и обмен с интерфейсом.
//!
//! Потоки и обмен — docs/03-architecture.md, §2 и §3.

use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TrySendError};

use crate::command::Command;
use crate::decode::{SilenceDecoder, TrackDecoder};
use crate::event::{AudioError, EndReason, Event, Transport};
use crate::mixer::Mixer;
use crate::output::{DEFAULT_SAMPLE_RATE, OutputBackend, OutputHandle, RenderFn, StreamSpec};
use crate::ring::{PREFILL_FRAMES, RING_WRITE_FRAMES, RingFull, RingProducer, UnderrunCounter};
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

/// Движок аудио.
#[derive(Debug)]
pub struct Engine {
    commands: Sender<Command>,
    events: Receiver<Event>,
    decoder: Option<JoinHandle<()>>,
    running: Arc<AtomicBool>,
}

impl Engine {
    /// Запустить движок на указанном бэкенде вывода.
    pub fn start(backend: Box<dyn OutputBackend>) -> Result<Self, AudioError> {
        let (commands_tx, commands_rx) = crossbeam_channel::bounded(64);
        let (events_tx, events_rx) = crossbeam_channel::bounded(256);
        let running = Arc::new(AtomicBool::new(true));
        let running_thread = Arc::clone(&running);
        // Копия приёмника нужна декодер-потоку: при переполнении канала событий
        // вытесняется самое старое событие (docs/03-architecture.md, §3).
        let events_in = events_rx.clone();

        let decoder = std::thread::Builder::new()
            .name("gladplayer-decoder".to_owned())
            .spawn(move || {
                decoder_loop(commands_rx, events_tx, events_in, backend, running_thread);
            })
            .map_err(|err| AudioError::Device(err.to_string()))?;

        Ok(Self {
            commands: commands_tx,
            events: events_rx,
            decoder: Some(decoder),
            running,
        })
    }

    /// Отправить команду. Команда не блокирует интерфейс (INV-4).
    ///
    /// `&mut self`: смена устройства вывода перезапускает декодер-поток
    /// (задача 5), а для этого нужно забрать его handle.
    pub fn send(&mut self, command: Command) -> Result<(), AudioError> {
        match self.commands.try_send(command) {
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
    pub fn events(&self) -> &Receiver<Event> {
        &self.events
    }

    /// Остановить движок.
    ///
    /// Не блокирует UI-поток (INV-4): команда уходит неблокирующе, поток
    /// декодера останавливается по флагу `running`. Поток присоединяется в
    /// [`Drop`], то есть при выходе из приложения.
    ///
    /// Команда уходит в канал **до** сброса флага: иначе декодер-поток может
    /// выйти по флагу, не разобрав команду, и событие `StateChanged(Stopped)`
    /// не сформируется вовсе — вызывающий не узнает, что остановка состоялась.
    pub fn stop(&mut self) {
        let _ = self.commands.try_send(Command::Stop);
        self.running.store(false, Ordering::Relaxed);
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
        if let Some(decoder) = self.decoder.take() {
            let _ = decoder.join();
        }
    }
}

/// Состояние декодер-потока.
struct DecoderState {
    decoder: Box<dyn TrackDecoder>,
    transport: Transport,
    /// Блок, который не поместился в кольцо: ждёт свободного места.
    pending: Vec<f32>,
}

/// Состояние, общее для декодер-потока и RT-колбэка.
struct Shared {
    /// Микшер: громкость, mute, лимитер.
    mixer: Arc<Mixer>,
    /// Сколько кадров выведено в устройство.
    played: Arc<AtomicU64>,
    /// Счётчик голоданий кольца.
    underruns: UnderrunCounter,
    /// Режим кольца в колбэке: `RING_HOLD` или `RING_PLAY`.
    mode: Arc<AtomicU8>,
    /// Поколение запрошенного сброса кольца.
    flush_gen: Arc<AtomicU64>,
    /// Поколение выполненного сброса кольца.
    flushed_gen: Arc<AtomicU64>,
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
}

/// Главный цикл декодер-потока.
fn decoder_loop(
    commands: Receiver<Command>,
    events: Sender<Event>,
    events_in: Receiver<Event>,
    mut backend: Box<dyn OutputBackend>,
    running: Arc<AtomicBool>,
) {
    let spec = StreamSpec {
        sample_rate: DEFAULT_SAMPLE_RATE,
        channels: OUTPUT_CHANNELS,
    };
    let channels = usize::from(spec.channels);
    let (mut producer, mut consumer) = RingProducer::new(channels);

    let shared = Shared {
        mixer: Arc::new(Mixer::new(channels)),
        played: Arc::new(AtomicU64::new(0)),
        underruns: consumer.underruns().clone(),
        mode: Arc::new(AtomicU8::new(RING_HOLD)),
        flush_gen: Arc::new(AtomicU64::new(0)),
        flushed_gen: Arc::new(AtomicU64::new(0)),
    };
    // Сколько кадров декодировано и записано в кольцо.
    let decoded = AtomicU64::new(0);

    // Перемеженный буфер выделяется здесь, до колбэка: внутри колбэка
    // аллокаций быть не должно (INV-3).
    let mut interleaved = vec![0.0_f32; MAX_BLOCK_FRAMES * channels];
    let render_mixer = Arc::clone(&shared.mixer);
    let render_played = Arc::clone(&shared.played);
    let render_underruns = shared.underruns.clone();
    let render_mode = Arc::clone(&shared.mode);
    let render_flush = Arc::clone(&shared.flush_gen);
    let render_flushed = Arc::clone(&shared.flushed_gen);
    let render: RenderFn = Box::new(move |out: &mut [f32]| {
        // Сброс кольца по запросу декодера: хвост прошлого трека — вон.
        let want = render_flush.load(Ordering::Acquire);
        if want != render_flushed.load(Ordering::Acquire) {
            consumer.flush();
            render_flushed.store(want, Ordering::Release);
            out.fill(0.0);
            return;
        }
        if render_mode.load(Ordering::Relaxed) != RING_PLAY {
            // Кольцо не трогаем: идёт prefill или пауза.
            out.fill(0.0);
            return;
        }
        let frames = (out.len() / channels).min(MAX_BLOCK_FRAMES);
        let read = consumer.read_frames(&mut interleaved[..frames * channels]);
        if read < frames {
            // Кольцо не дало кадров — считаем голодание (INV-3: без логов).
            render_underruns.add((frames - read) as u64);
        }
        render_mixer.mix(&interleaved[..read * channels], read, out);
        render_played.fetch_add(read as u64, Ordering::Relaxed);
    });

    let mut render_handle: OutputHandle = match backend.open(spec, render) {
        Ok(handle) => handle,
        Err(err) => {
            send_event(&events, &events_in, Event::Error(err));
            return;
        }
    };

    let mut state: Option<DecoderState> = None;
    let mut last_position = Instant::now();
    let mut last_underrun = Instant::now();

    loop {
        // 1. Команды — без блокировки. Разбор идёт **до** проверки флага:
        //    команда, поставленная в очередь, не должна остаться
        //    непрочитанной, когда поток выходит по флагу «пора остановиться».
        while let Ok(command) = commands.try_recv() {
            apply(command, &mut state, &decoded, &shared, &events, &events_in);
        }
        if !running.load(Ordering::Relaxed) {
            break;
        }

        // 2. Декодирование — пока кольцо не заполнено. Пока кольцо не сброшено
        //    декодировать нельзя: в кольце может лежать хвост прошлого трека.
        if shared.flushed() {
            decode_step(
                &mut state,
                &mut producer,
                &decoded,
                channels,
                &shared,
                &events,
                &events_in,
            );
        }

        // 3. Позиция — 20 Гц.
        if last_position.elapsed() >= POSITION_RATE {
            last_position = Instant::now();
            // Позиция: `frames_decoded - frames_in_ring` (docs/04-audio.md, §2).
            let in_ring = producer.frames_used() as u64;
            let frames = decoded.load(Ordering::Relaxed).saturating_sub(in_ring);
            let position = Duration::from_secs_f64(frames as f64 / f64::from(spec.sample_rate));
            send_event(&events, &events_in, Event::Position(position));
        }

        // 4. Счётчик underrun — раз в секунду (docs/04-audio.md, §5).
        if last_underrun.elapsed() >= UNDERRUN_RATE {
            last_underrun = Instant::now();
            let count = shared.underruns.get();
            if count > 0 {
                send_event(&events, &events_in, Event::Underrun { count });
            }
        }

        // 5. Пауза между итерациями: декодер-поток не крутится вхолостую.
        //    Ждём команду в канале команд с таймаутом `IDLE_WAIT` (2 мс):
        //    таймаут нужен, чтобы вовремя проверить флаг «пора остановиться»
        //    (docs/03-architecture.md, §2).
        match commands.recv_timeout(IDLE_WAIT) {
            Ok(command) => apply(command, &mut state, &decoded, &shared, &events, &events_in),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    // Финальный разбор команд: команда, пришедшая перед выходом потока, не
    // должна потеряться — иначе событие `StateChanged(Stopped)` не придёт.
    while let Ok(command) = commands.try_recv() {
        apply(command, &mut state, &decoded, &shared, &events, &events_in);
    }

    render_handle.stop();
}

/// Декодировать очередной блок и записать его в кольцо.
fn decode_step(
    state: &mut Option<DecoderState>,
    producer: &mut RingProducer,
    decoded: &AtomicU64,
    channels: usize,
    shared: &Shared,
    events: &Sender<Event>,
    events_in: &Receiver<Event>,
) {
    let Some(current) = state.as_mut() else {
        return;
    };
    // 1. Хвост прошлого блока, не поместившийся в кольцо.
    let written = flush_pending(producer, &mut current.pending, channels);
    decoded.fetch_add(written as u64, Ordering::Relaxed);

    // 2. Prefill: звук начинается, только когда в кольце есть запас кадров.
    if current.transport == Transport::Loading && producer.frames_used() >= PREFILL_FRAMES {
        current.transport = Transport::Playing;
        shared.mode.store(RING_PLAY, Ordering::Release);
        send_event(events, events_in, Event::StateChanged(Transport::Playing));
    }

    if !current.pending.is_empty() {
        // Кольцо полно — блок уйдёт в кольцо позже.
        return;
    }
    if current.transport != Transport::Playing && current.transport != Transport::Loading {
        return;
    }

    // 3. Новый блок — когда предыдущий ушёл целиком.
    match decode_block(current) {
        Ok(Some(block)) => {
            current.pending = block;
            let written = flush_pending(producer, &mut current.pending, channels);
            decoded.fetch_add(written as u64, Ordering::Relaxed);
        }
        Ok(None) => {
            send_event(
                events,
                events_in,
                Event::TrackEnded {
                    reason: EndReason::Eof,
                },
            );
            current.transport = Transport::Stopped;
            shared.mode.store(RING_HOLD, Ordering::Release);
            send_event(events, events_in, Event::StateChanged(Transport::Stopped));
        }
        Err(err) => {
            send_event(events, events_in, Event::Error(err));
            current.transport = Transport::Stopped;
            shared.mode.store(RING_HOLD, Ordering::Release);
            send_event(events, events_in, Event::StateChanged(Transport::Stopped));
        }
    }
}

/// Записать в кольцо столько кадров из `pending`, сколько помещается.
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

/// Декодировать блок. Паника перехватывается: поток не должен умирать молча
/// (`docs/03-architecture.md`, §7).
fn decode_block(state: &mut DecoderState) -> Result<Option<Vec<f32>>, AudioError> {
    match std::panic::catch_unwind(AssertUnwindSafe(|| state.decoder.decode_next())) {
        Ok(result) => result,
        Err(_) => Err(AudioError::Decode("декодер упал".to_owned())),
    }
}

/// Применить команду к состоянию декодера.
fn apply(
    command: Command,
    state: &mut Option<DecoderState>,
    decoded: &AtomicU64,
    shared: &Shared,
    events: &Sender<Event>,
    events_in: &Receiver<Event>,
) {
    match command {
        Command::Load {
            source,
            position: _,
        } => {
            let decoder = match open_decoder(&source) {
                Ok(decoder) => decoder,
                Err(err) => {
                    send_event(events, events_in, Event::Error(err));
                    return;
                }
            };
            // Позиция старта не применяется: точная перемотка — задача 10.
            // Кольцо освобождаем от остатков прошлого трека.
            shared.request_flush();
            shared.mode.store(RING_HOLD, Ordering::Release);
            decoded.store(0, Ordering::Relaxed);
            shared.played.store(0, Ordering::Relaxed);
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
            if current.transport != Transport::Playing {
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
            }
            shared.request_flush();
            shared.mode.store(RING_HOLD, Ordering::Release);
            decoded.store(0, Ordering::Relaxed);
            shared.played.store(0, Ordering::Relaxed);
            send_event(events, events_in, Event::StateChanged(Transport::Stopped));
        }
        Command::SetVolume(volume) => {
            // Громкость живёт в микшере: колбэк читает её из атомиков, без
            // блокировки в RT-пути (INV-3).
            shared.mixer.set_volume(volume);
        }
        Command::Seek { .. }
        | Command::Prefetch { .. }
        | Command::SetEq { .. }
        | Command::Next
        | Command::Prev
        | Command::SetOutput { .. } => {}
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

/// Открыть декодер для источника.
fn open_decoder(source: &TrackSource) -> Result<Box<dyn TrackDecoder>, AudioError> {
    match source {
        TrackSource::Silent { duration } => Ok(Box::new(SilenceDecoder::new(
            *duration,
            DEFAULT_SAMPLE_RATE,
        ))),
        TrackSource::Path(path) => Err(AudioError::UnsupportedFormat(format!(
            "декодер для {} ещё не подключён",
            path.display()
        ))),
    }
}
