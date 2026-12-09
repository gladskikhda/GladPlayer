//! Фиктивные данные для статичного макета (M0-5).
//!
//! Значения — из эталонного макета `design/make_mockup.py`. Данные окна
//! проигрывателя и плейлиста уже берутся из `AppState` (INV-5); демо-строки
//! списка остались для золотых снимков, а прокрутка в них не нужна.

use std::sync::LazyLock;
use std::time::Duration;

use gladplayer_ui::Density;
use gladplayer_ui::i18n;
use gladplayer_ui::widgets::eq::{BAND_COUNT, EqView};
use gladplayer_ui::widgets::player::{PlayerView, SPECTRUM_BARS};
use gladplayer_ui::widgets::playlist::{EmptyState, PlaylistRow, PlaylistScroll, PlaylistView};

/// Значения полос эквалайзера: децибелы из макета, делённые на диапазон
/// ±20 дБ (`docs/02-ui-spec.md`, §3: значение полосы — −1.0..=1.0).
const BANDS: [f32; BAND_COUNT] = [
    -0.05, 0.15, 0.275, 0.2, 0.05, -0.075, 0.075, 0.225, 0.3, 0.125,
];

/// Данные окна проигрывателя.
///
/// Трек играет: по спецификации P-11 круг play/pause показывает паузу,
/// а отдельная кнопка паузы (P-12) скрыта.
pub fn player() -> PlayerView<'static> {
    PlayerView {
        title: "Sultans of Swing",
        subtitle: "Dire Straits — Alchemy Live",
        codec: "FLAC 44.1 · 2ch",
        position: Duration::from_secs(102),
        duration: Duration::from_secs(247),
        playing: true,
        loading: false,
        volume: 0.68,
        spectrum: spectrum(),
    }
}

/// Данные окна эквалайзера.
pub fn equalizer() -> EqView<'static> {
    EqView {
        enabled: true,
        auto: false,
        preset: "Flat",
        preamp: 0.0,
        bands: BANDS,
    }
}

/// Данные окна плейлиста.
///
/// Счётчик приходит извне: слово «треков» переводимо, поэтому его собирает
/// вызывающий (INV-9), а виджет получает готовую строку.
pub fn playlist(counter: &str) -> PlaylistView<'_> {
    PlaylistView {
        query: "",
        counter,
        rows: ROWS.as_slice(),
        empty: EmptyState::None,
        // Плотность `Dense`: в макете строки идут через 24 px
        // (`design/make_mockup.py`, `cy = ry + i*24 + 12`).
        density: Density::Dense,
        footer_time: "1:42 / 4:07",
        // Демо-список не прокручивается: смещение нулевое, строки — все.
        scroll: PlaylistScroll {
            offset: 0.0,
            total_rows: ROWS.len(),
            first_row: 0,
        },
    }
}

/// Счётчик плейлиста: «128 треков · 8:42:19».
///
/// Числа — данные, слово — из i18n (INV-9): в английской локали счётчик
/// остаётся осмысленным.
pub fn playlist_counter() -> String {
    format!("128 {} · 8:42:19", i18n::t("window.playlist.tracks"))
}

/// Спектр: значения из макета — две синусоиды с долями 0,55 и 0,45 и
/// общим множителем 0,92.
fn spectrum() -> [f32; SPECTRUM_BARS] {
    let mut values = [0.0_f32; SPECTRUM_BARS];
    for (index, value) in values.iter_mut().enumerate() {
        let a = (index as f32 * 0.55).sin().abs();
        let b = (index as f32 * 0.19 + 1.2).sin().abs();
        *value = (a * 0.55 + b * 0.45).min(1.0) * 0.92;
    }
    values
}

/// Строки плейлиста — из макета. Играет и выделена вторая строка, у
/// седьмой нет файла.
///
/// `LazyLock`, а не `static`: строка хранит `String`, а такой тип нельзя
/// создать в константном выражении.
static ROWS: LazyLock<[PlaylistRow; 7]> = LazyLock::new(|| {
    [
        PlaylistRow {
            number: 1,
            title: "Private Investigations".to_owned(),
            duration: Some("6:46".to_owned()),
            playing: false,
            selected: false,
        },
        PlaylistRow {
            number: 2,
            title: "Sultans of Swing".to_owned(),
            duration: Some("5:47".to_owned()),
            playing: true,
            selected: true,
        },
        PlaylistRow {
            number: 3,
            title: "Down to the Waterline".to_owned(),
            duration: Some("4:10".to_owned()),
            playing: false,
            selected: false,
        },
        PlaylistRow {
            number: 4,
            title: "Romeo and Juliet".to_owned(),
            duration: Some("6:00".to_owned()),
            playing: false,
            selected: false,
        },
        PlaylistRow {
            number: 5,
            title: "Tunnel of Love".to_owned(),
            duration: Some("8:11".to_owned()),
            playing: false,
            selected: false,
        },
        PlaylistRow {
            number: 6,
            title: "Telegraph Road".to_owned(),
            duration: Some("14:20".to_owned()),
            playing: false,
            selected: false,
        },
        PlaylistRow {
            number: 7,
            title: "Brothers in Arms".to_owned(),
            duration: None,
            playing: false,
            selected: false,
        },
    ]
});
