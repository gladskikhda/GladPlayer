//! Бэкенд медиауправления macOS (M5-2, D5, ADR-0027).
//!
//! Подписывается на команды `MPRemoteCommandCenter` (`playCommand`,
//! `pauseCommand`, `togglePlayPauseCommand`, `stopCommand`,
//! `nextTrackCommand`, `previousTrackCommand`) через `block2::RcBlock` и
//! публикует метаданные, позицию и скорость в `MPNowPlayingInfoCenter`.
//! Действия уходят в канал и будят UI через `request_repaint`; UI-поток
//! системный API не ждёт (INV-4).
//!
//! Узкий `unsafe` разрешён ADR-0027 только этому модулю (INV-6): вызовы
//! Objective-C через `send_message` и создание блоков-обработчиков без них
//! невозможны, поскольку биндингов MediaPlayer в дереве нет.

#![allow(unsafe_code)]

use std::ffi::CStr;
use std::sync::{
    Arc, Mutex,
    mpsc::{self, Receiver, Sender},
};

use block2::{DynBlock, RcBlock};
use egui::Context;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, MessageReceiver, Sel};
use objc2_foundation::{NSDictionary, NSMutableDictionary, NSNumber, NSObject, NSString};

use super::{MediaAction, MediaBackend, MediaSnapshot};

/// Классы MediaPlayer framework.
const CLASS_REMOTE_COMMAND_CENTER: &CStr = c"MPRemoteCommandCenter";
const CLASS_NOW_PLAYING_INFO_CENTER: &CStr = c"MPNowPlayingInfoCenter";

/// Селекторы MediaPlayer framework.
const SEL_SHARED_COMMAND_CENTER: &CStr = c"sharedCommandCenter";
const SEL_DEFAULT_CENTER: &CStr = c"defaultCenter";
const SEL_ADD_TARGET_WITH_HANDLER: &CStr = c"addTargetWithHandler:";
const SEL_SET_NOW_PLAYING_INFO: &CStr = c"setNowPlayingInfo:";
const SEL_PLAY_COMMAND: &CStr = c"playCommand";
const SEL_PAUSE_COMMAND: &CStr = c"pauseCommand";
const SEL_TOGGLE_PLAY_PAUSE_COMMAND: &CStr = c"togglePlayPauseCommand";
const SEL_STOP_COMMAND: &CStr = c"stopCommand";
const SEL_NEXT_TRACK_COMMAND: &CStr = c"nextTrackCommand";
const SEL_PREVIOUS_TRACK_COMMAND: &CStr = c"previousTrackCommand";

/// Ключи `MPMediaItemProperty*` и `MPNowPlayingInfoProperty*`: строковые
/// значения NSString-констант MediaPlayer framework.
const KEY_TITLE: &str = "title";
const KEY_ARTIST: &str = "artist";
const KEY_ALBUM_TITLE: &str = "albumTitle";
const KEY_PLAYBACK_DURATION: &str = "playbackDuration";
const KEY_ELAPSED_PLAYBACK_TIME: &str = "MPNowPlayingInfoPropertyElapsedPlaybackTime";
const KEY_PLAYBACK_RATE: &str = "MPNowPlayingInfoPropertyPlaybackRate";

/// Селекторы `MPNowPlayingInfoCenter.playbackState` и `MPRemoteCommand.enabled`.
const SEL_SET_PLAYBACK_STATE: &CStr = c"setPlaybackState:";
const SEL_SET_ENABLED: &CStr = c"setEnabled:";

/// Значения `MPNowPlayingPlaybackState` (MediaPlayer.framework).
const PLAYBACK_STATE_PLAYING: usize = 1;
const PLAYBACK_STATE_PAUSED: usize = 2;
const PLAYBACK_STATE_STOPPED: usize = 3;

/// `MPRemoteCommandHandlerStatusSuccess`.
const REMOTE_COMMAND_SUCCESS: isize = 0;

/// Команды MPRemoteCommandCenter → действия модели.
const COMMANDS: [(&CStr, MediaAction); 6] = [
    (SEL_PLAY_COMMAND, MediaAction::Play),
    (SEL_PAUSE_COMMAND, MediaAction::Pause),
    (SEL_TOGGLE_PLAY_PAUSE_COMMAND, MediaAction::PlayPause),
    (SEL_STOP_COMMAND, MediaAction::Stop),
    (SEL_NEXT_TRACK_COMMAND, MediaAction::Next),
    (SEL_PREVIOUS_TRACK_COMMAND, MediaAction::Previous),
];

/// Запустить бэкенд macOS: подписка на команды и проверка центра
/// «Сейчас играет».
///
/// Если классы MediaPlayer недоступны, возвращается `Err`: `MediaService`
/// пишет `warn!` и работает без системного виджета.
pub(super) fn start(ctx: &Context) -> Result<Box<dyn MediaBackend>, String> {
    let remote_class = AnyClass::get(CLASS_REMOTE_COMMAND_CENTER)
        .ok_or_else(|| "класс MPRemoteCommandCenter недоступен".to_owned())?;
    let center = send_object(remote_class, SEL_SHARED_COMMAND_CENTER)
        .ok_or_else(|| "MPRemoteCommandCenter::sharedCommandCenter вернул nil".to_owned())?;
    now_playing_info_center()?;

    let (sender, actions) = mpsc::channel();
    let sender = Arc::new(Mutex::new(sender));
    for (selector, action) in COMMANDS {
        register_command(&center, selector, action, Arc::clone(&sender), ctx)?;
    }

    Ok(Box::new(MacBackend { actions }))
}

/// Отправить сообщение без аргументов, возвращающее объект (`+0`, autoreleased).
fn send_object<R: MessageReceiver>(receiver: R, selector: &CStr) -> Option<Retained<AnyObject>> {
    // SAFETY: `selector` — селектор MediaPlayer, возвращающий autoreleased
    // объект (+0); `*mut AnyObject` соответствует `id`.
    let pointer: *mut AnyObject =
        unsafe { receiver.send_message::<(), *mut AnyObject>(Sel::register(selector), ()) };
    // SAFETY: указатель только что возвращён `objc_msgSend`; null допустим,
    // владение берётся через `retain_autoreleased` (+1).
    unsafe { Retained::retain_autoreleased(pointer) }
}

/// Подписать команду `MPRemoteCommandCenter` на действие модели.
///
/// `Sender<MediaAction>` не `Sync`, а `MPRemoteCommandCenter` вызывает блок на
/// внутренних очередях GCD (потенциально конкурентно), поэтому канал обёрнут в
/// `Arc<Mutex<...>>` (INV-6).
fn register_command(
    center: &AnyObject,
    selector: &CStr,
    action: MediaAction,
    sender: Arc<Mutex<Sender<MediaAction>>>,
    ctx: &Context,
) -> Result<(), String> {
    let command = send_object(center, selector)
        .ok_or_else(|| format!("MPRemoteCommandCenter не вернул команду {selector:?}"))?;
    let repaint = ctx.clone();
    let block: RcBlock<dyn Fn(*mut AnyObject) -> isize> =
        RcBlock::new(move |_event: *mut AnyObject| -> isize {
            if let Ok(guard) = sender.lock() {
                let _ = guard.send(action);
            }
            repaint.request_repaint();
            REMOTE_COMMAND_SUCCESS
        });
    let block: &DynBlock<dyn Fn(*mut AnyObject) -> isize> = &block;
    // SAFETY: `command` — объект MPRemoteCommand; `addTargetWithHandler:`
    // принимает блок обработчика события и возвращает токен-цель (+0).
    let target: *mut AnyObject = unsafe {
        (&*command)
            .send_message::<_, *mut AnyObject>(Sel::register(SEL_ADD_TARGET_WITH_HANDLER), (block,))
    };
    // SAFETY: токен может быть null; удерживаем его до конца процесса,
    // чтобы команда не потеряла обработчик (снятие в Drop не требуется).
    std::mem::forget(unsafe { Retained::retain_autoreleased(target) });
    Ok(())
}

/// Бэкенд macOS: только канал действий; `MPNowPlayingInfoCenter` берётся
/// по `defaultCenter` при публикации (его `Retained` не `Send`).
struct MacBackend {
    actions: Receiver<MediaAction>,
}

impl MediaBackend for MacBackend {
    fn publish(&mut self, snapshot: &MediaSnapshot) {
        let result =
            now_playing_info_center().and_then(|center| set_now_playing_info(&center, snapshot));
        if let Err(error) = result {
            tracing::warn!(%error, "не удалось обновить MPNowPlayingInfoCenter");
        }
        update_command_enabled(snapshot.can_next, snapshot.can_previous);
    }

    fn actions(&mut self) -> Vec<MediaAction> {
        let mut actions = Vec::new();
        while let Ok(action) = self.actions.try_recv() {
            actions.push(action);
        }
        actions
    }
}

/// Центр «Сейчас играет» по умолчанию.
fn now_playing_info_center() -> Result<Retained<AnyObject>, String> {
    let class = AnyClass::get(CLASS_NOW_PLAYING_INFO_CENTER)
        .ok_or_else(|| "класс MPNowPlayingInfoCenter недоступен".to_owned())?;
    send_object(class, SEL_DEFAULT_CENTER)
        .ok_or_else(|| "MPNowPlayingInfoCenter::defaultCenter вернул nil".to_owned())
}

/// Опубликовать снимок в `MPNowPlayingInfoCenter`.
fn set_now_playing_info(center: &AnyObject, snapshot: &MediaSnapshot) -> Result<(), String> {
    let info = now_playing_info(snapshot);
    let info: &NSDictionary<NSString, NSObject> = &info;
    // SAFETY: `center` — объект MPNowPlayingInfoCenter; `setNowPlayingInfo:`
    // принимает NSDictionary<NSString*, id>* и сам удерживает словарь.
    let _: () =
        unsafe { center.send_message::<_, ()>(Sel::register(SEL_SET_NOW_PLAYING_INFO), (info,)) };
    let playback_state = if snapshot.playing {
        PLAYBACK_STATE_PLAYING
    } else if snapshot.title.is_empty() && snapshot.position.is_zero() {
        PLAYBACK_STATE_STOPPED
    } else {
        PLAYBACK_STATE_PAUSED
    };
    // SAFETY: `center` — MPNowPlayingInfoCenter; `setPlaybackState:` принимает
    // `MPNowPlayingPlaybackState` (`NSUInteger` = `usize`).
    let _: () = unsafe {
        center.send_message::<_, ()>(Sel::register(SEL_SET_PLAYBACK_STATE), (playback_state,))
    };
    Ok(())
}

/// Обновить доступность кнопок «дальше» / «назад» в `MPRemoteCommandCenter`.
fn update_command_enabled(can_next: bool, can_previous: bool) {
    let Some(remote_class) = AnyClass::get(CLASS_REMOTE_COMMAND_CENTER) else {
        return;
    };
    let Some(center) = send_object(remote_class, SEL_SHARED_COMMAND_CENTER) else {
        return;
    };
    for (selector, enabled) in [
        (SEL_NEXT_TRACK_COMMAND, can_next),
        (SEL_PREVIOUS_TRACK_COMMAND, can_previous),
    ] {
        if let Some(command) = send_object(&*center, selector) {
            let flag = objc2::runtime::Bool::new(enabled);
            // SAFETY: `command` — MPRemoteCommand; `setEnabled:` принимает ObjC `BOOL`.
            let _: () = unsafe {
                (&*command).send_message::<_, ()>(Sel::register(SEL_SET_ENABLED), (flag,))
            };
        }
    }
}

/// Словарь `nowPlayingInfo` из снимка состояния.
fn now_playing_info(snapshot: &MediaSnapshot) -> Retained<NSMutableDictionary<NSString, NSObject>> {
    let info = NSMutableDictionary::<NSString, NSObject>::new();
    insert_string(&info, KEY_TITLE, &snapshot.title);
    if let Some(artist) = non_empty(snapshot.artist.as_deref()) {
        insert_string(&info, KEY_ARTIST, artist);
    }
    if let Some(album) = non_empty(snapshot.album.as_deref()) {
        insert_string(&info, KEY_ALBUM_TITLE, album);
    }
    if let Some(duration) = snapshot.duration {
        insert_number(&info, KEY_PLAYBACK_DURATION, duration.as_secs_f64());
    }
    insert_number(
        &info,
        KEY_ELAPSED_PLAYBACK_TIME,
        snapshot.position.as_secs_f64(),
    );
    insert_number(
        &info,
        KEY_PLAYBACK_RATE,
        if snapshot.playing { 1.0 } else { 0.0 },
    );
    info
}

/// Непустое значение как строка.
fn non_empty(value: Option<&str>) -> Option<&str> {
    value.filter(|text| !text.is_empty())
}

/// Положить строку в словарь `nowPlayingInfo`.
fn insert_string(dict: &NSMutableDictionary<NSString, NSObject>, key: &str, value: &str) {
    let key = NSString::from_str(key);
    let value = NSString::from_str(value);
    dict.insert(&*key, &*value);
}

/// Положить число в словарь `nowPlayingInfo`.
fn insert_number(dict: &NSMutableDictionary<NSString, NSObject>, key: &str, value: f64) {
    let key = NSString::from_str(key);
    let value = NSNumber::new_f64(value);
    dict.insert(&*key, &*value);
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// Снимок для тестов.
    fn snapshot() -> MediaSnapshot {
        MediaSnapshot {
            title: "Song".to_owned(),
            artist: Some("Artist".to_owned()),
            album: Some("Album".to_owned()),
            duration: Some(Duration::from_secs(150)),
            position: Duration::from_millis(1500),
            playing: true,
            can_next: true,
            can_previous: false,
        }
    }

    /// Значение словаря по строковому ключу.
    fn value(info: &NSDictionary<NSString, NSObject>, key: &str) -> Retained<NSObject> {
        let key = NSString::from_str(key);
        info.objectForKey(&key)
            .expect("ключ должен быть в словаре nowPlayingInfo")
    }

    /// Снимок раскладывается в словарь с нужными ключами, типами и значениями.
    #[test]
    fn now_playing_info_maps_snapshot_fields() {
        let info = now_playing_info(&snapshot());
        let info: &NSDictionary<NSString, NSObject> = &info;

        let title = value(info, KEY_TITLE)
            .downcast::<NSString>()
            .expect("title должен быть NSString");
        assert_eq!(title.to_string(), "Song");
        let artist = value(info, KEY_ARTIST)
            .downcast::<NSString>()
            .expect("artist должен быть NSString");
        assert_eq!(artist.to_string(), "Artist");
        let album = value(info, KEY_ALBUM_TITLE)
            .downcast::<NSString>()
            .expect("albumTitle должен быть NSString");
        assert_eq!(album.to_string(), "Album");
        let duration = value(info, KEY_PLAYBACK_DURATION)
            .downcast::<NSNumber>()
            .expect("playbackDuration должен быть NSNumber");
        assert_eq!(duration.as_f64(), 150.0);
        let elapsed = value(info, KEY_ELAPSED_PLAYBACK_TIME)
            .downcast::<NSNumber>()
            .expect("elapsedPlaybackTime должен быть NSNumber");
        assert_eq!(elapsed.as_f64(), 1.5);
        let rate = value(info, KEY_PLAYBACK_RATE)
            .downcast::<NSNumber>()
            .expect("playbackRate должен быть NSNumber");
        assert_eq!(rate.as_f64(), 1.0);

        let mut paused = snapshot();
        paused.playing = false;
        let info = now_playing_info(&paused);
        let info: &NSDictionary<NSString, NSObject> = &info;
        let rate = value(info, KEY_PLAYBACK_RATE)
            .downcast::<NSNumber>()
            .expect("playbackRate должен быть NSNumber");
        assert_eq!(rate.as_f64(), 0.0);
    }

    /// Имена селекторов команд и их отображение не меняются без теста.
    #[test]
    fn command_selectors_are_expected() {
        let names: Vec<String> = COMMANDS
            .iter()
            .map(|(selector, _)| selector.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "playCommand",
                "pauseCommand",
                "togglePlayPauseCommand",
                "stopCommand",
                "nextTrackCommand",
                "previousTrackCommand",
            ]
        );
        let actions: Vec<MediaAction> = COMMANDS.iter().map(|(_, action)| *action).collect();
        assert_eq!(
            actions,
            [
                MediaAction::Play,
                MediaAction::Pause,
                MediaAction::PlayPause,
                MediaAction::Stop,
                MediaAction::Next,
                MediaAction::Previous,
            ]
        );
    }
}
