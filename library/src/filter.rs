//! Поиск по плейлисту: нормализация строк и отбор треков.
//!
//! Модуль владеет нормализацией (NFD, снятие диакритики, нижний регистр) и
//! правилами совпадения: слово совпадает, если нормализованный слепок трека
//! его содержит (`docs/05-playlist.md` §5).
//!
//! Поле `filter` в `Playlist` и пересчёт видимого среза живут в
//! `playlist.rs`: модель знает, какие треки отображаются, а модуль знает,
//! какие треки подходят под запрос.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::playlist::{SEARCH_SEPARATOR, Track};

/// Нормализовать строку для сравнения: NFD, без диакритики, нижний регистр.
///
/// Порядок шагов — как в плане вехи: NFD раскладывает букву с диакритикой на
/// базовую букву и комбинирующий знак, `is_combining_mark` убирает знаки, и
/// остаётся нижний регистр. Регистр приводится к нижнему — сравнение не
/// зависит от регистра и для латиницы, и для кириллицы
/// (`docs/05-playlist.md` §5).
///
/// Снятие диакритики касается и кириллицы: в NFD «й» — это «и» плюс
/// breve, а «ё» — «е» плюс умлаут, поэтому «Ваймар» и «ВАЙМАР» дают одну
/// строку «ваимар». Запрос и слепок нормализуются одинаково, и поиск
/// остаётся симметричным: «ваймар» находит «Ваймар».
pub fn normalize(text: &str) -> String {
    let stripped: String = text
        .nfd()
        .filter(|symbol| !is_combining_mark(*symbol))
        .collect();
    stripped.to_lowercase()
}

/// Активный поисковый запрос.
///
/// Слова нормализованы тем же правилом, что и слепок трека: иначе сравнение
/// шло бы по разным формам строки.
///
/// `Default` у фильтра нет намеренно: пустой список слов пропустил бы любой
/// трек, и такой «фильтр по умолчанию» выглядел бы как работающий, хотя
/// ничего не фильтрует. Фильтр выключен — это `None` ([`Filter::new`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    /// Нормализованные слова запроса: все должны присутствовать (AND).
    pub terms: Vec<String>,
}

impl Filter {
    /// Собрать фильтр из запроса.
    ///
    /// Пустой запрос — фильтр выключен, вернётся `None`. Разделитель полей
    /// `'\0'` в запросе невозможен: он отбрасывается вместе с пробелами,
    /// иначе слово могло бы пересечь границу поля.
    pub fn new(query: &str) -> Option<Self> {
        let terms: Vec<String> = query
            .split(|symbol: char| symbol.is_whitespace() || SEARCH_SEPARATOR.contains(symbol))
            .map(normalize)
            .filter(|term| !term.is_empty())
            .collect();
        if terms.is_empty() {
            return None;
        }
        Some(Self { terms })
    }

    /// Совпадает ли трек с запросом.
    ///
    /// Все слова запроса должны встретиться в нормализованном слепке трека,
    /// порядок слов не важен. Разделитель `'\0'` между полями слепка не даёт
    /// слову пересечь границу поля: в запросе разделителя быть не может.
    ///
    /// Слепок трека должен быть свежим: он пересобирается при чтении тегов
    /// (`Track::rebuild_search`), иначе фильтр искал бы по старым полям.
    pub fn matches(&self, track: &Track) -> bool {
        self.terms
            .iter()
            .all(|term| track.search.contains(term.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::{Filter, normalize};
    use crate::playlist::{Playlist, Track};
    use std::path::Path;

    /// Трек с заданными названием, исполнителем и альбомом.
    fn track(path: &str, artist: Option<&str>, album: Option<&str>) -> Track {
        let mut playlist = Playlist::new();
        let id = playlist.push(Path::new(path));
        let track = playlist.track_mut(id).expect("трек добавлен");
        track.artist = artist.map(str::to_string);
        track.album = album.map(str::to_string);
        track.rebuild_search();
        playlist.track(id).expect("трек добавлен").clone()
    }

    #[test]
    fn normalize_removes_diacritics_and_lowercases() {
        // NFD и снятие комбинирующих знаков: «é» — это «e» плюс знак,
        // который убирается, а регистр приводится к нижнему.
        assert_eq!(normalize("Éclair"), "eclair");
        assert_eq!(normalize("ÀÉÎÕÜ"), "aeiou");
    }

    #[test]
    fn normalize_folds_cyrillic_case() {
        // Регистр приводится к нижнему и для кириллицы: «Ваймар» и «ВАЙМАР»
        // дают одну и ту же строку.
        assert_eq!(normalize("Ваймар"), "ваимар");
        assert_eq!(normalize("ВАЙМАР"), "ваимар");
        // Знаки тоже снимаются: в NFD «й» — это «и» плюс breve, поэтому
        // «Ваймар» и «Ваимар» неразличимы.
        assert_eq!(normalize("Ваимар"), "ваимар");
    }

    #[test]
    fn empty_query_is_no_filter() {
        // Пустой запрос — фильтр выключен: нет ни одного слова, значит нет
        // и фильтра.
        assert_eq!(Filter::new(""), None);
        assert_eq!(Filter::new("   \t "), None);
    }

    #[test]
    fn terms_are_normalized() {
        let filter = Filter::new("Éclair Ваймар").expect("запрос не пуст");

        assert_eq!(filter.terms, ["eclair", "ваимар"]);
    }

    #[test]
    fn all_terms_must_match() {
        let filter = Filter::new("sultans ваймар").expect("запрос не пуст");

        assert!(filter.matches(&track(
            "/music/sultans of swing.flac",
            Some("Ваймар"),
            Some("Take It Easy")
        )));
        // Одно слово не совпало — трек не подходит.
        assert!(!filter.matches(&track(
            "/music/sultans of swing.flac",
            Some("Другой"),
            Some("Take It Easy")
        )));
    }

    #[test]
    fn a_term_does_not_cross_the_field_border() {
        let filter = Filter::new("альфабета").expect("запрос не пуст");

        // Название и исполнитель соседние, но слово из обоих полей не
        // совпадает: поля разделены разделителем, которого в запросе нет.
        assert!(!filter.matches(&track("/music/альфа.mp3", Some("Бета"), None)));

        // Каждое поле по отдельности совпадает.
        let alpha = Filter::new("альфа").expect("запрос не пуст");
        let beta = Filter::new("бета").expect("запрос не пуст");
        assert!(alpha.matches(&track("/music/альфа.mp3", Some("Бета"), None)));
        assert!(beta.matches(&track("/music/альфа.mp3", Some("Бета"), None)));
    }
}
