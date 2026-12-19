//! Модель медиауправления: снимок состояния, действия и публикация (M5-2, D4).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gladplayer_app::audio_client::AudioClient;
use gladplayer_app::media::{
    MediaAction, MediaBackend, MediaService, MediaSnapshot, apply_action, snapshot,
};
use gladplayer_app::state::AppState;
use gladplayer_audio::Transport;

/// Снимок для тестов публикации.
fn sample_snapshot() -> MediaSnapshot {
    MediaSnapshot {
        title: "One".to_owned(),
        artist: Some("Artist".to_owned()),
        album: Some("Album".to_owned()),
        duration: Some(Duration::from_secs(180)),
        position: Duration::from_secs(10),
        playing: true,
        can_next: true,
        can_previous: false,
    }
}

/// Поддельный бэкенд: очередь действий и журнал публикаций.
struct FakeBackend {
    actions: VecDeque<MediaAction>,
    published: Arc<Mutex<Vec<MediaSnapshot>>>,
}

impl MediaBackend for FakeBackend {
    fn publish(&mut self, snapshot: &MediaSnapshot) {
        self.published
            .lock()
            .expect("замок не отравлен")
            .push(snapshot.clone());
    }

    fn actions(&mut self) -> Vec<MediaAction> {
        self.actions.drain(..).collect()
    }
}

/// Действия системного виджета применяются к состоянию как кнопки.
#[test]
fn media_actions_apply_to_transport() {
    let mut state = AppState::default();
    let ids = state.playlist.extend(&["/music/one.mp3", "/music/two.mp3"]);
    state.playlist.set_current(ids[0]);
    state.transport = Transport::Playing;
    state.position = Duration::from_secs(7);
    let mut client = AudioClient::new_null();

    apply_action(&mut client, &mut state, MediaAction::Stop);
    assert_eq!(state.transport, Transport::Stopped);
    assert_eq!(state.position, Duration::ZERO);

    apply_action(&mut client, &mut state, MediaAction::PlayPause);
    assert_eq!(state.playlist.current_index(), Some(0));

    apply_action(&mut client, &mut state, MediaAction::Next);
    assert_eq!(state.playlist.current_index(), Some(1));

    apply_action(&mut client, &mut state, MediaAction::Previous);
    assert_eq!(state.playlist.current_index(), Some(0));

    state.transport = Transport::Playing;
    apply_action(&mut client, &mut state, MediaAction::Pause);
    assert_eq!(state.playlist.current_index(), Some(0));
    state.transport = Transport::Paused;
    apply_action(&mut client, &mut state, MediaAction::Play);
    assert_eq!(state.playlist.current_index(), Some(0));
}

/// Снимок берёт метаданные текущего трека и его состояние.
#[test]
fn media_snapshot_takes_metadata_from_the_current_track() {
    let mut state = AppState::default();
    let ids = state.playlist.extend(&["/music/one.mp3", "/music/two.mp3"]);
    {
        let track = state.playlist.track_mut(ids[0]).expect("трек в списке");
        track.title = "Track One".to_owned();
        track.artist = Some("Artist".to_owned());
        track.album = Some("Album".to_owned());
        track.duration = Some(Duration::from_secs(200));
    }
    state.playlist.set_current(ids[0]);
    state.transport = Transport::Playing;
    state.position = Duration::from_secs(42);

    let first = snapshot(&state);
    assert_eq!(first.title, "Track One");
    assert_eq!(first.artist.as_deref(), Some("Artist"));
    assert_eq!(first.album.as_deref(), Some("Album"));
    assert_eq!(first.duration, Some(Duration::from_secs(200)));
    assert_eq!(first.position, Duration::from_secs(42));
    assert!(first.playing);
    assert!(first.can_next);
    assert!(!first.can_previous);

    state.playlist.set_current(ids[1]);
    state.transport = Transport::Stopped;
    let last = snapshot(&state);
    assert!(!last.playing);
    assert!(!last.can_next);
    assert!(last.can_previous);
}

/// Бэкенд отдаёт действия по порядку, а очередь опустошается.
#[test]
fn media_service_polls_backend_actions_in_order() {
    let backend = FakeBackend {
        actions: VecDeque::from([MediaAction::PlayPause, MediaAction::Next]),
        published: Arc::new(Mutex::new(Vec::new())),
    };
    let mut service = MediaService::with_backend(Box::new(backend));

    assert_eq!(
        service.poll(),
        vec![MediaAction::PlayPause, MediaAction::Next]
    );
    assert!(service.poll().is_empty());
}

/// Публикация уходит только при заметном изменении снимка.
#[test]
fn media_service_publishes_only_changes() {
    let published = Arc::new(Mutex::new(Vec::new()));
    let backend = FakeBackend {
        actions: VecDeque::new(),
        published: Arc::clone(&published),
    };
    let mut service = MediaService::with_backend(Box::new(backend));

    service.publish_if_changed(sample_snapshot());
    service.publish_if_changed(sample_snapshot());
    assert_eq!(published.lock().expect("замок не отравлен").len(), 1);

    let mut moved_less_than_second = sample_snapshot();
    moved_less_than_second.position += Duration::from_millis(500);
    service.publish_if_changed(moved_less_than_second);
    assert_eq!(published.lock().expect("замок не отравлен").len(), 1);

    let mut moved_second = sample_snapshot();
    moved_second.position += Duration::from_secs(1);
    service.publish_if_changed(moved_second);
    assert_eq!(published.lock().expect("замок не отравлен").len(), 2);

    let mut changed_title = sample_snapshot();
    changed_title.title = "Two".to_owned();
    service.publish_if_changed(changed_title);
    assert_eq!(published.lock().expect("замок не отравлен").len(), 3);

    let mut changed_state = sample_snapshot();
    changed_state.playing = false;
    service.publish_if_changed(changed_state);
    assert_eq!(published.lock().expect("замок не отравлен").len(), 4);
}

/// Сервис без бэкенда безопасен: опрос пуст, публикация ничего не делает.
#[test]
fn media_service_without_backend_does_not_panic() {
    let mut service = MediaService::without_backend();

    assert!(service.poll().is_empty());
    service.publish_if_changed(sample_snapshot());
    service.publish_if_changed(sample_snapshot());
}
