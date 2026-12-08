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

use gladplayer_audio::{Command, TrackSource};

mod common;

use common::{
    FIRST, SECOND, THIRD, TRACK_FRAMES, Watch, capture_engine, fixture_path, wait_frames,
    write_fixture,
};

/// Пауза перед сменой выбора: за это время кольцо pre-roll наполняется
/// кадрами прежнего трека.
const BEFORE_SWITCH: Duration = Duration::from_millis(50);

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
