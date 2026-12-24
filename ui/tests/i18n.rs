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

/// Ключи нативного окна ОС есть в обоих языках и переведены.
///
/// Надписи окна — пользовательские строки, поэтому каждая идёт через
/// `i18n::t` (INV-9), а наборы ключей ru и en обязаны совпадать.
#[test]
fn the_dialog_keys_exist_in_both_languages() {
    let keys = [
        "dialog.file.title",
        "dialog.folder.title",
        "dialog.filter.audio",
        "window.playlist.add",
        "window.playlist.import.files",
        "window.playlist.import.folder",
        "window.playlist.cancel",
    ];

    for key in keys {
        let ru = i18n::t_for(Language::Ru, key);
        let en = i18n::t_for(Language::En, key);

        assert_ne!(ru, key, "ключа нет в таблице ru: {key}");
        assert_ne!(en, key, "ключа нет в таблице en: {key}");
        assert!(!ru.is_empty(), "пустая строка ru: {key}");
        assert!(!en.is_empty(), "пустая строка en: {key}");
    }
}

/// Заголовки нативного окна переведены: в русском и английском они разные.
#[test]
fn the_dialog_titles_are_translated() {
    let ru = i18n::t_for(Language::Ru, "dialog.file.title");
    let en = i18n::t_for(Language::En, "dialog.file.title");

    assert_ne!(ru, en, "переводы ru и en совпадают");
    assert_eq!(ru, "Выбор файлов");
    assert_eq!(en, "Choose files");
}

/// Ключи окна «Справка и настройки» есть в обеих таблицах и переведены (D3).
#[test]
fn the_about_keys_exist_in_both_languages() {
    let keys = [
        "about.title",
        "about.version",
        "about.tab.hotkeys",
        "about.tab.settings",
        "about.language.label",
        "about.language.ru",
        "about.language.en",
        "about.theme.label",
        "about.theme.light",
        "about.theme.dark",
        "about.theme.system",
        "about.energy_saving",
        "about.close",
        "player.tooltip.about",
    ];

    for key in keys {
        let ru = i18n::t_for(Language::Ru, key);
        let en = i18n::t_for(Language::En, key);

        assert_ne!(ru, key, "ключа нет в таблице ru: {key}");
        assert_ne!(en, key, "ключа нет в таблице en: {key}");
        assert!(!ru.is_empty(), "пустая строка ru: {key}");
        assert!(!en.is_empty(), "пустая строка en: {key}");
    }
}

#[test]
fn placeholder_substitution_is_single_pass() {
    let rendered = gladplayer_ui::i18n::t_with_for(
        gladplayer_ui::i18n::Language::Ru,
        "window.playlist.row_title",
        &[("artist", "{title}"), ("title", "RealTitle")],
    );
    assert_eq!(rendered, "{title} — RealTitle");
}
