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

/// Без фильтра счётчик — просто число треков.
#[test]
fn the_total_counter_is_only_a_number() {
    for language in [Language::Ru, Language::En] {
        assert_eq!(
            i18n::t_with_for(
                language,
                "window.playlist.counter_total",
                &[("total", "128")]
            ),
            "128",
            "счётчик без фильтра — только число"
        );
    }
}
