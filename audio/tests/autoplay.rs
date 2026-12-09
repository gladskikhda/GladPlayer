//! Авто-переход: конец трека → следующий трек играет сам.
//!
//! Сценарий настоящий: трек загружен один раз, следующий присылается через
//! `Prefetch`, а переход делает движок — без `Load` руками
//! (`docs/09-roadmap.md`, M1-4; `docs/04-audio.md`, §5).
//!
//! Второй сценарий — переход на файл: следующий трек — настоящий WAV, его
//! блок (1152 кадра) в кольцо pre-roll (4096 кадров) целиком не помещается,
//! и часть кадров ждёт в `prefill_pending`. Переход должен состояться, и
//! второй трек должен звучать целиком (`docs/04-audio.md`, §5).
//!
//! **Режим `realtime`:** null-бэкенд зовёт колбэк с темпом реального
//! времени, поэтому позиция и голодания кольца видны честно. Окна
//! ожидания щедрые: перегруженный раннер отдаёт темп ниже реального
//! времени, и тест не должен падать из-за планировщика ОС.

use std::time::{Duration, Instant};

use gladplayer_audio::engine::Engine;
use gladplayer_audio::output::null::{NullBackend, NullMode};
use gladplayer_audio::{Command, TrackSource};

mod common;

use common::{Watch, fixture_path, write_fixture};

/// Длительность тестового трека.
///
/// Трек длиннее секунды: движок шлёт счётчик underrun раз в секунду, и
/// прогон должен пережить хотя бы один такой тик — иначе голодание в
/// конце окна осталось бы незамеченным (`docs/08-quality.md`, §4).
const TRACK: Duration = Duration::from_millis(700);

/// Длинный трек: он переживает перемотку и доигрывается после неё.
const LONG_TRACK: Duration = Duration::from_secs(2);

/// Короткий трек: он короче кольца pre-roll (4096 кадров ≈ 85 мс) и уходит
/// в него целиком.
const SHORT_TRACK: Duration = Duration::from_millis(50);

/// Ожидание перед перемоткой: за это время кольцо pre-roll наполняется.
const PREFILL_WAIT: Duration = Duration::from_millis(300);

/// Минимум позиции после конца второго трека.
///
/// Второй трек длиной 700 мс; после перехода позиция считается заново, и к
/// моменту конца трека накоплено почти вся его длина. Порог ловит случай,
/// когда второй трек не начался: тогда позиция остаётся нулевой.
const MIN_POSITION: Duration = Duration::from_millis(300);

/// Окно ожидания концов треков: щедрое, тест не зависит от темпа раннера.
const DEADLINE: Duration = Duration::from_secs(30);

/// Шаг опроса событий.
const POLL: Duration = Duration::from_millis(20);

/// Пауза после концов треков: движок шлёт счётчик underrun раз в секунду,
/// поэтому ждём дольше секунды, чтобы последний тик попал в события.
const SETTLE: Duration = Duration::from_millis(1500);

/// Дождаться концов двух треков и дренировать события.
///
/// `ended` — сколько треков должно доиграть.
fn wait_ended(engine: &mut Engine, watch: &mut Watch, ended: usize) -> Duration {
    let started = Instant::now();
    let deadline = started + DEADLINE;
    while watch.ended < ended && Instant::now() < deadline {
        std::thread::sleep(POLL);
        watch.pump(engine);
    }
    // Дренирование: ждём ещё один тик движка и забираем события после него —
    // так «слепое окно» в конце измерения закрывается.
    let settle_deadline = Instant::now() + SETTLE;
    while Instant::now() < settle_deadline {
        std::thread::sleep(POLL);
        watch.pump(engine);
    }
    started.elapsed()
}

/// Движок на null-бэкенде реального времени.
fn engine() -> Engine {
    Engine::start(Box::new(NullBackend::new(NullMode::Realtime))).expect("движок запустился")
}

/// Переход на следующий трек происходит сам: без `Load` руками.
///
/// Ловит дефекты: переход не состоялся (второй трек не начался), переход
/// перезагрузил трек вместо pre-roll, на стыке было голодание кольца
/// (щелчок) или второй трек не доиграл.
#[test]
fn next_track_plays_itself_after_the_current_one_ends() {
    let mut engine = engine();
    engine
        .send(Command::Load {
            source: TrackSource::Silent { duration: TRACK },
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");
    // Следующий трек готовится заранее — перехода без паузы.
    engine
        .send(Command::Prefetch {
            source: TrackSource::Silent { duration: TRACK },
        })
        .expect("команда принята");

    let mut watch = Watch::default();
    let elapsed = wait_ended(&mut engine, &mut watch, 2);

    assert_eq!(
        watch.ended,
        2,
        "второй трек не начался сам: {}",
        watch.report(elapsed)
    );
    assert_eq!(
        watch.loaded,
        1,
        "трек перезагружали вместо перехода по pre-roll: {}",
        watch.report(elapsed)
    );
    assert_eq!(
        watch.underruns,
        0,
        "были голодания кольца — на стыке щелчок: {}",
        watch.report(elapsed)
    );
    assert!(
        watch.position >= MIN_POSITION,
        "второй трек не доиграл: {}",
        watch.report(elapsed)
    );
}

/// Перемотка не ломает подготовленный следующий трек.
///
/// Перемотка очищает кольца, и кольцо pre-roll в том числе: следующий трек
/// должен быть подготовлен заново, с начала. Иначе он продолжился бы с
/// середины, а переход начался бы не там. Трек-преемник здесь короче кольца
/// (4096 кадров): он целиком уходит в pre-roll, и без перемотки декодера
/// готовить его больше нечего — переход начался бы с тишины.
#[test]
fn seek_keeps_the_prefetched_track_playable() {
    let mut engine = engine();
    engine
        .send(Command::Load {
            source: TrackSource::Silent {
                duration: LONG_TRACK,
            },
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");
    engine
        .send(Command::Prefetch {
            source: TrackSource::Silent {
                duration: SHORT_TRACK,
            },
        })
        .expect("команда принята");

    // Даём pre-roll наполниться: следующий трек короче кольца и уходит в
    // него целиком.
    std::thread::sleep(PREFILL_WAIT);
    engine
        .send(Command::Seek {
            position: Duration::from_millis(500),
        })
        .expect("команда принята");

    let mut watch = Watch::default();
    let elapsed = wait_ended(&mut engine, &mut watch, 2);

    assert_eq!(
        watch.ended,
        2,
        "после перемотки второй трек не начался сам: {}",
        watch.report(elapsed)
    );
    assert!(
        watch.position > Duration::ZERO,
        "после перемотки второй трек не звучал: {}",
        watch.report(elapsed)
    );
}

/// Переход на следующий файл: начало второго трека не теряется на стыке.
///
/// Файл отдаётся пакетами по 1152 кадра, и в кольцо pre-roll (4096 кадров)
/// пакет целиком не помещается: часть кадров ждёт в `prefill_pending` и
/// дописывается в кольцо после перехода. Если остаток потеряется, на стыке
/// получится тишина.
#[test]
fn next_file_track_plays_after_the_current_one_ends() {
    let first = fixture_path("autoplay-first.wav");
    let second = fixture_path("autoplay-second.wav");
    write_fixture(&first, common::FIRST);
    write_fixture(&second, common::SECOND);

    let mut engine = engine();
    engine
        .send(Command::Load {
            source: TrackSource::Path(first),
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");
    // Следующий трек готовится заранее — перехода без паузы.
    engine
        .send(Command::Prefetch {
            source: TrackSource::Path(second),
        })
        .expect("команда принята");

    let mut watch = Watch::default();
    let elapsed = wait_ended(&mut engine, &mut watch, 2);

    assert_eq!(
        watch.ended,
        2,
        "второй трек не начался сам: {}",
        watch.report(elapsed)
    );
    assert_eq!(
        watch.loaded,
        1,
        "трек перезагружали вместо перехода по pre-roll: {}",
        watch.report(elapsed)
    );
    assert_eq!(
        watch.underruns,
        0,
        "были голодания кольца — на стыке щелчок: {}",
        watch.report(elapsed)
    );
    assert!(
        watch.position >= MIN_POSITION,
        "начало второго трека потеряно на стыке: {}",
        watch.report(elapsed)
    );
}

/// Транспорт доигрывает трек и останавливается: `Playing` приходит раньше.
#[test]
fn the_transport_reaches_playing_before_the_track_ends() {
    let mut engine = engine();
    engine
        .send(Command::Load {
            source: TrackSource::Silent { duration: TRACK },
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");

    let mut watch = Watch::default();
    let started = Instant::now();
    let deadline = started + DEADLINE;
    while !watch.playing && Instant::now() < deadline {
        std::thread::sleep(POLL);
        watch.pump(&mut engine);
    }
    assert!(
        watch.playing,
        "транспорт не перешёл в Playing: {}",
        watch.report(started.elapsed())
    );
}
