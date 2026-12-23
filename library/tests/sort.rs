//! Сортировка плейлиста: порядок по колонкам, стабильность, пересчёт среза.
//!
//! Идентификатор трека снаружи крейта не конструируется: поле закрытое.
//! Тест берёт идентификаторы у плейлиста.

use gladplayer_library::playlist::{PlaybackPolicy, Playlist, RepeatMode, TrackId};
use gladplayer_library::sort::{SortDir, SortKey, Sorter};
use std::path::Path;
use std::time::Duration;

/// Добавить трек с заданными полями; вернуть его идентификатор.
fn add(
    playlist: &mut Playlist,
    path: &str,
    title: &str,
    artist: Option<&str>,
    album: Option<&str>,
    duration: Option<Duration>,
) -> TrackId {
    let id = playlist.push(Path::new(path));
    let track = playlist.track_mut(id).expect("трек добавлен");
    track.title = title.to_string();
    track.artist = artist.map(str::to_string);
    track.album = album.map(str::to_string);
    track.duration = duration;
    // Слепок поиска пересобирается после чтения тегов: иначе фильтр искал бы
    // по старым полям.
    track.rebuild_search();
    id
}

/// Плейлист из трёх треков: поля подобраны так, чтобы порядок по каждой
/// колонке был своим — иначе тест на одну колонку проходил бы на сортировке
/// по другой.
fn playlist() -> Playlist {
    let mut playlist = Playlist::new();
    add(
        &mut playlist,
        "/music/mmm.mp3",
        "One",
        Some("Ваймар"),
        Some("Бег"),
        Some(Duration::from_secs(300)),
    );
    add(
        &mut playlist,
        "/music/aaa.mp3",
        "Two",
        Some("Café Tacvba"),
        Some("Эхо"),
        Some(Duration::from_secs(10)),
    );
    add(
        &mut playlist,
        "/music/zzz.mp3",
        "Three",
        Some("Ärzte"),
        Some("Альфа"),
        Some(Duration::from_secs(120)),
    );
    playlist
}

/// Названия треков в истинном порядке.
fn titles(playlist: &Playlist) -> Vec<&str> {
    playlist
        .items()
        .iter()
        .map(|track| track.title.as_str())
        .collect()
}

/// Пути треков в истинном порядке.
fn paths(playlist: &Playlist) -> Vec<String> {
    playlist
        .items()
        .iter()
        .map(|track| track.path.to_string_lossy().into_owned())
        .collect()
}

/// Названия треков видимого среза.
fn visible_titles(playlist: &Playlist) -> Vec<&str> {
    playlist
        .visible()
        .iter()
        .map(|index| {
            playlist
                .get(*index as usize)
                .map(|track| track.title.as_str())
                .unwrap_or_default()
        })
        .collect()
}

/// Плейлист из трёх треков, два из которых подходят под запрос «del mar».
///
/// Третий трек («Zulu») под запрос не подходит: он нужен, чтобы срез после
/// сортировки отличался от прежнего.
fn filtered_playlist() -> Playlist {
    let mut playlist = Playlist::new();
    add(
        &mut playlist,
        "/music/alpha.mp3",
        "Alpha del Mar",
        Some("Café Tacvba"),
        Some("Éxito"),
        None,
    );
    add(&mut playlist, "/music/zulu.mp3", "Zulu", None, None, None);
    add(
        &mut playlist,
        "/music/middle.mp3",
        "Middle del Mar",
        Some("Ärzte"),
        Some("Älpha"),
        None,
    );
    playlist.set_filter(Some("del mar"));
    playlist
}

#[test]
fn sorts_by_title() {
    let mut playlist = playlist();

    playlist.sort(SortKey::Title, SortDir::Asc);

    assert_eq!(titles(&playlist), ["One", "Three", "Two"]);
}

#[test]
fn sorts_by_artist() {
    let mut playlist = playlist();

    playlist.sort(SortKey::Artist, SortDir::Asc);

    // Сравнение по нормализованной форме: «Ärzte» — это «arzte», «Café
    // Tacvba» — «cafe tacvba», «Ваймар» — «ваимар». Порядок по байтам был бы
    // другим: «Café Tacvba» шёл бы раньше «Ärzte».
    assert_eq!(titles(&playlist), ["Three", "Two", "One"]);
}

#[test]
fn sorts_by_album() {
    let mut playlist = playlist();

    playlist.sort(SortKey::Album, SortDir::Asc);

    assert_eq!(titles(&playlist), ["Three", "One", "Two"]);
}

#[test]
fn sorts_by_duration() {
    let mut playlist = playlist();

    playlist.sort(SortKey::Duration, SortDir::Asc);

    assert_eq!(titles(&playlist), ["Two", "Three", "One"]);
}

#[test]
fn sorts_by_path() {
    let mut playlist = playlist();

    playlist.sort(SortKey::Path, SortDir::Asc);

    assert_eq!(titles(&playlist), ["Two", "One", "Three"]);
}

#[test]
fn the_descending_direction_reverses_the_column_order() {
    let mut playlist = playlist();

    playlist.sort(SortKey::Title, SortDir::Desc);

    assert_eq!(titles(&playlist), ["Two", "Three", "One"]);
}

#[test]
fn equal_tracks_keep_the_path_order() {
    let mut playlist = Playlist::new();
    add(&mut playlist, "/music/b.mp3", "Same", None, None, None);
    add(&mut playlist, "/music/a.mp3", "Same", None, None, None);
    add(&mut playlist, "/music/c.mp3", "Same", None, None, None);

    playlist.sort(SortKey::Title, SortDir::Asc);

    // Названия одинаковые — треки выстраиваются по пути: порядок устойчив и
    // не зависит от того, в каком порядке их добавили.
    assert_eq!(
        paths(&playlist),
        ["/music/a.mp3", "/music/b.mp3", "/music/c.mp3"]
    );

    // Обратный порядок — полное обращение: равные по названию треки идут по
    // пути в обратном порядке.
    playlist.sort(SortKey::Title, SortDir::Desc);
    assert_eq!(
        paths(&playlist),
        ["/music/c.mp3", "/music/b.mp3", "/music/a.mp3"]
    );
}

#[test]
fn the_comparison_ignores_case_and_diacritics() {
    let mut playlist = Playlist::new();
    add(&mut playlist, "/music/1.mp3", "Éclair", None, None, None);
    add(&mut playlist, "/music/2.mp3", "eagle", None, None, None);
    add(&mut playlist, "/music/3.mp3", "Zebra", None, None, None);

    playlist.sort(SortKey::Title, SortDir::Asc);

    // Нормализованные названия: «eclair», «eagle», «zebra». По байтам порядок
    // был бы другим: «Zebra» шло бы раньше «eagle», а «Éclair» — последним.
    assert_eq!(titles(&playlist), ["eagle", "Éclair", "Zebra"]);
}

#[test]
fn the_visible_slice_is_recomputed_with_the_filter() {
    let mut playlist = filtered_playlist();

    // До сортировки срез указывает на первый и третий треки.
    assert_eq!(playlist.visible(), [0, 2]);

    playlist.sort(SortKey::Title, SortDir::Asc);

    // Срез пересчитан по новому порядку: видны те же два трека, но теперь они
    // стоят на первых двух местах. Проверка индексов, а не названий: старый
    // срез указывал бы на индексы прежнего списка — и во второй строке стоял
    // бы «Zulu», который под запрос не подходит.
    assert_eq!(playlist.visible(), [0, 1]);
    assert_eq!(
        visible_titles(&playlist),
        ["Alpha del Mar", "Middle del Mar"]
    );
}

#[test]
fn the_sort_applies_to_the_whole_list_under_a_filter() {
    let mut playlist = filtered_playlist();

    playlist.sort(SortKey::Title, SortDir::Asc);

    // Сортируется полный список, а не только видимый срез: «Zulu» под запрос
    // не подходит, но в списке он встал на последнее место по названию.
    assert_eq!(
        titles(&playlist),
        ["Alpha del Mar", "Middle del Mar", "Zulu"]
    );
    assert_eq!(playlist.visible(), [0, 1]);
}

#[test]
fn the_descending_sort_recomputes_the_visible_slice() {
    let mut playlist = filtered_playlist();

    playlist.sort(SortKey::Title, SortDir::Desc);

    // По убыванию «Zulu» идёт первым, и видимые треки меняются местами.
    assert_eq!(
        titles(&playlist),
        ["Zulu", "Middle del Mar", "Alpha del Mar"]
    );
    assert_eq!(playlist.visible(), [1, 2]);
    assert_eq!(
        visible_titles(&playlist),
        ["Middle del Mar", "Alpha del Mar"]
    );
}

#[test]
fn the_first_click_on_a_column_starts_ascending() {
    let mut playlist = playlist();
    let mut sorter = Sorter::new();

    // До первого клика сортировки нет: колонка не выбрана. Первый клик по
    // «названию» задаёт направление по возрастанию, а не переворачивает его.
    assert_eq!(sorter.key(), None);
    assert_eq!(sorter.apply(&mut playlist, SortKey::Title), SortDir::Asc);
    assert_eq!(sorter.key(), Some(SortKey::Title));
    assert_eq!(sorter.dir(), SortDir::Asc);
    assert_eq!(titles(&playlist), ["One", "Three", "Two"]);
}

#[test]
fn a_second_click_on_the_same_column_reverses_the_direction() {
    let mut playlist = Playlist::new();
    add(&mut playlist, "/music/b.mp3", "Beta", None, None, None);
    add(&mut playlist, "/music/a.mp3", "Alpha", None, None, None);
    let mut sorter = Sorter::new();

    // Первый клик по колонке: сортировка по возрастанию.
    assert_eq!(sorter.apply(&mut playlist, SortKey::Title), SortDir::Asc);
    assert_eq!(sorter.key(), Some(SortKey::Title));
    assert_eq!(sorter.dir(), SortDir::Asc);
    assert_eq!(titles(&playlist), ["Alpha", "Beta"]);

    // Повторный клик по той же колонке: направление меняется.
    assert_eq!(sorter.apply(&mut playlist, SortKey::Title), SortDir::Desc);
    assert_eq!(sorter.dir(), SortDir::Desc);
    assert_eq!(titles(&playlist), ["Beta", "Alpha"]);

    // И третий клик — снова по возрастанию.
    assert_eq!(sorter.apply(&mut playlist, SortKey::Title), SortDir::Asc);
    assert_eq!(titles(&playlist), ["Alpha", "Beta"]);
}

#[test]
fn a_click_on_another_column_starts_ascending() {
    let mut playlist = playlist();
    let mut sorter = Sorter::new();

    sorter.apply(&mut playlist, SortKey::Title);
    sorter.apply(&mut playlist, SortKey::Title);
    assert_eq!(sorter.dir(), SortDir::Desc);

    // Другая колонка — новое направление по возрастанию.
    let dir = sorter.apply(&mut playlist, SortKey::Artist);
    assert_eq!(dir, SortDir::Asc);
    assert_eq!(sorter.key(), Some(SortKey::Artist));
    assert_eq!(sorter.dir(), SortDir::Asc);
    assert_eq!(titles(&playlist), ["Three", "Two", "One"]);
}

#[test]
fn the_playback_order_follows_the_sorted_list() {
    let mut playlist = Playlist::new();
    let beta = add(&mut playlist, "/music/b.mp3", "Beta", None, None, None);
    let gamma = add(&mut playlist, "/music/c.mp3", "Gamma", None, None, None);
    add(&mut playlist, "/music/a.mp3", "Alpha", None, None, None);

    playlist.sort(SortKey::Title, SortDir::Asc);
    assert_eq!(titles(&playlist), ["Alpha", "Beta", "Gamma"]);

    let policy = PlaybackPolicy {
        repeat: RepeatMode::Sequential,
        shuffle: false,
    };

    // При выключенном перемешивании «дальше» и «назад» идут по новому
    // отсортированному порядку списка (`docs/05-playlist.md`, §9):
    // Alpha (0) → Beta (1) → Gamma (2) → None.
    let alpha = playlist.items()[0].id;
    playlist.set_current(alpha);
    assert_eq!(playlist.next_index(&policy), Some(1));
    assert_eq!(playlist.prev_index(&policy), None);

    playlist.set_current(beta);
    assert_eq!(playlist.next_index(&policy), Some(2));
    assert_eq!(playlist.prev_index(&policy), Some(0));

    playlist.set_current(gamma);
    assert_eq!(playlist.next_index(&policy), None);
    assert_eq!(playlist.prev_index(&policy), Some(1));

    // При включённом перемешивании сохранённый порядок `order` переживает
    // сортировку, переводясь на новые индексы.
    let shuffled = PlaybackPolicy {
        repeat: RepeatMode::Sequential,
        shuffle: true,
    };
    playlist.set_current(gamma);
    assert_eq!(playlist.next_index(&shuffled), Some(0));
    playlist.set_current(beta);
    assert_eq!(playlist.next_index(&shuffled), Some(2));
}

#[test]
fn the_selection_and_the_current_track_survive_the_sort() {
    let mut playlist = playlist();
    let second = playlist.items()[1].id;

    playlist.select(second);
    playlist.set_current(second);

    playlist.sort(SortKey::Title, SortDir::Desc);

    // Выделение и играющий трек хранят идентификатор, а не индекс: сортировка
    // их не двигает.
    assert!(playlist.is_selected(second));
    assert_eq!(playlist.current().map(|track| track.id), Some(second));
}

/// После сортировки указатель «идентификатор → позиция» пересобран.
///
/// Треки поменялись местами: поиск по идентификатору обязан вести в новое
/// место, иначе пачка тегов легла бы не в те треки (задача 22).
#[test]
fn the_index_follows_the_tracks_after_the_sort() {
    let mut playlist = playlist();
    let ids: Vec<TrackId> = playlist.items().iter().map(|track| track.id).collect();

    playlist.sort(SortKey::Title, SortDir::Asc);
    // По названию по возрастанию: One, Three, Two.
    assert_eq!(titles(&playlist), ["One", "Three", "Two"]);

    // Указатель пересобран: каждый идентификатор ведёт в свой трек.
    assert_eq!(playlist.position_of(ids[0]), Some(0));
    assert_eq!(playlist.position_of(ids[2]), Some(1));
    assert_eq!(playlist.position_of(ids[1]), Some(2));
    assert_eq!(
        playlist.track(ids[0]).map(|track| track.title.as_str()),
        Some("One")
    );
    assert_eq!(
        playlist.track(ids[2]).map(|track| track.title.as_str()),
        Some("Three")
    );
    assert_eq!(
        playlist.track(ids[1]).map(|track| track.title.as_str()),
        Some("Two")
    );
}
