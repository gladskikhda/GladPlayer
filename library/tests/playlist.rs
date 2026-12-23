//! Модель плейлиста: публичный API крейта `library`.
//!
//! Идентификатор трека снаружи крейта не конструируется: поле закрытое.
//! Тест берёт идентификаторы у плейлиста.

use gladplayer_library::playlist::{
    PlaybackPolicy, Playlist, RepeatMode, Selection, TrackId, TrackState, build_search,
};
use std::path::{Path, PathBuf};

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

/// Файлы, вставленные на позицию, встают именно туда: это точка дропа.
///
/// Порядок пачки сохраняется, видимый срез пересчитывается, а порядок
/// воспроизведения не теряет прежних треков.
#[test]
fn insert_paths_at_puts_the_batch_on_its_place() {
    let mut playlist = playlist(3);

    let ids = playlist.insert_paths_at(
        1,
        &[
            PathBuf::from("/music/dropped-a.mp3"),
            PathBuf::from("/music/dropped-b.mp3"),
        ],
    );

    assert_eq!(ids.len(), 2, "вставлено не два трека");
    assert_eq!(
        titles(&playlist),
        ["track0", "dropped-a", "dropped-b", "track1", "track2"],
        "вставленные файлы встали не на своё место"
    );
    assert_eq!(
        playlist.visible(),
        &[0, 1, 2, 3, 4],
        "видимый срез не пересчитан"
    );
    // Порядок воспроизведения: прежние треки на месте, новые — после них.
    assert_eq!(
        playlist.next_index(&PlaybackPolicy::default()),
        Some(0),
        "порядок воспроизведения сломан"
    );
}

/// Позиция за пределами списка — вставка в конец.
#[test]
fn insert_paths_at_the_end_appends_the_batch() {
    let mut playlist = playlist(2);

    playlist.insert_paths_at(99, &[PathBuf::from("/music/dropped.mp3")]);

    assert_eq!(
        titles(&playlist),
        ["track0", "track1", "dropped"],
        "вставка за пределами списка не встала в конец"
    );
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

// Тесты ниже перенесены из очереди M1 (`library/tests/queue.rs`): очередь
// удалена вместе с переводом приложения на модель, а правила модели —
// название из имени файла, длительность по идентификатору, играющий трек —
// остаются теми же.

#[test]
fn push_without_file_name_uses_the_whole_path() {
    let mut playlist = Playlist::new();
    // Путь без имени файла: названия не из чего взять — берётся весь путь.
    playlist.push(Path::new("/"));
    assert_eq!(playlist.get(0).map(|track| track.title.as_str()), Some("/"));
}

#[test]
fn push_with_empty_path_gives_empty_title() {
    let mut playlist = Playlist::new();
    // Пустой путь: имени файла нет, и взять нечего — название пустое.
    playlist.push(Path::new(""));
    assert_eq!(playlist.get(0).map(|track| track.title.as_str()), Some(""));
}

#[test]
fn push_keeps_cyrillic_title() {
    let mut playlist = Playlist::new();
    // UTF-8 не теряется: имя файла переносится как есть.
    playlist.push(Path::new("/music/Мишка и ноче.flac"));
    assert_eq!(
        playlist.get(0).map(|track| track.title.as_str()),
        Some("Мишка и ноче")
    );
}

#[test]
fn push_with_several_dots_keeps_the_name() {
    let mut playlist = Playlist::new();
    // Срезается только последнее расширение: «a.b.mp3» → «a.b».
    playlist.push(Path::new("/music/a.b.mp3"));
    assert_eq!(
        playlist.get(0).map(|track| track.title.as_str()),
        Some("a.b")
    );
}

#[test]
fn push_with_trailing_dot_keeps_the_name() {
    let mut playlist = Playlist::new();
    // Хвостовая точка — не расширение: «track.» → «track».
    playlist.push(Path::new("/music/track."));
    assert_eq!(
        playlist.get(0).map(|track| track.title.as_str()),
        Some("track")
    );
}

#[test]
fn push_with_only_extension_keeps_the_name() {
    let mut playlist = Playlist::new();
    // Имя, начинающееся с точки, целиком: «.mp3» → «.mp3».
    playlist.push(Path::new("/music/.mp3"));
    assert_eq!(
        playlist.get(0).map(|track| track.title.as_str()),
        Some(".mp3")
    );
}

#[test]
fn duration_is_stored_by_id() {
    let mut playlist = playlist(2);
    let id = playlist.push(Path::new("/music/other.mp3"));
    let track = playlist.track_mut(id).expect("трек добавлен");
    track.duration = Some(std::time::Duration::from_secs(42));

    // Длительность пишется в трек по идентификатору: у соседа её нет.
    assert_eq!(
        playlist.get(2).map(|track| track.duration),
        Some(Some(std::time::Duration::from_secs(42)))
    );
    assert_eq!(playlist.get(0).map(|track| track.duration), Some(None));
}

#[test]
fn empty_playlist_has_no_tracks() {
    let playlist = Playlist::new();
    let policy = PlaybackPolicy::default();

    assert!(playlist.is_empty());
    assert_eq!(playlist.len(), 0);
    assert_eq!(playlist.current(), None);
    assert_eq!(playlist.get(0), None);
    assert_eq!(playlist.next_index(&policy), None);
    assert_eq!(playlist.prev_index(&policy), None);
}

#[test]
fn current_track_follows_set_current() {
    let mut playlist = playlist(3);
    let third = playlist.items()[2].id;

    playlist.set_current(third);

    // Играющий трек определяется идентификатором: его индекс — позиция
    // в списке, а не счётчик.
    assert_eq!(playlist.current_index(), Some(2));
    assert_eq!(playlist.current().map(|track| track.id), Some(third));
}

#[test]
fn set_current_ignores_an_unknown_id() {
    let mut playlist = playlist(2);
    let second = playlist.items()[1].id;
    playlist.set_current(second);

    // Чужой идентификатор игнорируется: играющим становится трек из списка.
    let unknown = playlist.push(Path::new("/music/other.mp3"));
    playlist.remove(&[unknown]);
    playlist.set_current(unknown);

    assert_eq!(playlist.current_index(), Some(1));
    assert_eq!(playlist.current().map(|track| track.id), Some(second));
}

/// Идентификаторы треков списка — по порядку.
fn ids(playlist: &Playlist) -> Vec<TrackId> {
    playlist.items().iter().map(|track| track.id).collect()
}

/// Указатель «идентификатор → позиция» переживает удаление трека.
///
/// После удаления позиции оставшихся треков сдвинулись: поиск по
/// идентификатору обязан вести в новое место (задача 22).
#[test]
fn the_index_follows_the_tracks_after_removal() {
    let mut playlist = playlist(4);
    let ids = ids(&playlist);

    playlist.remove(&[ids[1]]);

    assert_eq!(playlist.len(), 3);
    assert_eq!(playlist.position_of(ids[0]), Some(0));
    assert_eq!(playlist.position_of(ids[1]), None);
    assert_eq!(playlist.position_of(ids[2]), Some(1));
    assert_eq!(playlist.position_of(ids[3]), Some(2));
    assert_eq!(
        playlist.track(ids[3]).map(|track| track.title.as_str()),
        Some("track3")
    );
}

/// Указатель переживает вставку пачки в середину списка.
#[test]
fn the_index_follows_the_tracks_after_insertion() {
    let mut playlist = playlist(2);
    let ids = ids(&playlist);

    let inserted = playlist.insert_paths_at(1, &[PathBuf::from("/music/new.mp3")]);

    assert_eq!(playlist.len(), 3);
    assert_eq!(playlist.position_of(ids[0]), Some(0));
    assert_eq!(playlist.position_of(inserted[0]), Some(1));
    assert_eq!(playlist.position_of(ids[1]), Some(2));
}

/// Указатель переживает перестановку строки.
#[test]
fn the_index_follows_the_tracks_after_a_move() {
    let mut playlist = playlist(3);
    let ids = ids(&playlist);

    playlist.move_track(0, 2);

    assert_eq!(playlist.position_of(ids[0]), Some(2));
    assert_eq!(playlist.position_of(ids[1]), Some(0));
    assert_eq!(playlist.position_of(ids[2]), Some(1));
}

/// Поиск трека по идентификатору находит нужный трек и даёт его изменить.
#[test]
fn a_track_is_found_by_its_id() {
    let mut playlist = playlist(3);
    let id = playlist.items()[2].id;

    assert_eq!(
        playlist.track(id).map(|track| track.title.as_str()),
        Some("track2")
    );
    let track = playlist.track_mut(id).expect("трек найден");
    track.title = "новое название".to_owned();
    assert_eq!(
        playlist.track(id).map(|track| track.title.as_str()),
        Some("новое название")
    );
}

#[test]
fn next_wraps_only_with_repeat_all() {
    let mut playlist = playlist(3);
    let sequential = PlaybackPolicy {
        repeat: RepeatMode::Sequential,
        shuffle: false,
    };
    let repeat_all = PlaybackPolicy {
        repeat: RepeatMode::RepeatAll,
        shuffle: false,
    };

    playlist.set_current(playlist.items()[0].id);
    assert_eq!(playlist.next_index(&sequential), Some(1));

    playlist.set_current(playlist.items()[2].id);
    assert_eq!(playlist.next_index(&sequential), None);
    assert_eq!(playlist.next_index(&repeat_all), Some(0));
}

#[test]
fn select_all_under_filter_selects_only_visible() {
    let mut playlist = Playlist::new();
    let keep = playlist.push(Path::new("/music/alpha.mp3"));
    let _hidden = playlist.push(Path::new("/music/beta.mp3"));
    playlist.set_filter(Some("alpha"));

    playlist.select_all();

    assert_eq!(playlist.selected_ids(), vec![keep]);
}

#[test]
fn select_many_selects_valid_batch() {
    let mut playlist = playlist(5);
    let ids = ids(&playlist);

    playlist.select_many([ids[3], ids[1], ids[3]]);

    assert_eq!(playlist.selected_ids(), vec![ids[1], ids[3]]);
    assert!(playlist.is_selected(ids[1]));
    assert!(playlist.is_selected(ids[3]));
    assert!(!playlist.is_selected(ids[2]));
}
