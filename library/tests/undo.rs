//! Стек отмены структурных операций плейлиста: публичный API крейта `library`.
//!
//! Стек живёт в приложении, а не в модели: тест держит его рядом с
//! плейлистом и отменяет операции через него.

use gladplayer_library::playlist::{Playlist, Track};
use gladplayer_library::undo::{PlaylistOp, UNDO_LIMIT, UndoStack};
use std::path::Path;
use std::time::Duration;

fn playlist(count: usize) -> Playlist {
    let mut playlist = Playlist::new();
    for index in 0..count {
        playlist.push(Path::new(&format!("/music/track{index}.mp3")));
    }
    playlist
}

fn titles(playlist: &Playlist) -> Vec<String> {
    playlist
        .items()
        .iter()
        .map(|track| track.title.clone())
        .collect()
}

#[test]
fn undo_returns_the_deleted_record() {
    let mut playlist = playlist(3);
    let second = playlist.items()[1].id;
    {
        let track = playlist.track_mut(second).expect("трек есть в списке");
        track.artist = Some("Ваймар".to_string());
        track.album = Some("Take It Easy".to_string());
        track.duration = Some(Duration::from_secs(271));
    }

    let mut stack = UndoStack::new();
    let removed = stack.remove_tracks(&mut playlist, &[second]);
    assert_eq!(removed.len(), 1);
    assert_eq!(playlist.len(), 2);

    assert!(stack.undo(&mut playlist));

    // Отмена возвращает саму запись, а не только идентификатор: путь,
    // название и теги на месте.
    assert_eq!(playlist.len(), 3);
    assert_eq!(playlist.items()[1].id, second);
    let restored = playlist.track(second).expect("трек вернулся");
    assert_eq!(restored.path, Path::new("/music/track1.mp3"));
    assert_eq!(restored.title, "track1");
    assert_eq!(restored.artist.as_deref(), Some("Ваймар"));
    assert_eq!(restored.album.as_deref(), Some("Take It Easy"));
    assert_eq!(restored.duration, Some(Duration::from_secs(271)));
}

#[test]
fn undo_returns_several_records_to_their_places() {
    let mut playlist = playlist(5);
    let second = playlist.items()[1].id;
    let fourth = playlist.items()[3].id;

    let mut stack = UndoStack::new();
    stack.remove_tracks(&mut playlist, &[second, fourth]);
    assert_eq!(titles(&playlist), ["track0", "track2", "track4"]);

    assert!(stack.undo(&mut playlist));

    // Записи вернулись на прежние места, а не в конец списка.
    assert_eq!(
        titles(&playlist),
        ["track0", "track1", "track2", "track3", "track4"]
    );
    assert_eq!(playlist.visible(), &[0, 1, 2, 3, 4]);
}

#[test]
fn undo_removes_the_inserted_record() {
    let mut playlist = playlist(2);
    let second = playlist.items()[1].id;

    let mut stack = UndoStack::new();
    // Запись вынимают из списка и вставляют на другое место: отмена вставки
    // убирает её совсем.
    let removed = stack.remove_tracks(&mut playlist, &[second]);
    assert!(stack.insert_track(&mut playlist, 0, removed[0].clone()));
    assert_eq!(playlist.len(), 2);
    assert_eq!(playlist.items()[0].id, second);

    assert!(stack.undo(&mut playlist));

    assert_eq!(playlist.len(), 1);
    assert!(playlist.track(second).is_none());
    assert_eq!(playlist.visible(), &[0]);
}

#[test]
fn undo_returns_the_moved_row() {
    let mut playlist = playlist(4);

    let mut stack = UndoStack::new();
    stack.move_row(&mut playlist, 0, 2);
    assert_eq!(titles(&playlist), ["track1", "track2", "track0", "track3"]);

    assert!(stack.undo(&mut playlist));

    assert_eq!(titles(&playlist), ["track0", "track1", "track2", "track3"]);
    assert_eq!(playlist.visible(), &[0, 1, 2, 3]);
}

#[test]
fn undo_returns_the_cleared_playlist() {
    let mut playlist = playlist(3);

    let mut stack = UndoStack::new();
    let cleared = stack.clear_playlist(&mut playlist);
    assert_eq!(cleared.len(), 3);
    assert!(playlist.is_empty());
    assert_eq!(playlist.visible().len(), 0);

    assert!(stack.undo(&mut playlist));

    assert_eq!(playlist.len(), 3);
    assert_eq!(titles(&playlist), ["track0", "track1", "track2"]);
    assert_eq!(playlist.visible(), &[0, 1, 2]);
}

#[test]
fn the_stack_holds_fifty_operations() {
    let playlist = playlist(2);
    let mut stack = UndoStack::new();

    for _ in 0..(UNDO_LIMIT + 10) {
        stack.push(PlaylistOp::Clear {
            tracks: playlist.items().to_vec(),
        });
    }

    // Стек не растёт без границ: при переполнении вытесняется самая старая
    // операция.
    assert_eq!(stack.len(), UNDO_LIMIT);
    assert_eq!(UNDO_LIMIT, 50);
}

#[test]
fn undo_of_an_empty_stack_changes_nothing() {
    let mut playlist = playlist(2);
    let mut stack = UndoStack::new();

    assert!(!stack.undo(&mut playlist));
    assert_eq!(playlist.len(), 2);
    assert_eq!(stack.len(), 0);
    assert!(stack.is_empty());
}

#[test]
fn operations_are_undone_in_reverse_order() {
    let mut playlist = playlist(3);
    let second = playlist.items()[1].id;

    let mut stack = UndoStack::new();
    stack.remove_tracks(&mut playlist, &[second]);
    stack.clear_playlist(&mut playlist);

    // Стек — это LIFO: сначала отменяется очистка, потом удаление.
    assert!(stack.undo(&mut playlist));
    assert_eq!(playlist.len(), 2);
    assert!(playlist.track(second).is_none());
    assert!(stack.undo(&mut playlist));
    assert_eq!(playlist.len(), 3);
    assert!(playlist.track(second).is_some());
    assert!(!stack.undo(&mut playlist));
}

#[test]
fn identifiers_are_not_reused_after_undoing_an_insert() {
    let mut playlist = playlist(3);
    let second = playlist.items()[1].id;

    let mut stack = UndoStack::new();
    let removed = stack.remove_tracks(&mut playlist, &[second]);
    assert!(stack.insert_track(&mut playlist, 0, removed[0].clone()));
    assert!(stack.undo(&mut playlist));

    // Счётчик плейлиста не уменьшается: следующий трек получает следующий по
    // счёту идентификатор, а не тот, что освободился.
    let fresh = playlist.push(Path::new("/music/new.mp3"));
    assert!(fresh > second);
}

#[test]
fn a_pushed_operation_is_applied_to_the_playlist() {
    let mut playlist = playlist(2);
    let second = playlist.items()[1].id;
    let track = playlist.track(second).expect("трек есть в списке").clone();

    let mut stack = UndoStack::new();
    stack.push(PlaylistOp::Insert { track });

    assert!(stack.undo(&mut playlist));

    // Операция, собранная вручную, отменяется так же, как записанная
    // самим стеком: вставленная запись уходит из списка.
    assert_eq!(playlist.len(), 1);
    assert!(playlist.track(second).is_none());
}

#[test]
fn a_new_track_can_be_built_outside_the_crate() {
    // Идентификатор выдаёт плейлист: снаружи крейта запись не собрать.
    let mut source = Playlist::new();
    let id = source.push(Path::new("/music/one.mp3"));
    let track = Track::new(id, Path::new("/music/one.mp3"));

    // Запись с новым идентификатором вставляется в список.
    let mut playlist = Playlist::new();
    let mut stack = UndoStack::new();
    assert!(stack.insert_track(&mut playlist, 0, track));
    assert_eq!(playlist.len(), 1);
    assert_eq!(playlist.items()[0].title, "one");
}
