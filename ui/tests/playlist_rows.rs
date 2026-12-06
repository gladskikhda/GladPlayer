//! Виртуализация строк плейлиста: в кадре только видимые строки плюс запас.
//!
//! Проверка INV-10: список из 10 000 строк нельзя рисовать целиком — виджет
//! обязан ограничиться диапазоном `visible_range` и обрезать лишнее по
//! клип-ректу области списка. Харнесс — `build` (замыкание на `egui::Context`),
//! как в `ui/tests/player_geometry.rs`.

use egui_kittest::Harness;
use gladplayer_ui::widgets::playlist_rows::{
    self, FOOTER_RESERVE, PlaylistRow, ROW_MARKER_RADIUS, ROW_OVERSCAN, ROWS_TOP, visible_range,
};
use gladplayer_ui::{Density, i18n, theme};

/// Окно плейлиста в харнессе: харнесс рисует ровно в окно, поэтому координаты
/// фигур считаются от его верхнего левого угла.
const WINDOW: egui::Rect =
    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(420.0, 292.0));
/// Плотность строк в тестах: плотный список (24 px на строку).
const DENSITY: Density = Density::Dense;
/// Высота строки при плотности `Dense`, px.
const ROW_H: f32 = 24.0;
/// Число строк в большом списке.
const BIG: usize = 10_000;
/// Допуск сравнения координат, px.
const EPS: f32 = 0.01;
/// Высота области списка в окне 420×292: `h - 36 - 88`.
const LIST_H: f32 = WINDOW.max.y - FOOTER_RESERVE - ROWS_TOP;

/// Список из `count` строк: номер, название, длительность.
fn rows(count: usize) -> Vec<PlaylistRow> {
    (1..=count as u32)
        .map(|number| PlaylistRow {
            number,
            title: format!("Трек {number}"),
            duration: Some(format!("{}:{:02}", number % 4 + 1, number % 60)),
            playing: false,
            selected: false,
        })
        .collect()
}

/// Нарисовать строки в окне плейлиста: нарисованные фигуры.
fn draw_list(rows: Vec<PlaylistRow>, empty: bool) -> Vec<egui::epaint::ClippedShape> {
    let mut harness = Harness::builder()
        .with_size(WINDOW.size())
        .build(move |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    let window = ui.max_rect();
                    playlist_rows::draw_rows(
                        ui,
                        &theme::DARK,
                        &rows,
                        empty,
                        DENSITY,
                        egui::Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H),
                        window.width(),
                        window.height(),
                    );
                });
        });
    harness.run();
    harness.output().shapes.clone()
}

/// Текстовые фигуры: содержимое, левый верхний угол глифа и его размер.
///
/// `TextShape.pos` — левый верхний угол глифа, а не точка якоря: якорь
/// восстанавливается по `Align2` (по центру по вертикали — `pos.y + h / 2`).
fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Pos2, egui::Vec2)> {
    shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(t) => Some((t.galley.text().to_owned(), t.pos, t.galley.size())),
            _ => None,
        })
        .collect()
}

/// Номера строк среди текстов: номер — единственная цифровая подпись списка
/// (названия содержат буквы, длительности — двоеточие).
fn numbers(texts: &[(String, egui::Pos2, egui::Vec2)]) -> Vec<&str> {
    texts
        .iter()
        .map(|(text, _, _)| text.as_str())
        .filter(|text| !text.is_empty() && text.chars().all(|ch| ch.is_ascii_digit()))
        .collect()
}

/// Координата совпадает с ожидаемой (с допуском `EPS`).
fn near(actual: f32, expected: f32, what: &str) {
    assert!(
        (actual - expected).abs() < EPS,
        "{what}: ожидалось {expected}, получено {actual}"
    );
}

/// Диапазон `visible_range`: пустой список, короткий список, нулевые размеры.
#[test]
fn visible_range_covers_expected_cases() {
    assert_eq!(visible_range(0, ROW_H, LIST_H), 0..0, "пустой список");
    assert_eq!(visible_range(3, ROW_H, LIST_H), 0..3, "короткий список");
    assert_eq!(visible_range(BIG, 0.0, LIST_H), 0..0, "нулевая высота");
    assert_eq!(visible_range(BIG, ROW_H, 0.0), 0..0, "нулевая область");
}

/// Большой список: диапазон — видимые строки плюс запас, но не весь список.
#[test]
fn visible_range_covers_visible_rows_and_overscan() {
    let visible = (LIST_H / ROW_H).ceil() as usize;
    let range = visible_range(BIG, ROW_H, LIST_H);
    let count = range.end - range.start;
    assert_eq!(range.start, 0, "диапазон начинается с первой строки");
    assert_eq!(count, visible + ROW_OVERSCAN, "видимые + запас");
    assert!(range.end < BIG, "диапазон не покрывает весь список");
}

/// INV-10: при 10 000 строк нарисованы только видимые плюс запас.
///
/// Тест ловит вариант «рисуем все строки»: тогда номеров было бы 10 000.
/// Заодно — C22: первая строка ниже титульной полосы и на высоте спецификации
/// (`y 88` в координатах окна), а область строк обрезается клип-ректом
/// `y 88…256`.
#[test]
fn draws_only_visible_rows() {
    let shapes = draw_list(rows(BIG), false);
    let texts = texts(&shapes);
    let numbers = numbers(&texts);
    let range = visible_range(BIG, ROW_H, LIST_H);
    let count = range.end - range.start;

    assert!(numbers.len() <= count, "нарисовано {} строк", numbers.len());
    assert!(numbers.len() >= count - ROW_OVERSCAN, "мало строк");
    assert!(numbers.len() < BIG / 10, "целиком: {} строк", numbers.len());
    assert_eq!(numbers.first().copied(), Some("01"), "первая строка");

    let (_, pos, size) = texts
        .iter()
        .find(|(text, _, _)| text == "01")
        .expect("номер первой строки не найден");
    let y = pos.y + size.y / 2.0;
    assert!(y >= theme::TITLE_BAR_H, "строка на титульной полосе: {y}");
    near(y, ROWS_TOP + ROW_H / 2.0, "центр первой строки");

    let clip = shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(_) => Some(clipped.clip_rect),
            _ => None,
        })
        .expect("строки не нарисованы");
    near(clip.top(), ROWS_TOP, "верх клип-ректа");
    near(
        clip.bottom(),
        WINDOW.max.y - FOOTER_RESERVE,
        "низ клип-ректа",
    );
}

/// Пустое состояние: две подписи по центру области списка (§4.2).
#[test]
fn empty_state_is_centered() {
    let shapes = draw_list(Vec::new(), true);
    let texts = texts(&shapes);
    let empty = i18n::t("window.playlist.empty");
    let hint = i18n::t("window.playlist.empty_hint");
    let found: Vec<_> = texts.iter().filter(|(text, _, _)| *text == empty).collect();
    let hints = texts.iter().filter(|(t, _, _)| *t == hint).count();
    assert_eq!(found.len(), 1, "подпись пустого состояния");
    assert_eq!(hints, 1, "подсказка пустого состояния");

    let (_, pos, size) = found[0];
    let center_y = pos.y + size.y / 2.0;
    let want = (ROWS_TOP + WINDOW.max.y - FOOTER_RESERVE) / 2.0;
    near(center_y, want, "центр пустого состояния");
    assert!(numbers(&texts).is_empty(), "в пустом списке нет строк");
}

#[test]
fn playing_marker_radius_matches_spec() {
    // Радиус метки играющего трека — из эталона `design/make_mockup.py`.
    assert_eq!(ROW_MARKER_RADIUS, 1, "радиус метки играющего трека");
}
