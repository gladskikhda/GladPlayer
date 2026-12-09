//! Модель плейлиста: публичный API крейта `library`.
//!
//! Идентификатор трека снаружи крейта не конструируется: поле закрытое.
//! Тест берёт идентификаторы у плейлиста.

use gladplayer_library::playlist::{
    PlaybackPolicy, Playlist, RepeatMode, Selection, TrackState, build_search,
};
use std::path::Path;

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
fn push_assigns_ids_and_titles() {
    let mut playlist = Playlist::new();
    let first = playlist.push(Path::new("/music/Sultans of Swing.flac"));
    let second = playlist.push(Path::new("/music/second.mp3"));

    // Идентификатор выдаёт счётчик плейлиста: каждый трек получает свой,
    // и следующий — больше предыдущего.
    assert_ne!(first, second);
    assert!(second > first);
    assert_eq!(playlist.len(), 2);
    assert!(!playlist.is_empty());
    // Название — имя файла без расширения, пока теги не прочитаны.
    assert_eq!(
        playlist.get(0).map(|track| track.title.as_str()),
        Some("Sultans of Swing")
    );
    assert_eq!(
        playlist.get(0).map(|track| track.state),
        Some(TrackState::Unknown)
    );
}

#[test]
fn extend_adds_a_batch() {
    let mut playlist = Playlist::new();
    let ids = playlist.extend(&["/music/one.mp3", "/music/two.mp3", "/music/three.mp3"]);

    assert_eq!(ids.len(), 3);
    assert_eq!(playlist.len(), 3);
    assert_eq!(playlist.items()[2].id, ids[2]);
}

#[test]
fn ids_are_not_reused_after_removal() {
    let mut playlist = playlist(3);
    let first = playlist.items()[0].id;
    let third = playlist.items()[2].id;

    playlist.remove(&[first]);
    let fresh = playlist.push(Path::new("/music/new.mp3"));

    // Идентификатор выдаёт счётчик: после удаления новый трек получает
    // следующий по счёту, а не индекс в списке.
    assert_ne!(fresh, first);
    assert_ne!(fresh, third);
    assert!(fresh > third);
    assert_eq!(playlist.len(), 3);
}

#[test]
fn selection_keeps_the_track_not_the_place() {
    let mut playlist = playlist(3);
    let first = playlist.items()[0].id;
    let third = playlist.items()[2].id;

    // Удаление первого трека разводит идентификаторы и индексы: трек
    // `third` стоит теперь на позиции 1, а его идентификатор — 2.
    playlist.remove(&[first]);
    playlist.select(third);

    // Выделение по `TrackId`, а не по индексу: выделен трек с
    // идентификатором 2, а не тот, что стоит на позиции 1.
    assert_eq!(playlist.selection(), &Selection::One(third));
    assert!(playlist.is_selected(third));

    // Удаление соседа выделение не двигает.
    let second = playlist.items()[0].id;
    playlist.remove(&[second]);
    assert_eq!(playlist.selection(), &Selection::One(third));
    assert!(playlist.is_selected(third));
}

#[test]
fn visible_is_recomputed_after_removal() {
    let mut playlist = playlist(3);
    let second = playlist.items()[1].id;

    playlist.remove(&[second]);

    // Видимый срез пересчитывается при каждом изменении списка: без
    // пересчёта в нём остался бы индекс удалённого трека.
    assert_eq!(playlist.visible().len(), 2);
    assert_eq!(playlist.visible(), &[0, 1]);
    assert_eq!(playlist.items().len(), 2);
}

#[test]
fn remove_returns_the_removed_tracks_for_undo() {
    let mut playlist = playlist(3);
    let second = playlist.items()[1].id;
    let third = playlist.items()[2].id;

    let removed = playlist.remove(&[third, second]);

    // Удалённые треки возвращаются в порядке списка: из них приложение
    // строит операцию отмены.
    assert_eq!(removed.len(), 2);
    assert_eq!(removed[0].id, second);
    assert_eq!(removed[1].id, third);
    assert_eq!(playlist.len(), 1);
}

#[test]
fn removed_track_can_be_put_back_on_its_place() {
    let mut playlist = playlist(3);
    let second = playlist.items()[1].id;

    let removed = playlist.remove(&[second]);
    assert!(playlist.insert_at(1, removed[0].clone()));

    // Возврат трека на прежнее место восстанавливает и порядок, и срез.
    assert_eq!(playlist.items()[1].id, second);
    assert_eq!(playlist.visible(), &[0, 1, 2]);
}

#[test]
fn clear_returns_the_tracks_and_empties_the_playlist() {
    let mut playlist = playlist(3);
    playlist.select(playlist.items()[0].id);
    playlist.set_current(playlist.items()[1].id);

    let cleared = playlist.clear();

    assert_eq!(cleared.len(), 3);
    assert!(playlist.is_empty());
    assert_eq!(playlist.len(), 0);
    assert_eq!(playlist.visible().len(), 0);
    assert_eq!(playlist.selection(), &Selection::None);
    assert_eq!(playlist.current(), None);
}

#[test]
fn move_track_reorders_the_list() {
    let mut playlist = playlist(4);

    playlist.move_track(0, 2);

    // Перенесённый трек встаёт на позицию, куда его перетащили.
    assert_eq!(titles(&playlist), ["track1", "track2", "track0", "track3"]);
    assert_eq!(playlist.visible(), &[0, 1, 2, 3]);
}

#[test]
fn select_all_and_toggle_change_the_selection() {
    let mut playlist = playlist(3);
    let first = playlist.items()[0].id;
    let second = playlist.items()[1].id;
    let third = playlist.items()[2].id;

    playlist.select_all();
    assert_eq!(playlist.selected_ids().len(), 3);

    playlist.toggle(first);
    assert!(!playlist.is_selected(first));
    assert!(playlist.is_selected(second));
    assert_eq!(playlist.selected_ids().len(), 2);

    playlist.toggle(first);
    assert!(playlist.is_selected(first));

    playlist.toggle(second);
    assert_eq!(playlist.selection(), &Selection::Many(vec![first, third]));
}

#[test]
fn build_search_joins_the_fields() {
    // Поля соединяются разделителем, которого не бывает в запросе: полей
    // четыре — название, исполнитель, альбом и имя файла, — значит
    // разделителей три. Слепок нормализован (D3): регистр приведён к
    // нижнему, диакритика снята.
    assert_eq!(
        build_search("Sultans of Swing", None, None, "Sultans of Swing"),
        "sultans of swing\0\0\0sultans of swing"
    );
    assert_eq!(
        build_search(
            "Sultans of Swing",
            Some("Ваймар"),
            Some("Take It Easy"),
            "Sultans of Swing"
        ),
        "sultans of swing\0ваимар\0take it easy\0sultans of swing"
    );
}

#[test]
fn next_and_prev_follow_the_policy() {
    let mut playlist = playlist(3);
    let sequential = PlaybackPolicy {
        repeat: RepeatMode::Sequential,
        shuffle: false,
    };
    let repeat_all = PlaybackPolicy {
        repeat: RepeatMode::RepeatAll,
        shuffle: false,
    };
    let repeat_one = PlaybackPolicy {
        repeat: RepeatMode::RepeatOne,
        shuffle: false,
    };

    playlist.set_current(playlist.items()[0].id);
    assert_eq!(playlist.next_index(&sequential), Some(1));
    assert_eq!(playlist.prev_index(&sequential), None);

    playlist.set_current(playlist.items()[2].id);
    assert_eq!(playlist.next_index(&sequential), None);
    assert_eq!(playlist.next_index(&repeat_all), Some(0));
    assert_eq!(playlist.next_index(&repeat_one), Some(2));
    assert_eq!(playlist.prev_index(&sequential), Some(1));
}

#[test]
fn current_survives_removal_of_other_tracks() {
    let mut playlist = playlist(3);
    let first = playlist.items()[0].id;
    let third = playlist.items()[2].id;

    // Удаление первого трека разводит идентификаторы и индексы: трек
    // `third` стоит теперь на позиции 1, а его идентификатор — 2.
    playlist.remove(&[first]);
    playlist.set_current(third);

    // Играющий трек определяется идентификатором: это тот же трек, а его
    // индекс пересчитался.
    assert_eq!(playlist.current().map(|track| track.id), Some(third));
    assert_eq!(playlist.current_index(), Some(1));
}

#[test]
fn selection_survives_moving_a_row() {
    let mut playlist = playlist(3);
    let first = playlist.items()[0].id;

    // Выделение всегда по `TrackId`: перестановка строк не должна уводить
    // выделение на другой трек.
    playlist.select(first);
    playlist.move_track(0, 2);

    assert!(playlist.is_selected(first));
    assert_eq!(playlist.selected_ids(), vec![first]);
    // Выделен тот же трек, а не тот, что встал на его место.
    assert_eq!(
        playlist.track(first).map(|track| track.title.as_str()),
        Some("track0")
    );
}
