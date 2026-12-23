//! Граница между треками: что именно дошло до устройства.
//!
//! Тесты смотрят на сам выход, а не на события: бэкенд-захватчик считает
//! кадры каждого трека по постоянной величине сэмпла. Так видно то, чего
//! не видно в событиях:
//!
//! - потерю кадров уходящего трека на стыке (`docs/04-audio.md`, §5);
//! - подмену трека, когда приложение меняет выбор.
//!
//! **Режим `realtime`:** null-бэкенд зовёт колбэк с темпом реального
//! времени, поэтому позиция и голодания кольца видны честно. Окна
//! ожидания щедрые: перегруженный раннер отдаёт темп ниже реального
//! времени, и тест не должен падать из-за планировщика ОС.

use std::time::Duration;

use gladplayer_audio::event::Event;
use gladplayer_audio::{Command, TrackSource};

mod common;

use common::{
    BLOCK_FRAMES, DEADLINE, FIRST, POLL, SECOND, THIRD, TRACK_FRAMES, Watch, capture_engine,
    fixture_path, wait_frames, write_fixture,
};

/// Пауза перед сменой выбора: за это время кольцо pre-roll наполняется
/// кадрами прежнего трека.
const BEFORE_SWITCH: Duration = Duration::from_millis(50);

/// Кадров, которых должно хватить, чтобы признать звук возобновившимся.
const RESUMED_FRAMES: u64 = 1000;

/// На стыке треков не теряется ни один кадр уходящего трека.
///
/// Трек A играет, трек B готовится в pre-roll. На стыке A должен доиграть
/// целиком: иначе на стыке разрыв (`docs/04-audio.md`, §5).
#[test]
fn the_outgoing_track_loses_no_frames_at_the_boundary() {
    let first = fixture_path("boundary-first.wav");
    let second = fixture_path("boundary-second.wav");
    write_fixture(&first, FIRST);
    write_fixture(&second, SECOND);

    let (mut engine, backend) = capture_engine(vec![FIRST, SECOND]);
    engine
        .send(Command::Load {
            source: TrackSource::Path(first),
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");
    engine
        .send(Command::Prefetch {
            source: TrackSource::Path(second),
        })
        .expect("команда принята");

    let mut watch = Watch::default();
    let elapsed = wait_frames(&mut engine, &backend, 1, TRACK_FRAMES as u64, &mut watch);

    assert_eq!(
        backend.frames(0),
        TRACK_FRAMES as u64,
        "уходящий трек потерял кадры на стыке: {}",
        watch.report(elapsed)
    );
    assert_eq!(
        backend.frames(1),
        TRACK_FRAMES as u64,
        "следующий трек играет не целиком: {}",
        watch.report(elapsed)
    );
    assert_eq!(
        watch.underruns,
        0,
        "на стыке было голодание кольца: {}",
        watch.report(elapsed)
    );
}

/// Приложение может заменить выбор: играет запрошенный трек.
///
/// Пока играет первый трек, приложение присылает `Prefetch` со вторым
/// треком, а потом меняет выбор на третий. Играть должен третий: второй
/// не должен звучать ни одного кадра (`docs/04-audio.md`, §2).
#[test]
fn a_new_prefetch_replaces_the_previous_choice() {
    let first = fixture_path("choice-first.wav");
    let second = fixture_path("choice-second.wav");
    let third = fixture_path("choice-third.wav");
    write_fixture(&first, FIRST);
    write_fixture(&second, SECOND);
    write_fixture(&third, THIRD);

    let (mut engine, backend) = capture_engine(vec![FIRST, SECOND, THIRD]);
    engine
        .send(Command::Load {
            source: TrackSource::Path(first),
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");
    engine
        .send(Command::Prefetch {
            source: TrackSource::Path(second),
        })
        .expect("команда принята");

    // Ждём, пока второй трек ляжет в кольцо pre-roll, и меняем выбор.
    std::thread::sleep(BEFORE_SWITCH);
    engine
        .send(Command::Prefetch {
            source: TrackSource::Path(third),
        })
        .expect("команда принята");

    let mut watch = Watch::default();
    let elapsed = wait_frames(&mut engine, &backend, 2, TRACK_FRAMES as u64, &mut watch);

    assert_eq!(
        backend.frames(2),
        TRACK_FRAMES as u64,
        "запрошенный трек не играет: {}",
        watch.report(elapsed)
    );
    assert_eq!(
        backend.frames(1),
        0,
        "играет прежний выбор, а не запрошенный: {}",
        watch.report(elapsed)
    );
    assert_eq!(
        backend.frames(0),
        TRACK_FRAMES as u64,
        "первый трек играет не целиком: {}",
        watch.report(elapsed)
    );
}

/// Конец трека приходит, когда трек действительно доигран.
///
/// Событие «трек доигран» означает, что кадры дошли до устройства: в этот
/// момент в выходе должен быть весь трек. Раньше событие уходило в момент
/// исчерпания источника, и приложение получало конец трека и позицию 0:00,
/// пока ещё звучал прежний трек (`docs/04-audio.md`, §2).
#[test]
fn the_end_of_the_track_comes_after_its_last_frame() {
    let first = fixture_path("ended-first.wav");
    let second = fixture_path("ended-second.wav");
    write_fixture(&first, FIRST);
    write_fixture(&second, SECOND);

    let (mut engine, backend) = capture_engine(vec![FIRST, SECOND]);
    engine
        .send(Command::Load {
            source: TrackSource::Path(first),
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");
    engine
        .send(Command::Prefetch {
            source: TrackSource::Path(second),
        })
        .expect("команда принята");

    let watch = Watch::default();
    let mut played_at_end = u64::MAX;
    let started = std::time::Instant::now();
    let deadline = started + DEADLINE;
    while played_at_end == u64::MAX && std::time::Instant::now() < deadline {
        std::thread::sleep(POLL);
        for event in engine.pump_events() {
            if let Event::TrackEnded { .. } = event {
                // Считаем кадры сразу: событие пришло, значит трек доиграл.
                played_at_end = backend.frames(0);
                break;
            }
        }
    }
    let elapsed = started.elapsed();

    assert_ne!(
        played_at_end,
        u64::MAX,
        "конец трека не пришёл: {}",
        watch.report(elapsed)
    );
    // Допуск — два блока: последний блок мог ещё не попасть в счётчик.
    assert!(
        played_at_end + 2 * BLOCK_FRAMES as u64 >= TRACK_FRAMES as u64,
        "конец трека пришёл, пока трек ещё звучал: {played_at_end} из {TRACK_FRAMES} кадров; {}",
        watch.report(elapsed)
    );
}

/// Перемотка после конца трека возвращает звук.
///
/// Трек доигран, движок остановился. Перемотка должна снова включить звук:
/// без сброса флага исчерпания источника декодер молчал бы до конца файла
/// (`docs/04-audio.md`, §2).
#[test]
fn seek_after_the_end_restarts_the_track() {
    let track = fixture_path("seek-after-end.wav");
    write_fixture(&track, FIRST);

    let (mut engine, backend) = capture_engine(vec![FIRST]);
    engine
        .send(Command::Load {
            source: TrackSource::Path(track),
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");

    // Ждём конца трека.
    let mut watch = Watch::default();
    let started = std::time::Instant::now();
    let deadline = started + DEADLINE;
    while watch.ended == 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(POLL);
        watch.pump(&mut engine);
    }
    assert_eq!(
        watch.ended,
        1,
        "трек не доиграл: {}",
        watch.report(started.elapsed())
    );

    // Перемотка на начало: трек должен заиграть снова — счётчик кадров
    // вырастет.
    let played_before = backend.frames(0);
    engine
        .send(Command::Seek {
            position: Duration::ZERO,
        })
        .expect("команда принята");

    let started = std::time::Instant::now();
    let deadline = started + DEADLINE;
    while backend.frames(0) < played_before + RESUMED_FRAMES && std::time::Instant::now() < deadline
    {
        std::thread::sleep(POLL);
        watch.pump(&mut engine);
    }
    let elapsed = started.elapsed();

    assert!(
        backend.frames(0) >= played_before + RESUMED_FRAMES,
        "после перемотки звук не возобновился: {}",
        watch.report(elapsed)
    );
}

/// Отмена pre-roll (`Command::CancelPrefetch`) не даёт подготовленному
/// следующему треку прозвучать после окончания текущего.
#[test]
fn cancel_prefetch_drops_the_prepared_track() {
    let first = fixture_path("cancel-first.wav");
    let second = fixture_path("cancel-second.wav");
    write_fixture(&first, FIRST);
    write_fixture(&second, SECOND);

    let (mut engine, backend) = capture_engine(vec![FIRST, SECOND]);
    engine
        .send(Command::Load {
            source: TrackSource::Path(first),
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine.send(Command::Play).expect("команда принята");
    engine
        .send(Command::Prefetch {
            source: TrackSource::Path(second),
        })
        .expect("команда принята");

    std::thread::sleep(BEFORE_SWITCH);
    engine
        .send(Command::CancelPrefetch)
        .expect("отмена pre-roll принята");

    let mut watch = Watch::default();
    let started = std::time::Instant::now();
    let deadline = started + DEADLINE;
    while watch.ended == 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(POLL);
        watch.pump(&mut engine);
    }
    // Небольшая выдержка, чтобы убедиться, что второй трек не пошёл в выход.
    std::thread::sleep(Duration::from_millis(80));
    watch.pump(&mut engine);

    assert_eq!(watch.ended, 1, "первый трек должен завершиться");
    assert_eq!(
        backend.frames(0),
        TRACK_FRAMES as u64,
        "первый трек должен доиграть целиком"
    );
    assert_eq!(
        backend.frames(1),
        0,
        "отменённый pre-roll не должен звучать"
    );
}
