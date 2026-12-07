//! Движок: загрузка трека, prefill, воспроизведение и остановка.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gladplayer_audio::engine::Engine;
use gladplayer_audio::event::{Event, Transport};
use gladplayer_audio::output::null::{NullBackend, NullMode};
use gladplayer_audio::{Command, TrackSource};

/// Окно ожидания события: щедрое, чтобы тест не зависел от планировщика ОС.
const WAIT: Duration = Duration::from_secs(3);

/// Шаг опроса при ожидании события.
const POLL: Duration = Duration::from_millis(5);

/// Порог позиции: она должна пройти первое заполнение кольца
/// (4096 кадров ≈ 85 мс), иначе блок из кольца выпал.
const POSITION_FLOOR: Duration = Duration::from_millis(200);

/// Длительность трека-тишины в тестах.
const TRACK: Duration = Duration::from_secs(5);

/// Окно наблюдения за позицией.
const WATCH: Duration = Duration::from_secs(1);

/// Допуск между позицией и реальным временем: prefill (2048 кадров ≈ 43 мс) и
/// шаг события позиции (50 мс).
const TOLERANCE: Duration = Duration::from_millis(150);

/// Сколько раз повторяем `stop()`: гонка между сбросом флага «пора
/// остановиться» и отправкой команды проявляется в единицах процентов
/// вызовов — нужно много вызовов, чтобы поймать регрессию.
const STOP_ITERATIONS: usize = 100;

/// Сколько потоков проверки `stop()`: проверки идут параллельно, чтобы тест
/// не тянулся.
const STOP_THREADS: usize = 8;

/// Прогрев перед `stop()`: поток декодера должен войти в цикл.
const STOP_WARMUP: Duration = Duration::from_millis(5);

/// Окно ожидания события `StateChanged(Stopped)` после `stop()`.
const STOP_WINDOW: Duration = Duration::from_millis(100);

/// Движок на null-бэкенде реального времени.
fn engine() -> Engine {
    // Режим `realtime`: в режиме `fast` колбэк вычитывает кольцо мгновенно и
    // позиция не соответствует реальному времени.
    Engine::start(Box::new(NullBackend::new(NullMode::Realtime))).expect("движок запустился")
}

/// Команда загрузки трека-тишины.
fn load(duration: Duration) -> Command {
    Command::Load {
        source: TrackSource::Silent { duration },
        position: Duration::ZERO,
    }
}

/// Забрать все накопленные события.
fn drain(engine: &Engine) -> Vec<Event> {
    let mut events = Vec::new();
    while let Ok(event) = engine.events().try_recv() {
        events.push(event);
    }
    events
}

/// Дождаться выполнения условия, но не дольше `WAIT`.
///
/// Окно щедрое (3 с): перегруженный раннер может отложить поток, и тест не
/// должен падать из-за планировщика ОС. Шаг опроса короткий, поэтому на
/// нормальной машине ожидание короткое.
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

/// Дождаться события `StateChanged(Stopped)`. `false` — событие не пришло.
fn wait_stopped(engine: &Engine) -> bool {
    let deadline = Instant::now() + STOP_WINDOW;
    loop {
        for event in drain(engine) {
            if let Event::StateChanged(Transport::Stopped) = event {
                return true;
            }
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(POLL);
    }
}

#[test]
fn load_plays_and_stop_resets_position() {
    let mut engine = engine();
    engine.send(load(TRACK)).expect("команда принята");

    let mut playing = false;
    let mut position = Duration::ZERO;
    wait_until(
        || {
            for event in drain(&engine) {
                match event {
                    Event::StateChanged(Transport::Playing) => playing = true,
                    Event::Position(value) => position = value,
                    _ => {}
                }
            }
            playing && position > POSITION_FLOOR
        },
        "движок должен перейти в Playing и двигать позицию",
    );

    engine.send(Command::Stop).expect("команда принята");
    let mut stopped = false;
    wait_until(
        || {
            for event in drain(&engine) {
                if let Event::StateChanged(Transport::Stopped) = event {
                    stopped = true;
                }
            }
            stopped
        },
        "stop не перевёл транспорт в Stopped",
    );

    // После стопа позиция — ноль: счётчик кадров сброшен.
    let mut position = None;
    wait_until(
        || {
            for event in drain(&engine) {
                if let Event::Position(value) = event {
                    position = Some(value);
                }
            }
            position.is_some()
        },
        "движок должен прислать позицию после стопа",
    );
    assert_eq!(
        position,
        Some(Duration::ZERO),
        "после стопа позиция должна быть нулевой"
    );
}

#[test]
fn load_waits_for_prefill_before_playing() {
    let mut engine = engine();
    engine.send(load(TRACK)).expect("команда принята");

    let mut states = Vec::new();
    wait_until(
        || {
            for event in drain(&engine) {
                if let Event::StateChanged(state) = event {
                    states.push(state);
                }
            }
            states.contains(&Transport::Playing)
        },
        "состояние не перешло в Playing",
    );

    // Первым состоянием транспорта идёт Loading: звук ещё не играет.
    let loading = states.iter().position(|state| *state == Transport::Loading);
    let playing = states.iter().position(|state| *state == Transport::Playing);
    assert!(loading.is_some(), "состояние не прошло через Loading");
    assert!(loading < playing, "Loading должен предшествовать Playing");
}

#[test]
fn position_does_not_outrun_real_time() {
    let mut engine = engine();
    let started = Instant::now();
    engine.send(load(TRACK)).expect("команда принята");

    let mut position = Duration::ZERO;
    wait_until(
        || {
            for event in drain(&engine) {
                if let Event::Position(value) = event {
                    position = value;
                }
            }
            position > Duration::ZERO
        },
        "позиция не двигается",
    );

    // Звук играет не быстрее реального времени. Счётчик `decoded` растёт только
    // по фактически записанным в кольцо кадрам, поэтому обгон позиции означает,
    // что неудачная запись посчитана как успешная (docs/04-audio.md, §2).
    let deadline = Instant::now() + WATCH;
    while Instant::now() < deadline {
        for event in drain(&engine) {
            if let Event::Position(value) = event {
                position = value;
            }
        }
        let elapsed = started.elapsed();
        assert!(
            position <= elapsed + TOLERANCE,
            "позиция {position:?} обогнала реальное время {elapsed:?}: \
             счётчик decoded растёт при неудачной записи в кольцо"
        );
        std::thread::sleep(POLL);
    }
}

#[test]
fn load_of_unsupported_path_reports_error() {
    let mut engine = engine();
    engine
        .send(Command::Load {
            source: TrackSource::Path(PathBuf::from("missing.mp3")),
            position: Duration::ZERO,
        })
        .expect("команда принята");

    let mut failed = false;
    wait_until(
        || {
            for event in drain(&engine) {
                if let Event::Error(_) = event {
                    failed = true;
                }
            }
            failed
        },
        "движок должен сообщить об ошибке",
    );
}

#[test]
fn stop_reports_stopped_state() {
    // Команда `Stop` должна дойти до декодер-потока: иначе событие
    // `StateChanged(Stopped)` не формируется вовсе, и вызывающий не узнает,
    // что остановка состоялась.
    //
    // 1. Остановка сразу после старта: поток декодера ещё не вошёл в цикл.
    {
        let mut engine = engine();
        engine.stop();
        assert!(
            wait_stopped(&engine),
            "stop() не прислал StateChanged(Stopped)"
        );
    }

    // 2. Остановка после прогрева: гонка между сбросом флага «пора
    //    остановиться» и отправкой команды в канал команд. Гонка срабатывает
    //    в единицах процентов вызовов, поэтому вызовов делаем много, и
    //    параллельно — чтобы тест не тянулся.
    let mut handles = Vec::new();
    for _ in 0..STOP_THREADS {
        handles.push(std::thread::spawn(|| {
            let mut losses = 0usize;
            for _ in 0..STOP_ITERATIONS {
                let mut engine = engine();
                std::thread::sleep(STOP_WARMUP);
                engine.stop();
                if !wait_stopped(&engine) {
                    losses += 1;
                }
            }
            losses
        }));
    }
    let losses: usize = handles
        .into_iter()
        .map(|handle| handle.join().expect("поток проверки не упал"))
        .sum();
    assert_eq!(
        losses,
        0,
        "stop() потерял StateChanged(Stopped) в {losses} вызовах из {}",
        STOP_THREADS * STOP_ITERATIONS
    );
}

#[test]
fn prefill_threshold_is_required_for_playing() {
    // Трек короче запаса кадров: кольцо не может набрать `PREFILL_FRAMES`
    // кадров, поэтому транспорт не переходит в `Playing` — звук не начинается
    // без запаса (docs/04-audio.md, §5).
    let mut engine = engine();
    engine
        .send(load(Duration::from_millis(30)))
        .expect("команда принята");

    let mut states = Vec::new();
    let mut ended = false;
    wait_until(
        || {
            for event in drain(&engine) {
                match event {
                    Event::StateChanged(state) => states.push(state),
                    Event::TrackEnded { .. } => ended = true,
                    _ => {}
                }
            }
            ended
        },
        "трек не дошёл до конца",
    );
    assert!(
        !states.contains(&Transport::Playing),
        "транспорт перешёл в Playing без запаса кадров в кольце: {states:?}"
    );
}
