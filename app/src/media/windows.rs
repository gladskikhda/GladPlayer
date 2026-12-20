//! Бэкенд SMTC для Windows (M5-2, D5, ADR-0027).
//!
//! Привязывает системный медиа-виджет к окну приложения через
//! `ISystemMediaTransportControlsInterop`, публикует метаданные, статус и
//! позицию, а кнопки виджета шлёт в канал как `MediaAction` и будит UI
//! через `request_repaint`. UI-поток SMTC не ждёт (INV-4).
//!
//! Узкий `unsafe` разрешён ADR-0027 только этому модулю (INV-6):
//! единственный `unsafe`-вызов — `GetForWindow`, без него SMTC к окну
//! не привязать.

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use egui::Context;
use raw_window_handle::RawWindowHandle;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
    SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
    SystemMediaTransportControlsTimelineProperties,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::core::{HSTRING, factory};

use super::{MediaAction, MediaBackend, MediaSnapshot};

/// Единиц по 100 нс в секунде (`TimeSpan` WinRT).
const TICKS_PER_SECOND: i64 = 10_000_000;

/// Запустить SMTC-бэкенд для окна приложения.
///
/// `window` должен быть `Win32`: SMTC привязывается к `HWND` окна.
/// Ошибка создания SMTC — `Err`, `MediaService` пишет `warn!` и работает
/// без системного виджета.
pub(super) fn start(
    ctx: &Context,
    window: RawWindowHandle,
) -> Result<Box<dyn MediaBackend>, String> {
    let RawWindowHandle::Win32(handle) = window else {
        return Err("SMTC требует дескриптор окна Win32".to_owned());
    };
    let hwnd = HWND(handle.hwnd.get() as *mut c_void);
    let interop: ISystemMediaTransportControlsInterop =
        factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()
            .map_err(|error| format!("не удалось получить фабрику SMTC: {error}"))?;
    // SAFETY: `hwnd` — валидный дескриптор живого окна eframe, а `interop` —
    // фабрика WinRT-класса `Windows.Media.SystemMediaTransportControls`,
    // полученная `factory`; интерфейс SMTC привязан к этому окну и живёт
    // не дольше бэкенда, которым владеет окно.
    let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd) }
        .map_err(|error| format!("не удалось получить SMTC для окна: {error}"))?;
    enable_controls(&controls)
        .map_err(|error| format!("не удалось настроить кнопки SMTC: {error}"))?;

    let (sender, actions) = mpsc::channel();
    let repaint = ctx.clone();
    let handler = TypedEventHandler::<
        SystemMediaTransportControls,
        SystemMediaTransportControlsButtonPressedEventArgs,
    >::new(move |_sender, args| {
        let button = args.ok()?.Button()?;
        if let Some(action) = button_action(button) {
            let _ = sender.send(action);
            repaint.request_repaint();
        }
        Ok(())
    });
    controls
        .ButtonPressed(&handler)
        .map_err(|error| format!("не удалось подписаться на кнопки SMTC: {error}"))?;

    Ok(Box::new(SmtcBackend { controls, actions }))
}

/// Включить виджет и кнопки, которыми он управляет (решение владельца 3).
fn enable_controls(controls: &SystemMediaTransportControls) -> windows::core::Result<()> {
    controls.SetIsEnabled(true)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsStopEnabled(true)?;
    controls.SetIsNextEnabled(true)?;
    controls.SetIsPreviousEnabled(true)?;
    Ok(())
}

/// Бэкенд SMTC: контроллер окна и канал действий от его кнопок.
struct SmtcBackend {
    controls: SystemMediaTransportControls,
    actions: Receiver<MediaAction>,
}

impl MediaBackend for SmtcBackend {
    fn publish(&mut self, snapshot: &MediaSnapshot) {
        if let Err(error) = publish_snapshot(&self.controls, snapshot) {
            tracing::warn!(%error, "не удалось обновить системный медиа-виджет SMTC");
        }
    }

    fn actions(&mut self) -> Vec<MediaAction> {
        let mut actions = Vec::new();
        while let Ok(action) = self.actions.try_recv() {
            actions.push(action);
        }
        actions
    }
}

/// Опубликовать снимок в SMTC: метаданные, статус, доступность кнопок и таймлайн.
fn publish_snapshot(
    controls: &SystemMediaTransportControls,
    snapshot: &MediaSnapshot,
) -> windows::core::Result<()> {
    let updater = controls.DisplayUpdater()?;
    updater.SetType(MediaPlaybackType::Music)?;
    let properties = updater.MusicProperties()?;
    let fields = metadata_fields(snapshot);
    properties.SetTitle(&HSTRING::from(fields.title.as_str()))?;
    properties.SetArtist(&HSTRING::from(fields.artist.as_deref().unwrap_or_default()))?;
    properties.SetAlbumTitle(&HSTRING::from(fields.album.as_deref().unwrap_or_default()))?;
    updater.Update()?;

    controls.SetPlaybackStatus(playback_status(snapshot))?;
    controls.SetIsNextEnabled(snapshot.can_next)?;
    controls.SetIsPreviousEnabled(snapshot.can_previous)?;

    let (start, end, position) = timeline_spans(snapshot);
    let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
    timeline.SetStartTime(start)?;
    timeline.SetEndTime(end)?;
    timeline.SetMinSeekTime(start)?;
    timeline.SetMaxSeekTime(end)?;
    timeline.SetPosition(position)?;
    controls.UpdateTimelineProperties(&timeline)?;
    Ok(())
}

/// Статус SMTC по снимку: играет, пауза (позиция не в нуле) или стоп.
fn playback_status(snapshot: &MediaSnapshot) -> MediaPlaybackStatus {
    if snapshot.playing {
        MediaPlaybackStatus::Playing
    } else if snapshot.position.is_zero() {
        MediaPlaybackStatus::Stopped
    } else {
        MediaPlaybackStatus::Paused
    }
}

/// Поля метаданных для `MusicDisplayProperties`.
#[derive(Debug, PartialEq, Eq)]
struct MetadataFields {
    /// Название трека; пустая строка допустима.
    title: String,
    /// Исполнитель; пустые строки не задаются.
    artist: Option<String>,
    /// Альбом; пустые строки не задаются.
    album: Option<String>,
}

/// Собрать поля метаданных из снимка, отбрасывая пустые значения.
fn metadata_fields(snapshot: &MediaSnapshot) -> MetadataFields {
    MetadataFields {
        title: snapshot.title.clone(),
        artist: non_empty(snapshot.artist.as_deref()),
        album: non_empty(snapshot.album.as_deref()),
    }
}

/// Непустое значение как owned-строка.
fn non_empty(value: Option<&str>) -> Option<String> {
    value.filter(|text| !text.is_empty()).map(str::to_owned)
}

/// Границы и позиция таймлайна SMTC в единицах `TimeSpan` (100 нс).
///
/// Без длительности конец совпадает с позицией, а позиция не выходит за
/// конец трека.
fn timeline_spans(snapshot: &MediaSnapshot) -> (TimeSpan, TimeSpan, TimeSpan) {
    let end_duration = snapshot.duration.unwrap_or(snapshot.position);
    let position_duration = snapshot.position.min(end_duration);
    (
        TimeSpan { Duration: 0 },
        TimeSpan {
            Duration: duration_ticks(end_duration),
        },
        TimeSpan {
            Duration: duration_ticks(position_duration),
        },
    )
}

/// `Duration` в 100-нс единицах WinRT без переполнения.
fn duration_ticks(duration: Duration) -> i64 {
    let seconds = i64::try_from(duration.as_secs()).unwrap_or(i64::MAX / TICKS_PER_SECOND);
    seconds
        .saturating_mul(TICKS_PER_SECOND)
        .saturating_add(i64::from(duration.subsec_nanos() / 100))
}

/// Кнопка SMTC → действие модели; неподдерживаемые кнопки игнорируются.
fn button_action(button: SystemMediaTransportControlsButton) -> Option<MediaAction> {
    match button {
        SystemMediaTransportControlsButton::Play => Some(MediaAction::Play),
        SystemMediaTransportControlsButton::Pause => Some(MediaAction::Pause),
        SystemMediaTransportControlsButton::Stop => Some(MediaAction::Stop),
        SystemMediaTransportControlsButton::Next => Some(MediaAction::Next),
        SystemMediaTransportControlsButton::Previous => Some(MediaAction::Previous),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Снимок для тестов.
    fn snapshot() -> MediaSnapshot {
        MediaSnapshot {
            title: "Song".to_owned(),
            artist: Some("Artist".to_owned()),
            album: Some("Album".to_owned()),
            duration: Some(Duration::from_secs(150)),
            position: Duration::from_millis(10_000),
            playing: true,
            can_next: true,
            can_previous: false,
        }
    }

    /// Кнопки SMTC отображаются в действия модели, остальные игнорируются.
    #[test]
    fn smtc_buttons_map_to_actions() {
        let buttons = [
            (SystemMediaTransportControlsButton::Play, MediaAction::Play),
            (
                SystemMediaTransportControlsButton::Pause,
                MediaAction::Pause,
            ),
            (SystemMediaTransportControlsButton::Stop, MediaAction::Stop),
            (SystemMediaTransportControlsButton::Next, MediaAction::Next),
            (
                SystemMediaTransportControlsButton::Previous,
                MediaAction::Previous,
            ),
        ];
        for (button, action) in buttons {
            assert_eq!(button_action(button), Some(action));
        }
        for button in [
            SystemMediaTransportControlsButton::Record,
            SystemMediaTransportControlsButton::FastForward,
            SystemMediaTransportControlsButton::Rewind,
        ] {
            assert_eq!(button_action(button), None);
        }
    }

    /// Таймлайн берёт длительность и позицию снимка в 100-нс единицах.
    #[test]
    fn timeline_uses_duration_and_position() {
        let (start, end, position) = timeline_spans(&snapshot());

        assert_eq!(start.Duration, 0);
        assert_eq!(end.Duration, 1_500_000_000);
        assert_eq!(position.Duration, 100_000_000);
    }

    /// Позиция за концом трека не выходит за таймлайн.
    #[test]
    fn timeline_clamps_position_to_duration() {
        let mut snapshot = snapshot();
        snapshot.position = Duration::from_secs(200);
        let (_, end, position) = timeline_spans(&snapshot);

        assert_eq!(end.Duration, 1_500_000_000);
        assert_eq!(position.Duration, end.Duration);
    }

    /// Снимок без исполнителя и с пустым альбомом не паникует и не ставит пустые поля.
    #[test]
    fn metadata_fields_are_empty_safe() {
        let snapshot = MediaSnapshot {
            title: "Song".to_owned(),
            artist: None,
            album: Some(String::new()),
            duration: None,
            position: Duration::ZERO,
            playing: false,
            can_next: false,
            can_previous: false,
        };

        let fields = metadata_fields(&snapshot);

        assert_eq!(fields.title, "Song");
        assert_eq!(fields.artist, None);
        assert_eq!(fields.album, None);
    }
}
