//! Таблицы строк ru и en должны быть одинаковыми.
//!
//! Правило INV-9 и требование локализации (docs/07-platform.md, §7).

use gladplayer_ui::i18n::{self, Language};

#[test]
fn both_languages_have_same_keys() {
    let ru = i18n::keys(Language::Ru);
    let en = i18n::keys(Language::En);

    assert!(!ru.is_empty(), "таблица строк пуста");
    assert_eq!(ru, en, "наборы ключей ru и en разошлись");
}

#[test]
fn known_key_resolves() {
    let ru = i18n::t_for(Language::Ru, "window.player.title");
    let en = i18n::t_for(Language::En, "window.player.title");

    assert!(!ru.is_empty(), "строка по ключу пуста");
    assert_ne!(ru, "window.player.title", "ключ не найден в таблице ru");
    assert_ne!(ru, en, "переводы ru и en совпадают");
}

#[test]
fn unknown_key_returns_key_itself() {
    assert_eq!(
        i18n::t_for(Language::Ru, "no.such.key"),
        "no.such.key",
        "неизвестный ключ должен возвращаться как есть"
    );
}

#[test]
fn language_switches_without_restart() {
    i18n::set_language(Language::En);
    assert_eq!(i18n::language(), Language::En);
    i18n::set_language(Language::Ru);
    assert_eq!(i18n::language(), Language::Ru);
}

/// Формат счётчика задан ключом i18n: формат переводим, числа —
/// данные (INV-9, спека вехи §6).
#[test]
fn the_counter_format_is_translated_and_numbers_are_substituted() {
    let ru = i18n::t_with_for(
        Language::Ru,
        "window.playlist.counter_filtered",
        &[("visible", "12"), ("total", "128")],
    );
    let en = i18n::t_with_for(
        Language::En,
        "window.playlist.counter_filtered",
        &[("visible", "12"), ("total", "128")],
    );

    assert_eq!(ru, "12 из 128", "формат счётчика по-русски");
    assert_eq!(en, "12 of 128", "формат счётчика по-английски");
}

/// Без фильтра счётчик — «M треков · суммарное время»: формат переводим,
/// слово «треков» берётся отдельным ключом (INV-9, `docs/02-ui-spec.md` §4.2).
#[test]
fn the_total_counter_shows_the_count_the_word_and_the_time() {
    let ru = i18n::t_with_for(
        Language::Ru,
        "window.playlist.counter_total",
        &[("total", "128"), ("tracks", "треков"), ("time", "8:42:19")],
    );
    let en = i18n::t_with_for(
        Language::En,
        "window.playlist.counter_total",
        &[("total", "128"), ("tracks", "tracks"), ("time", "8:42:19")],
    );

    assert_eq!(ru, "128 треков · 8:42:19", "счётчик без фильтра по-русски");
    assert_eq!(
        en, "128 tracks · 8:42:19",
        "счётчик без фильтра по-английски"
    );
}

/// Слово «треков» переводимо и в обеих локалях разное.
#[test]
fn the_tracks_word_is_translated() {
    let ru = i18n::t_for(Language::Ru, "window.playlist.tracks");
    let en = i18n::t_for(Language::En, "window.playlist.tracks");

    assert_ne!(ru, "window.playlist.tracks", "ключ не найден в таблице ru");
    assert_ne!(ru, en, "переводы ru и en совпадают");
}
