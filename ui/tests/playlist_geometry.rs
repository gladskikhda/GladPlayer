//! Геометрия плейлиста совпадает со спецификацией (docs/02-ui-spec.md, §4).
//! Расхождение — дефект макета.
//!
//! Первая группа тестов сверяет константы раскладки с таблицей координат
//! L-1…L-10. Вторая проверяет, что содержимое действительно нарисовано в
//! этих координатах: сдвиг всего содержимого константы не показывают —
//! они остаются верными, а картинка уезжает на титульную полосу (C22).

use std::path::Path;
use std::sync::OnceLock;

use egui_kittest::Harness;
use gladplayer_library::{Playlist, TrackId};
use gladplayer_ui::Density;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::playlist::{
    self, EmptyState, PlaylistNav, PlaylistRow, PlaylistScroll, PlaylistView,
};

/// Допуск сравнения координат, px.
const EPS: f32 = 0.01;

/// Прямоугольник окна: геометрия, заливка и обводка.
type RectShape = egui::epaint::RectShape;

#[test]
fn window_size_matches_spec() {
    assert_eq!(playlist::WIDTH, 420.0, "ширина плейлиста");
    assert_eq!(playlist::HEIGHT, 292.0, "высота плейлиста");
}

#[test]
fn search_and_counter_match_spec() {
    assert_eq!(playlist::SEARCH_LEFT, 12.0, "левая граница поиска");
    assert_eq!(playlist::SEARCH_RIGHT, 192.0, "правая граница поиска");
    assert_eq!(playlist::SEARCH_TOP, 37.0, "верхняя граница поиска");
    assert_eq!(playlist::SEARCH_BOTTOM, 61.0, "нижняя граница поиска");
    assert_eq!(playlist::SEARCH_ICON_X, 24.0, "иконка поиска");
    assert_eq!(playlist::SEARCH_TEXT_X, 36.0, "плейсхолдер поиска");
    let counter = playlist::COUNTER_RIGHT_OFFSET;
    assert_eq!(counter, 12.0, "отступ счётчика от правого края окна");
    assert_eq!(playlist::COUNTER_Y, 49.0, "центр счётчика");
}

#[test]
fn header_matches_spec() {
    assert_eq!(playlist::HEADER_Y, 74.0, "шапка колонок");
    assert_eq!(playlist::HEADER_DIVIDER_Y, 86.0, "разделитель шапки");
    assert_eq!(playlist::HEADER_NUMBER_X, 12.0, "x колонки номера");
    assert_eq!(playlist::HEADER_TITLE_X, 48.0, "x колонки названия");
    let duration = playlist::HEADER_DURATION_RIGHT_OFFSET;
    assert_eq!(
        duration, 12.0,
        "отступ колонки длительности от правого края"
    );
}

#[test]
fn rows_match_spec() {
    assert_eq!(playlist::ROWS_TOP, 88.0, "верх первой строки");
    assert_eq!(playlist::ROW_MARKER_LEFT, 6.0, "метка играющего");
    assert_eq!(playlist::ROW_MARKER_RIGHT, 8.0, "метка играющего");
    assert_eq!(playlist::ROW_NUMBER_X, 30.0, "правый край номера");
    assert_eq!(playlist::ROW_TITLE_X, 48.0, "x названия");
    let duration = playlist::ROW_DURATION_RIGHT_OFFSET;
    assert_eq!(duration, 14.0, "отступ длительности строки от правого края");
}

#[test]
fn footer_matches_spec() {
    assert_eq!(playlist::FOOTER_DIVIDER_OFFSET, 36.0, "разделитель футера");
    assert_eq!(playlist::FOOTER_TOP_OFFSET, 30.0, "верх кнопок футера");
    assert_eq!(playlist::FOOTER_BOTTOM_OFFSET, 10.0, "низ кнопок футера");
    assert_eq!(playlist::BUTTON_ADD_X, 12.0, "x «+ ФАЙЛ/ПАПКА»");
    assert_eq!(playlist::BUTTON_REMOVE_X, 134.0, "x «− ФАЙЛ»");
    assert_eq!(playlist::BUTTON_ALL_X, 202.0, "x «ВСЕ»");
    assert_eq!(playlist::BUTTON_ADD_W, 116.0, "ширина «+ ФАЙЛ/ПАПКА»");
    assert_eq!(playlist::BUTTON_REMOVE_W, 62.0, "ширина «− ФАЙЛ»");
    assert_eq!(playlist::BUTTON_ALL_W, 44.0, "ширина «ВСЕ»");
    assert_eq!(playlist::IMPORT_MENU_W, 140.0, "ширина меню импорта");
    assert_eq!(
        playlist::IMPORT_MENU_ITEM_H,
        26.0,
        "высота пункта меню импорта"
    );
    assert_eq!(
        playlist::IMPORT_MENU_GAP,
        4.0,
        "зазор меню импорта до кнопки"
    );
    let time = playlist::TIME_RIGHT_OFFSET;
    assert_eq!(time, 40.0, "отступ таймкода от правого края окна");
    let play = playlist::PLAY_RIGHT_OFFSET;
    assert_eq!(play, 20.0, "отступ кнопки play от правого края окна");
    assert_eq!(playlist::PLAY_RADIUS, 10.0, "радиус кнопки play");
}

#[test]
fn right_columns_follow_window_width() {
    // Правые колонки считаются от ширины окна: при ширине 420 получаются
    // координаты макета, при другой ширине — сдвинутые от правого края.
    let width = 420.0;
    let counter = width - playlist::COUNTER_RIGHT_OFFSET;
    assert_eq!(counter, 408.0, "правый край счётчика при ширине 420");
    let header = width - playlist::HEADER_DURATION_RIGHT_OFFSET;
    assert_eq!(header, 408.0, "правый край колонки длительности при 420");
    let row = width - playlist::ROW_DURATION_RIGHT_OFFSET;
    assert_eq!(row, 406.0, "правый край длительности строки при ширине 420");
    let time = width - playlist::TIME_RIGHT_OFFSET;
    assert_eq!(time, 380.0, "правый край таймкода при ширине 420");
    let play = width - playlist::PLAY_RIGHT_OFFSET;
    assert_eq!(play, 400.0, "центр кнопки play при ширине 420");
}

/// Строки плейлиста — из макета (фикстура задачи 9).
///
/// Идентификатор строки выдаёт только модель плейлиста, поэтому строки
/// получают настоящие `TrackId` из пустого списка.
fn rows() -> &'static [PlaylistRow] {
    static ROWS: OnceLock<Vec<PlaylistRow>> = OnceLock::new();
    ROWS.get_or_init(|| {
        let mut playlist = Playlist::new();
        let ids: Vec<TrackId> = (0..7)
            .map(|index| playlist.push(Path::new(&format!("/demo/track{index}.mp3"))))
            .collect();
        [
            (1, "Private Investigations", Some("6:46")),
            (2, "Sultans of Swing", Some("5:47")),
            (3, "Down to the Waterline", Some("4:10")),
            (4, "Romeo and Juliet", Some("6:00")),
            (5, "Tunnel of Love", Some("8:11")),
            (6, "Telegraph Road", Some("14:20")),
            (7, "Brothers in Arms", None),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (number, title, duration))| PlaylistRow {
            id: ids[index],
            number,
            title: title.to_owned(),
            duration: duration.map(str::to_owned),
            state: gladplayer_library::TrackState::Ok,
            playing: index == 1,
            selected: index == 1,
        })
        .collect()
    })
}

/// Данные окна плейлиста для отрисовки.
fn view() -> PlaylistView<'static> {
    PlaylistView {
        query: "",
        counter: "128 треков · 8:42:19",
        rows: rows(),
        empty: EmptyState::None,
        density: Density::Cozy,
        footer_time: "1:42 / 4:07",
        scroll: PlaylistScroll {
            offset: 0.0,
            total_rows: 7,
            first_row: 0,
        },
        nav: PlaylistNav::default(),
        scanning: false,
        import_menu: false,
        context_menu: None,
        properties: None,
        clear_confirm: false,
    }
}

/// Отрисовать окно плейлиста: прямоугольник окна и нарисованные фигуры.
///
/// Окно рисуется в харнессе размером ровно в плейлист (420×292), поэтому
/// `ui.max_rect()` — это и есть окно, а координаты фигур считаются от его
/// верхнего левого угла.
fn draw_playlist() -> (egui::Rect, Vec<egui::Shape>) {
    let view = view();
    let size = egui::Vec2::new(playlist::WIDTH, playlist::HEIGHT);
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let mut frame = 0_u32;
    let mut harness = Harness::builder().with_size(size).build(move |ctx| {
        frame += 1;
        if frame == 1 {
            // egui применяет новую таблицу шрифтов со следующего кадра,
            // поэтому в первом кадре только регистрируем семейство
            // `system-bold` (на непривязанном семействе egui паникует).
            let mut definitions = egui::FontDefinitions::default();
            let bold = egui::FontFamily::Name(theme::BOLD_FAMILY.into());
            let family = vec!["Ubuntu-Light".to_owned()];
            definitions.families.insert(bold, family);
            ctx.set_fonts(definitions);
            return;
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                assert_eq!(ui.max_rect(), window);
                playlist::draw(ui, &theme::DARK, &view);
            });
    });
    harness.run();
    let shapes: Vec<egui::Shape> = harness
        .output()
        .shapes
        .iter()
        .map(|c| c.shape.clone())
        .collect();
    (window, shapes)
}

/// Прямоугольники окна, подходящие под условие.
fn rects_where(shapes: &[egui::Shape], pred: impl Fn(&RectShape) -> bool) -> Vec<egui::Rect> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Rect(rect) if pred(rect) => Some(rect.rect),
            _ => None,
        })
        .collect()
}

/// Горизонтальные линии заданного цвета: (y, левый край, правый край).
fn hlines(shapes: &[egui::Shape], color: egui::Color32) -> Vec<(f32, f32, f32)> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::LineSegment { points, stroke }
                if stroke.color == color && (points[0].y - points[1].y).abs() < EPS =>
            {
                Some((points[0].y, points[0].x, points[1].x))
            }
            _ => None,
        })
        .collect()
}

/// Фигура подписи с указанным содержимым: левый верхний угол глифа и размер.
fn text_shape(shapes: &[egui::Shape], text: &str) -> Option<(egui::Pos2, egui::Vec2)> {
    shapes.iter().find_map(|shape| match shape {
        egui::Shape::Text(t) if t.galley.text() == text => Some((t.pos, t.galley.size())),
        _ => None,
    })
}

/// Якорь подписи по левому краю (`Align2::LEFT_CENTER`).
fn left_anchor(pos: egui::Pos2, size: egui::Vec2) -> egui::Pos2 {
    egui::Pos2::new(pos.x, pos.y + size.y / 2.0)
}

/// Якорь подписи по правому краю (`Align2::RIGHT_CENTER`).
fn right_anchor(pos: egui::Pos2, size: egui::Vec2) -> egui::Pos2 {
    egui::Pos2::new(pos.x + size.x, pos.y + size.y / 2.0)
}

/// Проверка координаты с допуском.
#[track_caller]
fn assert_near(actual: f32, expected: f32, what: &str) {
    assert!(
        (actual - expected).abs() < EPS,
        "{what}: ожидалось {expected}, получено {actual}"
    );
}

/// L-10: ползунок скроллбара — ширина 3, без трека, минимальная длина 24.
#[test]
fn scrollbar_matches_spec() {
    assert_eq!(playlist::SCROLLBAR_WIDTH, 3.0, "ширина ползунка");
    assert_eq!(
        playlist::SCROLLBAR_MIN_LENGTH,
        24.0,
        "минимальная длина ползунка"
    );
}

/// §4.2: в кадре только видимые строки плюс 2 строки запаса.
///
/// Константа закреплена числом: проверка против самой себя ничего не
/// сторожит — смена значения в коде прошла бы незамеченной.
#[test]
fn overscan_matches_spec() {
    assert_eq!(
        gladplayer_ui::widgets::playlist_rows::ROW_OVERSCAN,
        2,
        "число строк запаса сверху и снизу"
    );
}

/// Правая граница окна: ползунок скроллбара стоит у неё (L-10).
#[test]
fn scrollbar_sits_at_the_right_edge() {
    let list = gladplayer_ui::widgets::playlist_rows::list_rect(
        egui::Pos2::ZERO,
        playlist::WIDTH,
        playlist::HEIGHT,
    );
    let content = 10_000.0 * theme::size::list_row_height(Density::Cozy);
    let thumb = gladplayer_ui::widgets::playlist_rows::scrollbar_thumb(list, content, 0.0)
        .expect("ползунок есть");

    assert_eq!(thumb.width(), playlist::SCROLLBAR_WIDTH, "ширина ползунка");
    assert!(
        thumb.right() <= playlist::WIDTH && thumb.right() > playlist::WIDTH - 8.0,
        "ползунок у правого края: {}",
        thumb.right()
    );
}

/// C22: поле поиска (`x 12…192`, `y 37…61`) и счётчик (правый край `x 408`,
/// центр `y 49`) должны лежать в координатах окна.
#[test]
fn search_and_counter_are_at_spec_position() {
    let (window, shapes) = draw_playlist();
    let fill = theme::to_color32(theme::DARK.surface_sunken);
    let width = playlist::SEARCH_RIGHT - playlist::SEARCH_LEFT;
    let field = rects_where(&shapes, |rect| rect.fill == fill)
        .into_iter()
        .find(|rect| (rect.width() - width).abs() < EPS)
        .expect("поле поиска не найдено");
    let left = field.left() - window.min.x;
    let right = field.right() - window.min.x;
    let top = field.top() - window.min.y;
    let bottom = field.bottom() - window.min.y;
    assert_near(left, playlist::SEARCH_LEFT, "левая граница поиска");
    assert_near(right, playlist::SEARCH_RIGHT, "правая граница поиска");
    assert_near(top, playlist::SEARCH_TOP, "верх поля поиска");
    assert_near(bottom, playlist::SEARCH_BOTTOM, "низ поля поиска");

    let (pos, size) = text_shape(&shapes, view().counter).expect("счётчик не найден");
    let anchor = right_anchor(pos, size);
    let x = anchor.x - window.min.x;
    let y = anchor.y - window.min.y;
    let right = playlist::WIDTH - playlist::COUNTER_RIGHT_OFFSET;
    assert_near(x, right, "правый край счётчика");
    assert_near(y, playlist::COUNTER_Y, "центр счётчика");
}

/// C22: шапка колонок должна стоять на `y 74`, а колонки — на своих `x`.
///
/// Подписи шапки нарисованы с трекингом, поэтому каждый глиф — отдельная
/// фигура; односимвольная точка в кадре одна — последний глиф «ДЛИТ.».
#[test]
fn header_is_at_spec_position() {
    let (window, shapes) = draw_playlist();
    let (pos, size) = text_shape(&shapes, "#").expect("подпись «#» не найдена");
    let anchor = left_anchor(pos, size);
    let x = anchor.x - window.min.x;
    let y = anchor.y - window.min.y;
    assert_near(x, playlist::HEADER_NUMBER_X, "x колонки номера");
    assert_near(y, playlist::HEADER_Y, "центр шапки колонок");

    let (pos, size) = text_shape(&shapes, ".").expect("подпись «ДЛИТ.» не найдена");
    let anchor = right_anchor(pos, size);
    let x = anchor.x - window.min.x;
    let y = anchor.y - window.min.y;
    let right = playlist::WIDTH - playlist::HEADER_DURATION_RIGHT_OFFSET;
    assert_near(x, right, "правый край длительности");
    assert_near(y, playlist::HEADER_Y, "центр длительности");
}

/// C22: разделители шапки и подвала должны лежать на `y 86` и `y 256`.
#[test]
fn dividers_are_at_spec_position() {
    let (window, shapes) = draw_playlist();
    let color = theme::to_color32(theme::DARK.divider);
    let mut ys: Vec<f32> = hlines(&shapes, color)
        .iter()
        .map(|(y, _, _)| *y - window.min.y)
        .collect();
    ys.sort_by(f32::total_cmp);

    assert_eq!(ys.len(), 2, "число разделителей окна");
    assert_near(ys[0], playlist::HEADER_DIVIDER_Y, "разделитель шапки");
    let footer = playlist::HEIGHT - playlist::FOOTER_DIVIDER_OFFSET;
    assert_near(ys[1], footer, "разделитель подвала");
}

/// C22: первая строка должна начинаться на `y 88`, а её колонки — на своих `x`.
#[test]
fn first_row_is_at_spec_position() {
    let (window, shapes) = draw_playlist();
    let row_height = theme::size::list_row_height(Density::Cozy);
    let (pos, size) = text_shape(&shapes, "01").expect("номер первой строки не найден");
    let anchor = right_anchor(pos, size);
    let x = anchor.x - window.min.x;
    let top = anchor.y - window.min.y - row_height / 2.0;
    assert_near(x, playlist::ROW_NUMBER_X, "правый край номера");
    assert_near(top, playlist::ROWS_TOP, "верх первой строки");

    let title = text_shape(&shapes, "Private Investigations");
    let (pos, size) = title.expect("название первой строки не найдено");
    let anchor = left_anchor(pos, size);
    let x = anchor.x - window.min.x;
    assert_near(x, playlist::ROW_TITLE_X, "x названия строки");

    let (pos, size) = text_shape(&shapes, "6:46").expect("длительность первой строки не найдена");
    let anchor = right_anchor(pos, size);
    let x = anchor.x - window.min.x;
    let right = playlist::WIDTH - playlist::ROW_DURATION_RIGHT_OFFSET;
    assert_near(x, right, "правый край длительности строки");
}

/// C22: подвал — кнопки (`x 12/134/202`, `y 262…282`), таймкод (правый край
/// `x 380`, центр `y 272`) и кнопка play (`x 400`, `y 272`, радиус 10).
#[test]
fn footer_is_at_spec_position() {
    let (window, shapes) = draw_playlist();
    let stroke = theme::to_color32(theme::DARK.border);
    let buttons = rects_where(&shapes, |rect| rect.stroke.color == stroke);
    let expected = [
        (playlist::BUTTON_ADD_X, playlist::BUTTON_ADD_W),
        (playlist::BUTTON_REMOVE_X, playlist::BUTTON_REMOVE_W),
        (playlist::BUTTON_ALL_X, playlist::BUTTON_ALL_W),
    ];
    assert_eq!(buttons.len(), expected.len(), "число кнопок подвала");

    let top = playlist::HEIGHT - playlist::FOOTER_TOP_OFFSET;
    let bottom = playlist::HEIGHT - playlist::FOOTER_BOTTOM_OFFSET;
    for (button, (x, width)) in buttons.iter().zip(expected) {
        let left = button.left() - window.min.x;
        let right = button.right() - window.min.x;
        let button_top = button.top() - window.min.y;
        let button_bottom = button.bottom() - window.min.y;
        assert_near(left, x, "левая граница кнопки");
        assert_near(right, x + width, "правая граница кнопки");
        assert_near(button_top, top, "верх кнопок подвала");
        assert_near(button_bottom, bottom, "низ кнопок подвала");
    }

    let time = text_shape(&shapes, view().footer_time);
    let (pos, size) = time.expect("таймкод подвала не найден");
    let anchor = right_anchor(pos, size);
    let x = anchor.x - window.min.x;
    let y = anchor.y - window.min.y;
    let right = playlist::WIDTH - playlist::TIME_RIGHT_OFFSET;
    assert_near(x, right, "правый край таймкода");
    assert_near(y, playlist::HEIGHT - 20.0, "центр таймкода");

    let fill = theme::to_color32(theme::DARK.accent);
    let play = shapes
        .iter()
        .find_map(|shape| match shape {
            egui::Shape::Circle(circle) if circle.fill == fill => Some(circle),
            _ => None,
        })
        .expect("кнопка play не найдена");
    let x = play.center.x - window.min.x;
    let y = play.center.y - window.min.y;
    let center = playlist::WIDTH - playlist::PLAY_RIGHT_OFFSET;
    assert_near(x, center, "центр кнопки play");
    assert_near(y, playlist::HEIGHT - 20.0, "центр кнопки play");
    assert_near(play.radius, playlist::PLAY_RADIUS, "радиус кнопки play");
}

/// C22: содержимое не должно наезжать на титульную полосу (первые 29 px окна)
/// и выходить за окно.
#[test]
fn content_stays_inside_window() {
    let (window, shapes) = draw_playlist();
    for rect in rects_where(&shapes, |rect| rect.fill.a() > 0) {
        let top = rect.top() - window.min.y;
        let bottom = rect.bottom() - window.min.y;
        let left = rect.left() - window.min.x;
        let right = rect.right() - window.min.x;
        assert!(top >= theme::TITLE_BAR_H, "на титульной полосе: {top}");
        assert!(bottom <= playlist::HEIGHT + EPS, "ниже окна: {bottom}");
        assert!(left >= -EPS, "слева за окном: {left}");
        assert!(right <= playlist::WIDTH + EPS, "справа за окном: {right}");
    }
}
