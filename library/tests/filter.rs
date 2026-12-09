//! Поиск по плейлисту: фильтр по названию, исполнителю, альбому и имени файла.
//!
//! Идентификатор трека снаружи крейта не конструируется: поле закрытое.
//! Тест берёт идентификаторы у плейлиста.

use gladplayer_library::filter::{Filter, normalize};
use gladplayer_library::playlist::{Playlist, TrackId};
use std::path::Path;

/// Добавить трек с исполнителем и альбомом; вернуть его идентификатор.
fn add(playlist: &mut Playlist, path: &str, artist: Option<&str>, album: Option<&str>) -> TrackId {
    let id = playlist.push(Path::new(path));
    let track = playlist.track_mut(id).expect("трек добавлен");
    track.artist = artist.map(str::to_string);
    track.album = album.map(str::to_string);
    // Слепок поиска пересобирается после чтения тегов: иначе фильтр искал бы
    // по старым полям.
    track.rebuild_search();
    id
}

/// Плейлист из четырёх треков с разными названиями, исполнителями и альбомами.
fn playlist() -> Playlist {
    let mut playlist = Playlist::new();
    add(
        &mut playlist,
        "/music/Sultans of Swing.flac",
        Some("Ваймар"),
        Some("Take It Easy"),
    );
    add(
        &mut playlist,
        "/music/Café del Mar.mp3",
        Some("Café Tacvba"),
        Some("Éxito"),
    );
    add(&mut playlist, "/music/Трек три.mp3", None, None);
    // Название и исполнитель соседние: слово из обоих полей не должно
    // совпадать.
    add(&mut playlist, "/music/альфа.mp3", Some("Бета"), None);
    playlist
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

#[test]
fn filter_ignores_the_case() {
    let mut playlist = playlist();

    playlist.set_filter(Some("SULTANS"));
    assert_eq!(visible_titles(&playlist), ["Sultans of Swing"]);

    playlist.set_filter(Some("sultans"));
    assert_eq!(visible_titles(&playlist), ["Sultans of Swing"]);
}

#[test]
fn filter_ignores_diacritics() {
    let mut playlist = playlist();

    // «Café Tacvba» ищется как «cafe tacvba», а «Éxito» — как «exito».
    playlist.set_filter(Some("cafe tacvba"));
    assert_eq!(visible_titles(&playlist), ["Café del Mar"]);

    playlist.set_filter(Some("exito"));
    assert_eq!(visible_titles(&playlist), ["Café del Mar"]);
}

#[test]
fn filter_folds_the_cyrillic_case() {
    let mut playlist = playlist();

    playlist.set_filter(Some("ВАЙМАР"));
    assert_eq!(visible_titles(&playlist), ["Sultans of Swing"]);

    playlist.set_filter(Some("Трек"));
    assert_eq!(visible_titles(&playlist), ["Трек три"]);
}

#[test]
fn all_words_must_match() {
    let mut playlist = playlist();

    // Два слова — оба должны совпасть.
    playlist.set_filter(Some("sultans ваймар"));
    assert_eq!(visible_titles(&playlist), ["Sultans of Swing"]);

    // Одного слова не хватило: трек не подходит.
    playlist.set_filter(Some("sultans никто"));
    assert!(playlist.visible().is_empty());
}

#[test]
fn word_order_does_not_matter() {
    let mut playlist = playlist();

    playlist.set_filter(Some("sultans ваймар"));
    let first = playlist.visible().to_vec();

    playlist.set_filter(Some("ваймар sultans"));

    assert_eq!(playlist.visible(), first.as_slice());
}

#[test]
fn a_word_does_not_cross_the_field_border() {
    let mut playlist = playlist();

    // Название «Альфа» и исполнитель «Бета» стоят рядом, но слово из обоих
    // полей не совпадает: поля разделены разделителем, которого в запросе
    // быть не может.
    playlist.set_filter(Some("альфабета"));
    assert!(playlist.visible().is_empty());

    // Каждое поле по отдельности совпадает.
    playlist.set_filter(Some("альфа"));
    assert_eq!(visible_titles(&playlist), ["альфа"]);

    playlist.set_filter(Some("бета"));
    assert_eq!(visible_titles(&playlist), ["альфа"]);
}

#[test]
fn an_empty_query_turns_the_filter_off() {
    let mut playlist = playlist();

    // Пустой запрос — фильтра нет: `None`.
    assert_eq!(Filter::new(""), None);

    playlist.set_filter(Some("sultans"));
    assert_eq!(playlist.visible().len(), 1);

    playlist.set_filter(Some(""));
    assert_eq!(playlist.visible().len(), 4);
}

#[test]
fn removing_the_filter_restores_the_full_list() {
    let mut playlist = playlist();

    playlist.set_filter(Some("sultans"));
    assert_eq!(visible_titles(&playlist), ["Sultans of Swing"]);

    // Фильтр снят — снова видны все треки.
    playlist.set_filter(None);
    assert_eq!(
        visible_titles(&playlist),
        ["Sultans of Swing", "Café del Mar", "Трек три", "альфа",]
    );
}

#[test]
fn the_visible_slice_matches_the_filtered_tracks() {
    let mut playlist = playlist();

    playlist.set_filter(Some("del mar"));

    // Срез совпадает с отфильтрованными треками: индексы ведут в `items`,
    // и каждый трек среза подходит под запрос. Ожидаемый список считается
    // по сырому названию — так проверка не повторяет саму себя.
    let expected: Vec<usize> = playlist
        .items()
        .iter()
        .enumerate()
        .filter(|(_, track)| track.title.to_lowercase().contains("del mar"))
        .map(|(index, _)| index)
        .collect();
    let visible: Vec<usize> = playlist
        .visible()
        .iter()
        .map(|index| *index as usize)
        .collect();

    assert_eq!(visible, expected);
}

#[test]
fn the_filter_survives_a_change_of_the_list() {
    let mut playlist = playlist();

    playlist.set_filter(Some("sultans"));
    playlist.push(Path::new("/music/sultans reprise.mp3"));

    // Список изменился — срез пересчитан по активному фильтру: новый трек
    // подходит под запрос и попал в срез.
    assert_eq!(
        visible_titles(&playlist),
        ["Sultans of Swing", "sultans reprise"]
    );
}

#[test]
fn extending_the_list_recomputes_the_visible_slice() {
    let mut playlist = playlist();

    playlist.set_filter(Some("sultans"));
    playlist.extend(&["/music/sultans reprise.mp3", "/music/Трек четыре.mp3"]);

    // Пачка добавлена — срез пересчитан: под запрос попал подходящий трек,
    // неподходящий в срез не вошёл.
    assert_eq!(
        visible_titles(&playlist),
        ["Sultans of Swing", "sultans reprise"]
    );
}

#[test]
fn inserting_a_track_recomputes_the_visible_slice() {
    let mut playlist = playlist();

    playlist.set_filter(Some("sultans"));
    let third = playlist.items()[2].id;
    let removed = playlist.remove(&[third]);
    assert_eq!(visible_titles(&playlist), ["Sultans of Swing"]);

    let track = removed.into_iter().next().expect("трек убран");
    assert!(playlist.insert_at(0, track));

    // Вставленный трек встал на нулевую позицию: индексы видимого среза
    // сдвинулись, и сам срез пересчитан.
    assert_eq!(visible_titles(&playlist), ["Sultans of Swing"]);
    assert_eq!(playlist.visible(), &[1]);
}

#[test]
fn moving_a_row_recomputes_the_visible_slice() {
    let mut playlist = Playlist::new();
    add(&mut playlist, "/music/альфа.mp3", None, None);
    add(&mut playlist, "/music/бета.mp3", None, None);
    add(&mut playlist, "/music/гамма.mp3", None, None);

    // Запрос «а» совпадает со всеми треками: в срезе три строки.
    playlist.set_filter(Some("а"));
    assert_eq!(visible_titles(&playlist), ["альфа", "бета", "гамма"]);

    // Перестановка строк: срез пересчитан и показывает новый порядок.
    playlist.move_track(0, 2);
    assert_eq!(visible_titles(&playlist), ["бета", "гамма", "альфа"]);
}

#[test]
fn clearing_the_list_empties_the_visible_slice() {
    let mut playlist = playlist();

    playlist.set_filter(Some("sultans"));
    assert_eq!(visible_titles(&playlist), ["Sultans of Swing"]);

    playlist.clear();

    // Список очищен — срезу нечего показывать.
    assert!(playlist.visible().is_empty());
    assert!(playlist.is_empty());
}

#[test]
fn current_survives_the_filter() {
    let mut playlist = playlist();
    let third = playlist.items()[2].id;
    playlist.set_current(third);

    playlist.set_filter(Some("sultans"));

    // Играющий трек сохранился по идентификатору: фильтрация ломает индексы,
    // но не трек.
    assert_eq!(playlist.current().map(|track| track.id), Some(third));
    // В видимый срез он не попал — и прокручивать его туда никто не станет.
    assert_eq!(visible_titles(&playlist), ["Sultans of Swing"]);
}

#[test]
fn normalize_folds_the_case_and_drops_diacritics() {
    assert_eq!(normalize("Éclair"), "eclair");
    // Знаки снимаются и в кириллице: «й» — это «и» плюс breve.
    assert_eq!(normalize("Ваймар"), "ваимар");
}
