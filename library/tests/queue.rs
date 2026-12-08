//! Очередь треков: порядок, повтор и длительности.

use std::time::Duration;

use gladplayer_library::{PlaybackPolicy, RepeatMode, TrackId, TrackQueue};

fn queue(count: usize) -> TrackQueue {
    let mut queue = TrackQueue::new();
    for index in 0..count {
        queue.push(std::path::Path::new(&format!("/music/track{index}.mp3")));
    }
    queue
}

#[test]
fn push_assigns_ids_and_titles() {
    let mut queue = TrackQueue::new();
    let id = queue.push(std::path::Path::new("/music/Sultans of Swing.flac"));
    assert_eq!(id, gladplayer_library::TrackId(0));
    assert_eq!(
        queue.current().map(|entry| entry.title.as_str()),
        Some("Sultans of Swing")
    );
    assert_eq!(queue.len(), 1);

    // Идентификаторы идут по порядку добавления, а название каждой записи —
    // имя файла без расширения.
    let second = queue.push(std::path::Path::new("/music/second.mp3"));
    let third = queue.push(std::path::Path::new("/music/third.mp3"));
    assert_eq!([id, second, third], [TrackId(0), TrackId(1), TrackId(2)]);
    assert_eq!(
        queue.get(1).map(|entry| entry.title.as_str()),
        Some("second")
    );
    assert_eq!(queue.len(), 3);
}

#[test]
fn push_without_file_name_uses_the_whole_path() {
    let mut queue = TrackQueue::new();
    // Путь без имени файла: названия не из чего взять — берётся весь путь.
    let id = queue.push(std::path::Path::new("/"));
    assert_eq!(id, TrackId(0));
    assert_eq!(queue.current().map(|entry| entry.title.as_str()), Some("/"));
}

#[test]
fn push_with_empty_path_gives_empty_title() {
    let mut queue = TrackQueue::new();
    // Пустой путь: имени файла нет, и взять нечего — название пустое.
    queue.push(std::path::Path::new(""));
    assert_eq!(queue.current().map(|entry| entry.title.as_str()), Some(""));
}

#[test]
fn push_keeps_cyrillic_title() {
    let mut queue = TrackQueue::new();
    // UTF-8 не теряется: имя файла переносится как есть.
    queue.push(std::path::Path::new("/music/Мишка и ноче.flac"));
    assert_eq!(
        queue.current().map(|entry| entry.title.as_str()),
        Some("Мишка и ноче")
    );
}

#[test]
fn push_with_several_dots_keeps_the_name() {
    let mut queue = TrackQueue::new();
    // Срезается только последнее расширение: «a.b.mp3» → «a.b».
    queue.push(std::path::Path::new("/music/a.b.mp3"));
    assert_eq!(
        queue.current().map(|entry| entry.title.as_str()),
        Some("a.b")
    );
}

#[test]
fn push_with_trailing_dot_keeps_the_name() {
    let mut queue = TrackQueue::new();
    // Хвостовая точка — не расширение: «track.» → «track».
    queue.push(std::path::Path::new("/music/track."));
    assert_eq!(
        queue.current().map(|entry| entry.title.as_str()),
        Some("track")
    );
}

#[test]
fn push_with_only_extension_keeps_the_name() {
    let mut queue = TrackQueue::new();
    // Имя, начинающееся с точки, целиком: «.mp3» → «.mp3».
    queue.push(std::path::Path::new("/music/.mp3"));
    assert_eq!(
        queue.current().map(|entry| entry.title.as_str()),
        Some(".mp3")
    );
}

#[test]
fn next_wraps_only_with_repeat_all() {
    let queue = queue(3);
    let policy = PlaybackPolicy {
        repeat: RepeatMode::Off,
        shuffle: false,
    };
    assert_eq!(queue.next_index(&policy), Some(1));
    let mut last = queue.clone();
    last.set_current(2);
    assert_eq!(last.next_index(&policy), None);
    let repeat_all = PlaybackPolicy {
        repeat: RepeatMode::All,
        shuffle: false,
    };
    assert_eq!(last.next_index(&repeat_all), Some(0));
}

#[test]
fn repeat_one_keeps_current_track() {
    let queue = queue(3);
    let policy = PlaybackPolicy {
        repeat: RepeatMode::One,
        shuffle: false,
    };
    assert_eq!(queue.next_index(&policy), Some(0));
    assert_eq!(queue.prev_index(&policy), Some(0));
}

#[test]
fn duration_is_stored_by_id() {
    let mut queue = queue(2);
    let id = queue.push(std::path::Path::new("/music/other.mp3"));
    queue.set_duration(id, Duration::from_secs(42));
    assert_eq!(
        queue.get(2).map(|entry| entry.duration),
        Some(Some(Duration::from_secs(42)))
    );
}

#[test]
fn empty_queue_has_no_tracks() {
    let queue = TrackQueue::new();
    let policy = PlaybackPolicy::default();

    assert!(queue.is_empty());
    assert_eq!(queue.len(), 0);
    assert_eq!(queue.current(), None);
    assert_eq!(queue.get(0), None);
    assert_eq!(queue.next_index(&policy), None);
    assert_eq!(queue.prev_index(&policy), None);
}

#[test]
fn prev_index_at_start_wraps_only_with_repeat_all() {
    let queue = queue(3);
    let off = PlaybackPolicy {
        repeat: RepeatMode::Off,
        shuffle: false,
    };
    let all = PlaybackPolicy {
        repeat: RepeatMode::All,
        shuffle: false,
    };

    assert_eq!(queue.current_index(), 0);
    assert_eq!(queue.prev_index(&off), None);
    assert_eq!(queue.prev_index(&all), Some(2));

    let mut middle = queue.clone();
    middle.set_current(1);
    assert_eq!(middle.prev_index(&off), Some(0));
}

#[test]
fn current_index_follows_set_current() {
    let mut queue = queue(3);

    assert_eq!(queue.current_index(), 0);
    queue.set_current(2);
    assert_eq!(queue.current_index(), 2);
    assert_eq!(queue.current().map(|entry| entry.id), Some(TrackId(2)));
}

#[test]
fn set_current_ignores_out_of_range_index() {
    let mut queue = queue(2);
    queue.set_current(1);
    queue.set_current(7);

    assert_eq!(queue.current_index(), 1);
    assert_eq!(queue.current().map(|entry| entry.id), Some(TrackId(1)));
}

#[test]
fn unknown_track_id_keeps_duration_unchanged() {
    let mut queue = queue(2);
    queue.set_duration(TrackId(99), Duration::from_secs(42));

    assert_eq!(queue.get(0).map(|entry| entry.duration), Some(None));
    assert_eq!(queue.get(1).map(|entry| entry.duration), Some(None));
}
