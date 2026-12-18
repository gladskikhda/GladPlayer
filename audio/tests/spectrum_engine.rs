//! Движок и спектр: команда `SetSpectrum`, событие `Event::Spectrum`,
//! сброс при смене трека и независимость звука от анализатора (M4-5).

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use gladplayer_audio::engine::Engine;
use gladplayer_audio::event::{Event, Transport};
use gladplayer_audio::output::null::{NullBackend, NullMode};
use gladplayer_audio::spectrum::{F_MAX, F_MIN, SPECTRUM_BINS};
use gladplayer_audio::{Command, TrackSource};

/// Частота сэмплов фикстуры, Гц.
const RATE: u32 = 48_000;

/// Частота тона фикстуры, Гц.
const TONE_HZ: f32 = 1000.0;

/// Амплитуда тона фикстуры.
const AMPLITUDE: f32 = 0.5;

/// Длительность фикстуры, секунды.
const SECONDS: usize = 4;

/// Окно ожидания события: щедрое, тест не зависит от темпа раннера.
const WAIT: Duration = Duration::from_secs(10);

/// Шаг опроса событий.
const POLL: Duration = Duration::from_millis(5);

/// Индекс лог-группы для частоты по формуле `docs/04-audio.md` §8.
fn group_of(frequency: f32) -> usize {
    let position = (frequency / F_MIN).ln() / (F_MAX / F_MIN).ln() * SPECTRUM_BINS as f32;
    position.floor() as usize
}

/// Движок на null-бэкенде реального времени.
fn engine() -> Engine {
    Engine::start(Box::new(NullBackend::new(NullMode::Realtime))).expect("движок запустился")
}

/// Записать WAV: 48 кГц, стерео, 16 бит.
fn write_wav(path: &Path, data: &[u8]) {
    let mut header = Vec::with_capacity(44);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    header.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    header.extend_from_slice(&RATE.to_le_bytes());
    header.extend_from_slice(&(RATE * 4).to_le_bytes());
    header.extend_from_slice(b"\x04\0\x10\0data");
    header.extend_from_slice(&(data.len() as u32).to_le_bytes());
    header.extend_from_slice(data);
    std::fs::write(path, header).expect("фикстура записана");
}

/// Записать WAV-фикстуру с синусом.
fn write_sine_fixture(path: &Path) {
    let frames = RATE as usize * SECONDS;
    let mut data = Vec::with_capacity(frames * 4);
    for frame in 0..frames {
        let phase = std::f32::consts::TAU * TONE_HZ * frame as f32 / RATE as f32;
        let sample = (AMPLITUDE * phase.sin() * 32767.0) as i16;
        data.extend_from_slice(&sample.to_le_bytes());
        data.extend_from_slice(&sample.to_le_bytes());
    }
    write_wav(path, &data);
}

/// Забрать все накопленные события.
fn drain(engine: &Engine) -> Vec<Event> {
    let mut events = Vec::new();
    while let Ok(event) = engine.events().try_recv() {
        events.push(event);
    }
    events
}

#[test]
fn spectrum_events_carry_the_tone_near_30hz() {
    let path = common::fixture_path("spectrum-tone.wav");
    write_sine_fixture(&path);
    let mut engine = engine();
    engine
        .send(Command::SetSpectrum { enabled: true })
        .expect("команда принята");
    engine
        .send(Command::Load {
            source: TrackSource::Path(path),
            position: Duration::ZERO,
        })
        .expect("команда принята");

    let deadline = Instant::now() + WAIT;
    let mut first: Option<[f32; SPECTRUM_BINS]> = None;
    let mut position = Duration::ZERO;
    let mut saw_playing = false;
    while first.is_none() {
        for event in drain(&engine) {
            match event {
                Event::Position(value) => position = value,
                Event::StateChanged(Transport::Playing) => saw_playing = true,
                Event::Spectrum { bins } if first.is_none() => first = Some(bins),
                _ => {}
            }
        }
        assert!(
            Instant::now() < deadline,
            "не пришло ни одного Event::Spectrum"
        );
        std::thread::sleep(POLL);
    }

    let bins = first.expect("первое событие спектра");
    let expected = group_of(TONE_HZ);
    assert!(
        bins[expected] > 0.5,
        "ожидали ненулевой тон в группе {expected}: {}",
        bins[expected]
    );
    let (peak, _) = bins
        .iter()
        .copied()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .expect("48 бинов");
    assert!(
        (expected.saturating_sub(1)..=expected + 1).contains(&peak),
        "пик в группе {peak}, ожидали около {expected}"
    );

    // За секунду звука — около 30 событий (считаем по позиции движка, а не
    // по настенным часам: на Windows шаг `sleep` 15,6 мс замедляет
    // null-бэкенд в режиме реального времени).
    let start = position;
    let mut last = position;
    let mut count = 0usize;
    let deadline = Instant::now() + WAIT;
    while last.saturating_sub(start) < Duration::from_secs(1) {
        for event in drain(&engine) {
            match event {
                Event::Spectrum { .. } => count += 1,
                Event::Position(value) => last = value,
                Event::StateChanged(Transport::Playing) => saw_playing = true,
                _ => {}
            }
        }
        assert!(
            Instant::now() < deadline,
            "позиция не дошла до секунды: {last:?} (start {start:?})"
        );
        std::thread::sleep(POLL);
    }
    assert!(saw_playing, "трек должен играть");
    assert!(
        (15..=40).contains(&count),
        "за секунду звука пришло {count} событий спектра, ожидали около 30"
    );
}

#[test]
fn disabling_stops_spectrum_events() {
    let path = common::fixture_path("spectrum-disable.wav");
    write_sine_fixture(&path);
    let mut engine = engine();
    engine
        .send(Command::SetSpectrum { enabled: true })
        .expect("команда принята");
    engine
        .send(Command::Load {
            source: TrackSource::Path(path),
            position: Duration::ZERO,
        })
        .expect("команда принята");

    let deadline = Instant::now() + WAIT;
    loop {
        if drain(&engine)
            .iter()
            .any(|event| matches!(event, Event::Spectrum { .. }))
        {
            break;
        }
        assert!(Instant::now() < deadline, "спектр не включился");
        std::thread::sleep(POLL);
    }

    engine
        .send(Command::SetSpectrum { enabled: false })
        .expect("команда принята");
    // Даём движку применить команду и выбросить события в пути.
    let settle = Instant::now() + Duration::from_millis(150);
    while Instant::now() < settle {
        drain(&engine);
        std::thread::sleep(POLL);
    }

    let quiet = Instant::now() + Duration::from_millis(300);
    let mut stray = 0usize;
    while Instant::now() < quiet {
        stray += drain(&engine)
            .iter()
            .filter(|event| matches!(event, Event::Spectrum { .. }))
            .count();
        std::thread::sleep(POLL);
    }
    assert_eq!(stray, 0, "после выключения события спектра идти не должны");
}

#[test]
fn load_resets_the_smoothing() {
    let path = common::fixture_path("spectrum-reset.wav");
    write_sine_fixture(&path);
    let mut engine = engine();
    engine
        .send(Command::SetSpectrum { enabled: true })
        .expect("команда принята");
    engine
        .send(Command::Load {
            source: TrackSource::Path(path),
            position: Duration::ZERO,
        })
        .expect("команда принята");

    let group = group_of(TONE_HZ);
    let deadline = Instant::now() + WAIT;
    let mut heard = false;
    while !heard {
        for event in drain(&engine) {
            if let Event::Spectrum { bins } = event
                && bins[group] > 0.5
            {
                heard = true;
                break;
            }
        }
        assert!(Instant::now() < deadline, "тон не дошёл до спектра");
        std::thread::sleep(POLL);
    }

    // Новый трек — тишина: после сброса сглаживания бины должны быть нулевыми
    // с первого же события, а не затухать от прежнего тона.
    engine
        .send(Command::Load {
            source: TrackSource::Silent {
                duration: Duration::from_secs(5),
            },
            position: Duration::ZERO,
        })
        .expect("команда принята");

    let deadline = Instant::now() + WAIT;
    let mut loaded = false;
    let mut first_after: Option<[f32; SPECTRUM_BINS]> = None;
    while first_after.is_none() {
        for event in drain(&engine) {
            match event {
                Event::Loaded { .. } => loaded = true,
                Event::Spectrum { bins } if loaded => first_after = Some(bins),
                _ => {}
            }
        }
        assert!(Instant::now() < deadline, "тишина не дала события спектра");
        std::thread::sleep(POLL);
    }
    let bins = first_after.expect("событие после загрузки");
    assert!(
        bins.iter().all(|&value| value == 0.0),
        "сглаживание не сброшено при загрузке: {:?}",
        bins[group]
    );
}

#[test]
fn the_analyzer_does_not_change_the_audio() {
    let path = common::fixture_path("spectrum-audio.wav");
    common::write_fixture(&path, common::FIRST);
    let (mut engine, backend) = common::capture_engine(vec![common::FIRST]);
    engine
        .send(Command::SetSpectrum { enabled: true })
        .expect("команда принята");
    engine
        .send(Command::Load {
            source: TrackSource::Path(path),
            position: Duration::ZERO,
        })
        .expect("команда принята");

    let deadline = Instant::now() + common::DEADLINE;
    while backend.frames(0) == 0 {
        assert!(Instant::now() < deadline, "выход не появился");
        std::thread::sleep(common::POLL);
    }
    let tail = backend.tail(512);
    assert_eq!(tail.len(), 512);
    assert!(
        tail.iter()
            .all(|sample| (sample - common::FIRST).abs() < common::VALUE_EPS),
        "анализатор повлиял на выход"
    );
}

#[test]
fn commands_and_events_stay_clone_and_debug() {
    fn assert_clone_debug<T: Clone + std::fmt::Debug>() {}
    assert_clone_debug::<Command>();
    assert_clone_debug::<Event>();
}
