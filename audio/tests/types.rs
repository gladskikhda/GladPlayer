//! Типы обмена: команды, события, источник трека, эквалайзер, ошибки.

use std::path::PathBuf;
use std::time::Duration;

use gladplayer_audio::event::{AudioError, EndReason, Event, Transport};
use gladplayer_audio::{Command, EqBands, TrackSource};

#[test]
fn command_covers_transport_and_device_selection() {
    let commands = [
        Command::Load {
            source: TrackSource::Silent {
                duration: Duration::from_secs(1),
            },
            position: Duration::ZERO,
        },
        Command::Prefetch {
            source: TrackSource::Path(PathBuf::from("next.flac")),
        },
        Command::Play,
        Command::Pause,
        Command::Stop,
        Command::Seek {
            position: Duration::from_secs(30),
        },
        Command::SetVolume(0.5),
        Command::SetEq {
            enabled: true,
            bands: EqBands::default(),
        },
        Command::Next,
        Command::Prev,
        Command::SetOutput {
            device: Some("null".to_owned()),
        },
    ];
    assert_eq!(commands.len(), 11);
    // Команды клонируются: очередь команд отдаёт копии.
    let copy = commands[2].clone();
    assert!(matches!(copy, Command::Play));
}

#[test]
fn event_carries_position_transport_and_errors() {
    let events = [
        Event::Position(Duration::from_millis(500)),
        Event::StateChanged(Transport::Playing),
        Event::TrackEnded {
            reason: EndReason::Eof,
        },
        Event::Loaded {
            duration: Some(Duration::from_secs(180)),
            sample_rate: 44_100,
            channels: 2,
            codec: "flac",
        },
        Event::Underrun { count: 12 },
        Event::DeviceLost,
        Event::Error(AudioError::DeviceUnavailable),
    ];
    assert_eq!(events.len(), 7);
    // События клонируются: UI получает их по каналу.
    let copy = events[0].clone();
    assert!(matches!(copy, Event::Position(_)));
}

#[test]
fn end_reasons_are_distinct() {
    assert_ne!(EndReason::Eof, EndReason::Replaced);
    assert_ne!(EndReason::Replaced, EndReason::Failed);
    assert_ne!(EndReason::Eof, EndReason::Failed);
}

#[test]
fn transport_starts_stopped() {
    assert_eq!(Transport::default(), Transport::Stopped);
    assert_ne!(Transport::default(), Transport::Playing);
    assert_ne!(Transport::Loading, Transport::Paused);
}

#[test]
fn audio_error_messages_are_readable() {
    assert_eq!(
        AudioError::DeviceUnavailable.to_string(),
        "устройство вывода недоступно"
    );
    assert_eq!(
        AudioError::Open("трек.mp3".to_owned()).to_string(),
        "не удалось открыть файл: трек.mp3"
    );
    assert_eq!(
        AudioError::UnsupportedFormat("ogg".to_owned()).to_string(),
        "неизвестный формат: ogg"
    );
    assert_eq!(
        AudioError::Decode("битый поток".to_owned()).to_string(),
        "ошибка декодера: битый поток"
    );
    assert_eq!(
        AudioError::Resample("частота".to_owned()).to_string(),
        "ошибка ресемплера: частота"
    );
    assert_eq!(
        AudioError::Device("нет устройства".to_owned()).to_string(),
        "ошибка устройства вывода: нет устройства"
    );
}

#[test]
fn eq_bands_default_is_flat_and_disabled() {
    let bands = EqBands::default();
    assert!(!bands.enabled);
    assert_eq!(bands.preamp_db, 0.0);
    // Полосы — фиксированная сетка из 10 значений (docs/04-audio.md, §7).
    assert_eq!(bands.bands.len(), 10);
    assert_eq!(bands.bands, [0.0; 10]);
    // Набор полос копируется: значения можно хранить и сравнивать.
    let copy = bands;
    assert_eq!(copy, bands);
}

#[test]
fn track_source_distinguishes_file_and_silence() {
    let file = TrackSource::Path(PathBuf::from("track.flac"));
    let silence = TrackSource::Silent {
        duration: Duration::from_secs(2),
    };
    assert_ne!(file, silence);
    assert_eq!(file.clone(), TrackSource::Path(PathBuf::from("track.flac")));
    assert_eq!(
        silence,
        TrackSource::Silent {
            duration: Duration::from_secs(2)
        }
    );
}
