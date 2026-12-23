//! Бэкенд MPRIS для Linux (M5-2, D5, ADR-0027).
//!
//! Регистрирует на сессионной шине D-Bus сервис
//! `org.mpris.MediaPlayer2.gladplayer` с корневым интерфейсом и плеером.
//! Методы MPRIS шлют `MediaAction` в канал и будят UI через
//! `request_repaint`; публикации обновляют общий снимок, а отдельный поток
//! рассылает `PropertiesChanged`. UI-поток D-Bus не ждёт (INV-4).

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::Context;
use zbus::zvariant::{ObjectPath, OwnedValue, Str, Value};

use super::{MediaAction, MediaBackend, MediaSnapshot};

/// Путь текущего трека для обязательного поля `mpris:trackid`.
const TRACK_OBJECT_PATH: &str = "/dev/gladskikh/gladplayer/track/current";

/// Имя сервиса MPRIS.
const BUS_NAME: &str = "org.mpris.MediaPlayer2.gladplayer";

/// Путь объектов MPRIS.
const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";

/// Корневой интерфейс `org.mpris.MediaPlayer2`.
struct MprisRoot;

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl MprisRoot {
    #[zbus(property(emits_changed_signal = "const"))]
    fn identity(&self) -> String {
        "GladPlayer".to_owned()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_quit(&self) -> bool {
        false
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_raise(&self) -> bool {
        false
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

/// Интерфейс плеера `org.mpris.MediaPlayer2.Player`.
struct MprisPlayer {
    /// Последний снимок состояния; `None` — ещё не публиковали.
    snapshot: Arc<Mutex<Option<MediaSnapshot>>>,
    /// Канал действий в UI; `Mutex` делает структуру `Sync` для `zbus`.
    actions: Mutex<Sender<MediaAction>>,
    /// Контекст egui для пробуждения UI после действия.
    ctx: Context,
}

impl MprisPlayer {
    /// Отправить действие по имени кнопки MPRIS и разбудить UI.
    fn send_button(&self, button: &str) {
        let Some(action) = action_for_button(button) else {
            return;
        };
        if let Ok(sender) = self.actions.lock() {
            let _ = sender.send(action);
        }
        self.ctx.request_repaint();
    }

    /// Текущий снимок или состояние по умолчанию.
    fn current(&self) -> MediaSnapshot {
        match self.snapshot.lock() {
            Ok(guard) => guard.clone().unwrap_or_else(empty_snapshot),
            Err(poison) => {
                let guard = poison.into_inner();
                guard.clone().unwrap_or_else(empty_snapshot)
            }
        }
    }
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl MprisPlayer {
    fn next(&self) {
        self.send_button("Next");
    }

    fn previous(&self) {
        self.send_button("Previous");
    }

    fn pause(&self) {
        self.send_button("Pause");
    }

    fn play_pause(&self) {
        self.send_button("PlayPause");
    }

    fn stop(&self) {
        self.send_button("Stop");
    }

    fn play(&self) {
        self.send_button("Play");
    }

    #[zbus(property)]
    fn playback_status(&self) -> String {
        playback_status(&self.current()).to_owned()
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        metadata(&self.current())
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        position_microseconds(self.current().position)
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_play(&self) -> bool {
        true
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_pause(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.current().can_next
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.current().can_previous
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_seek(&self) -> bool {
        false
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn rate(&self) -> f64 {
        1.0
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn minimum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn maximum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn shuffle(&self) -> bool {
        false
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn loop_status(&self) -> String {
        "None".to_owned()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn volume(&self) -> f64 {
        1.0
    }
}

/// Запустить MPRIS-бэкенд на сессионной шине D-Bus.
///
/// Ошибка подключения, регистрации интерфейсов или занятия имени — `Err`:
/// `MediaService` пишет предупреждение и работает без медиа-сервиса.
pub(super) fn start(ctx: &Context) -> Result<Box<dyn MediaBackend>, String> {
    let connection = zbus::blocking::Connection::session()
        .map_err(|error| format!("не удалось подключиться к шине сессии D-Bus: {error}"))?;
    let snapshot = Arc::new(Mutex::new(None));
    let (actions_tx, actions_rx) = mpsc::channel();
    let (notify_tx, notify_rx) = mpsc::channel();

    let server = connection.object_server();
    server
        .at(MPRIS_PATH, MprisRoot)
        .map_err(|error| format!("не удалось зарегистрировать MPRIS-корень: {error}"))?;
    server
        .at(
            MPRIS_PATH,
            MprisPlayer {
                snapshot: Arc::clone(&snapshot),
                actions: Mutex::new(actions_tx),
                ctx: ctx.clone(),
            },
        )
        .map_err(|error| format!("не удалось зарегистрировать MPRIS-плеер: {error}"))?;
    drop(server);
    connection
        .request_name(BUS_NAME)
        .map_err(|error| format!("не удалось занять имя {BUS_NAME}: {error}"))?;

    std::thread::Builder::new()
        .name("mpris".to_owned())
        .spawn(move || serve(connection, notify_rx))
        .map_err(|error| format!("не удалось запустить поток MPRIS: {error}"))?;

    Ok(Box::new(MprisBackend {
        snapshot,
        last_published: None,
        actions: actions_rx,
        notify: notify_tx,
    }))
}

/// Какие свойства MPRIS реально изменились (позиция не рассылает
/// `PropertiesChanged` по спецификации MPRIS2).
#[derive(Clone, Copy, Debug, Default)]
struct ChangedProps {
    status: bool,
    metadata: bool,
    can_next: bool,
    can_previous: bool,
}

impl ChangedProps {
    fn any(self) -> bool {
        self.status || self.metadata || self.can_next || self.can_previous
    }
}

/// Бэкенд MPRIS: общий снимок, канал действий и сигнал потоку D-Bus.
struct MprisBackend {
    snapshot: Arc<Mutex<Option<MediaSnapshot>>>,
    last_published: Option<MediaSnapshot>,
    actions: Receiver<MediaAction>,
    notify: Sender<ChangedProps>,
}

impl MediaBackend for MprisBackend {
    fn publish(&mut self, snapshot: &MediaSnapshot) {
        let changed = match &self.last_published {
            Some(prev) => ChangedProps {
                status: playback_status(prev) != playback_status(snapshot),
                metadata: prev.title != snapshot.title
                    || prev.artist != snapshot.artist
                    || prev.album != snapshot.album
                    || prev.duration != snapshot.duration,
                can_next: prev.can_next != snapshot.can_next,
                can_previous: prev.can_previous != snapshot.can_previous,
            },
            None => ChangedProps {
                status: true,
                metadata: true,
                can_next: true,
                can_previous: true,
            },
        };
        match self.snapshot.lock() {
            Ok(mut guard) => *guard = Some(snapshot.clone()),
            Err(poison) => *poison.into_inner() = Some(snapshot.clone()),
        }
        self.last_published = Some(snapshot.clone());
        if changed.any() {
            let _ = self.notify.send(changed);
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

/// Поток D-Bus: по команде публикации рассылает `PropertiesChanged` только для
/// изменившихся свойств (тики позиции сигналы не шлют).
///
/// Завершается, когда `MediaService` отбрасывает бэкенд (канал закрыт);
/// поток отсоединён, в `Drop` UI-потока его не ждут (INV-4).
fn serve(connection: zbus::blocking::Connection, notify: Receiver<ChangedProps>) {
    while let Ok(changed) = notify.recv() {
        if let Err(error) = emit_properties_changed(&connection, changed) {
            tracing::warn!(%error, "не удалось разослать PropertiesChanged MPRIS");
        }
    }
}

/// Разослать `PropertiesChanged` для изменившихся свойств плеера.
fn emit_properties_changed(
    connection: &zbus::blocking::Connection,
    changed: ChangedProps,
) -> zbus::Result<()> {
    let iface = connection
        .object_server()
        .interface::<_, MprisPlayer>(MPRIS_PATH)?;
    let player = iface.get();
    let emitter = iface.signal_emitter();
    zbus::block_on(async {
        if changed.status {
            player.playback_status_changed(emitter).await?;
        }
        if changed.metadata {
            player.metadata_changed(emitter).await?;
        }
        if changed.can_next {
            player.can_go_next_changed(emitter).await?;
        }
        if changed.can_previous {
            player.can_go_previous_changed(emitter).await?;
        }
        Ok::<(), zbus::Error>(())
    })
}

/// Пустой снимок: пока ничего не опубликовано, плеер в состоянии `Stopped`.
fn empty_snapshot() -> MediaSnapshot {
    MediaSnapshot {
        title: String::new(),
        artist: None,
        album: None,
        duration: None,
        position: Duration::ZERO,
        playing: false,
        can_next: false,
        can_previous: false,
    }
}

/// Статус MPRIS по снимку: играет, пауза (позиция не в нуле) или стоп.
fn playback_status(snapshot: &MediaSnapshot) -> &'static str {
    if snapshot.playing {
        "Playing"
    } else if snapshot.position.is_zero() {
        "Stopped"
    } else {
        "Paused"
    }
}

/// Метод MPRIS (имя D-Bus-метода) → действие модели.
fn action_for_button(button: &str) -> Option<MediaAction> {
    match button {
        "PlayPause" => Some(MediaAction::PlayPause),
        "Play" => Some(MediaAction::Play),
        "Pause" => Some(MediaAction::Pause),
        "Stop" => Some(MediaAction::Stop),
        "Next" => Some(MediaAction::Next),
        "Previous" => Some(MediaAction::Previous),
        _ => None,
    }
}

/// Позиция в микросекундах для MPRIS (`i64`, без переполнения).
fn position_microseconds(position: Duration) -> i64 {
    i64::try_from(position.as_micros()).unwrap_or(i64::MAX)
}

/// Словарь `Metadata` для MPRIS из снимка.
fn metadata(snapshot: &MediaSnapshot) -> HashMap<String, OwnedValue> {
    let mut map = HashMap::new();
    // Обязательное поле спецификации MPRIS2 (`mpris:trackid`).
    if let Ok(track_id) = ObjectPath::try_from(TRACK_OBJECT_PATH) {
        map.insert("mpris:trackid".to_owned(), OwnedValue::from(track_id));
    }
    map.insert(
        "xesam:title".to_owned(),
        OwnedValue::from(Str::from(snapshot.title.as_str())),
    );
    if let Some(artist) = &snapshot.artist {
        let artists = vec![artist.clone()];
        let value = OwnedValue::try_from(Value::from(artists))
            .expect("инвариант: массив строк не содержит дескрипторов");
        map.insert("xesam:artist".to_owned(), value);
    }
    if let Some(album) = &snapshot.album {
        map.insert(
            "xesam:album".to_owned(),
            OwnedValue::from(Str::from(album.as_str())),
        );
    }
    if let Some(duration) = snapshot.duration {
        map.insert(
            "mpris:length".to_owned(),
            OwnedValue::from(position_microseconds(duration)),
        );
    }
    map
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
            duration: Some(Duration::from_millis(1500)),
            position: Duration::from_millis(1500),
            playing: true,
            can_next: true,
            can_previous: false,
        }
    }

    /// Словарь метаданных содержит нужные ключи и микросекунды.
    #[test]
    fn mpris_metadata_maps_snapshot_fields() {
        let map = metadata(&snapshot());

        assert!(matches!(
            &*map["xesam:title"],
            Value::Str(value) if value.as_str() == "Song"
        ));
        match &*map["xesam:artist"] {
            Value::Array(values) => {
                assert_eq!(values.len(), 1);
                assert!(matches!(&values[0], Value::Str(value) if value.as_str() == "Artist"));
            }
            other => panic!("ожидался массив исполнителей, получено {other:?}"),
        }
        assert!(matches!(
            &*map["xesam:album"],
            Value::Str(value) if value.as_str() == "Album"
        ));
        assert!(matches!(&*map["mpris:length"], Value::I64(1_500_000)));
    }

    /// Методы MPRIS отображаются в одноимённые действия модели.
    #[test]
    fn mpris_button_maps_to_media_action() {
        let buttons = [
            ("PlayPause", MediaAction::PlayPause),
            ("Play", MediaAction::Play),
            ("Pause", MediaAction::Pause),
            ("Stop", MediaAction::Stop),
            ("Next", MediaAction::Next),
            ("Previous", MediaAction::Previous),
        ];
        for (button, action) in buttons {
            assert_eq!(action_for_button(button), Some(action));
        }
        assert_eq!(action_for_button("Seek"), None);
    }

    /// Позиция сообщается в микросекундах.
    #[test]
    fn position_is_reported_in_microseconds() {
        assert_eq!(
            position_microseconds(Duration::from_millis(1500)),
            1_500_000
        );
    }
}
