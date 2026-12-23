//! Геометрия плейлиста совпадает со спецификацией (docs/02-ui-spec.md, §4).
//! Расхождение — дефект макета.
//!
//! Первая группа тестов сверяет константы раскладки с таблицей координат
//! L-1…L-6. Вторая проверяет, что содержимое действительно нарисовано в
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
fn rows_match_spec() {
    assert_eq!(playlist::ROWS_TOP, 31.0, "верх первой строки");
    assert_eq!(playlist::ROW_MARKER_LEFT, 6.0, "метка играющего");
    assert_eq!(playlist::ROW_MARKER_RIGHT, 8.0, "метка играющего");
    assert_eq!(playlist::ROW_NUMBER_X, 30.0, "правый край номера");
    assert_eq!(playlist::ROW_TITLE_X, 48.0, "x строки 1 и строки 2");
    let duration = playlist::ROW_DURATION_RIGHT_OFFSET;
    assert_eq!(duration, 14.0, "отступ длительности строки от правого края");
    assert_eq!(
        playlist::ROW_LINE1_CENTER_OFFSET,
        7.0,
        "центр строки 1 от середины строки"
    );
    assert_eq!(
        playlist::ROW_LINE2_CENTER_OFFSET,
        8.0,
        "центр строки 2 от середины строки"
    );
}

#[test]
fn footer_matches_spec() {
    assert_eq!(playlist::FOOTER_DIVIDER_OFFSET, 50.0, "разделитель подвала");
    assert_eq!(playlist::COUNTER_BOTTOM_OFFSET, 40.0, "центр счётчика");
    assert_eq!(
        playlist::FOOTER_TOP_OFFSET,
        32.0,
        "верх строки поиска и значков"
    );
    assert_eq!(
        playlist::FOOTER_BOTTOM_OFFSET,
        8.0,
        "низ строки поиска и значков"
    );
    assert_eq!(playlist::BUTTON_SIZE, 24.0, "сторона хит-зоны значка");
    assert_eq!(playlist::BUTTON_GAP, 4.0, "зазор между значками");
    assert_eq!(
        playlist::BUTTON_ADD_RIGHT_OFFSET,
        64.0,
        "правый край хит-зоны «добавить»"
    );
    assert_eq!(
        playlist::BUTTON_REMOVE_RIGHT_OFFSET,
        36.0,
        "правый край хит-зоны «удалить»"
    );
    assert_eq!(
        playlist::BUTTON_ALL_RIGHT_OFFSET,
        8.0,
        "правый край хит-зоны «выделить всё»"
    );
    assert_eq!(playlist::IMPORT_MENU_W, 140.0, "ширина меню импорта");
    assert_eq!(
        playlist::IMPORT_MENU_ITEM_H,
        26.0,
        "высота пункта меню импорта"
    );
    assert_eq!(
        playlist::IMPORT_MENU_GAP,
        4.0,
        "зазор меню импорта до значка"
    );
}

#[test]
fn search_matches_spec() {
    assert_eq!(playlist::SEARCH_LEFT, 12.0, "левая граница поиска");
    assert_eq!(playlist::SEARCH_RIGHT, 192.0, "правая граница поиска");
    assert_eq!(playlist::SEARCH_ICON_X, 24.0, "иконка поиска");
    assert_eq!(playlist::SEARCH_TEXT_X, 36.0, "плейсхолдер поиска");
}

#[test]
fn right_columns_follow_window_width() {
    // Правые колонки считаются от ширины окна: при ширине 420 получаются
    // координаты макета, при другой ширине — сдвинутые от правого края.
    let width = 420.0;
    let row = width - playlist::ROW_DURATION_RIGHT_OFFSET;
    assert_eq!(row, 406.0, "правый край длительности строки при ширине 420");
    let add = width - playlist::BUTTON_ADD_RIGHT_OFFSET;
    assert_eq!(add, 356.0, "правый край хит-зоны «добавить» при ширине 420");
    let remove = width - playlist::BUTTON_REMOVE_RIGHT_OFFSET;
    assert_eq!(
        remove, 384.0,
        "правый край хит-зоны «удалить» при ширине 420"
    );
    let all = width - playlist::BUTTON_ALL_RIGHT_OFFSET;
    assert_eq!(all, 412.0, "правый край хит-зоны «выделить всё» при 420");
    let counter = width / 2.0;
    assert_eq!(
        counter, 210.0,
        "центр счётчика по горизонтали при ширине 420"
    );
}

/// Зазор последнего значка до правого края равен нижнему (L-5, M5-R11).
#[test]
fn footer_button_margins_match_the_bottom_one() {
    assert_eq!(
        playlist::BUTTON_ALL_RIGHT_OFFSET,
        playlist::FOOTER_BOTTOM_OFFSET,
        "правый зазор значков равен нижнему"
    );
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
            (
                1,
                "Private Investigations",
                Some("Alchemy Live"),
                Some("6:46"),
            ),
            (2, "Sultans of Swing", Some("Communiqué"), Some("5:47")),
            (
                3,
                "Down to the Waterline",
                Some("Dire Straits"),
                Some("4:10"),
            ),
            (4, "Romeo and Juliet", Some("Alchemy Live"), Some("6:00")),
            (5, "Tunnel of Love", Some("Alchemy Live"), Some("8:11")),
            (6, "Telegraph Road", Some("Alchemy Live"), Some("14:20")),
            (7, "Brothers in Arms", Some("Brothers in Arms"), None),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (number, title, album, duration))| PlaylistRow {
            id: ids[index],
            number,
            title: title.to_owned(),
            album: album.map(str::to_owned),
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

/// Якорь подписи по центру (`Align2::CENTER_CENTER`).
fn center_anchor(pos: egui::Pos2, size: egui::Vec2) -> egui::Pos2 {
    pos + size / 2.0
}

/// Точки ломаных глифов, целиком попадающих в зону: значки рисуются путями,
/// и охват всех точек глифа центрирован в хит-зоне.
fn glyph_points(shapes: &[egui::Shape], zone: egui::Rect) -> Vec<egui::Pos2> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Path(path) => {
                let inside = path.points.iter().all(|point| zone.contains(*point));
                inside.then(|| path.points.to_vec())
            }
            _ => None,
        })
        .collect::<Vec<_>>()
        .into_iter()
        .flatten()
        .collect()
}

/// Проверка координаты с допуском.
#[track_caller]
fn assert_near(actual: f32, expected: f32, what: &str) {
    assert!(
        (actual - expected).abs() < EPS,
        "{what}: ожидалось {expected}, получено {actual}"
    );
}

/// L-6: ползунок скроллбара — ширина 3, без трека, минимальная длина 24.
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

/// Правая граница окна: ползунок скроллбара стоит у неё (L-6).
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

/// C22: поле поиска (`x 12…192`, низ окна `32…8`) и счётчик (центр окна
/// по горизонтали, центр `y = h-40`) должны лежать в координатах окна.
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
    assert_near(
        top,
        playlist::HEIGHT - playlist::FOOTER_TOP_OFFSET,
        "верх поля поиска",
    );
    assert_near(
        bottom,
        playlist::HEIGHT - playlist::FOOTER_BOTTOM_OFFSET,
        "низ поля поиска",
    );

    let (pos, size) = text_shape(&shapes, view().counter).expect("счётчик не найден");
    let anchor = center_anchor(pos, size);
    let x = anchor.x - window.min.x;
    let y = anchor.y - window.min.y;
    assert_near(x, playlist::WIDTH / 2.0, "счётчик по центру окна");
    assert_near(
        y,
        playlist::HEIGHT - playlist::COUNTER_BOTTOM_OFFSET,
        "центр счётчика",
    );
}

/// C22: разделитель в окне один — над подвалом (`y = h-50`); шапки над
/// списком нет (M5-R10).
#[test]
fn dividers_are_at_spec_position() {
    let (window, shapes) = draw_playlist();
    let color = theme::to_color32(theme::DARK.divider);
    let mut ys: Vec<f32> = hlines(&shapes, color)
        .iter()
        .map(|(y, _, _)| *y - window.min.y)
        .collect();
    ys.sort_by(f32::total_cmp);

    assert_eq!(ys.len(), 1, "число разделителей окна");
    let footer = playlist::HEIGHT - playlist::FOOTER_DIVIDER_OFFSET;
    assert_near(ys[0], footer, "разделитель подвала");
}

/// Базовая линия нарисованного текста в координатах окна.
///
/// `Glyph::pos.y` — базовая линия относительно строки галереи.
fn text_baseline(shapes: &[egui::Shape], text: &str) -> Option<f32> {
    shapes.iter().find_map(|shape| match shape {
        egui::Shape::Text(t) if t.galley.text() == text => {
            let row = t.galley.rows.first()?;
            let glyph = row.glyphs.first()?;
            Some(t.pos.y + row.pos.y + glyph.pos.y)
        }
        _ => None,
    })
}

/// C22: первая строка начинается на `y 31`; номер, строка 1 и длительность
/// стоят на одной базовой линии, строка 2 (альбом) — на своей (§4.1).
#[test]
fn first_row_is_at_spec_position() {
    let (window, shapes) = draw_playlist();
    let row_height = theme::size::list_row_height(Density::Cozy);
    let (pos, size) =
        text_shape(&shapes, "Private Investigations").expect("строка 1 первой строки не найдена");
    let anchor = left_anchor(pos, size);
    let line1 = anchor.y - window.min.y;
    let top = line1 - row_height / 2.0 + playlist::ROW_LINE1_CENTER_OFFSET;
    assert_near(anchor.x - window.min.x, playlist::ROW_TITLE_X, "x строки 1");
    assert_near(top, playlist::ROWS_TOP, "верх первой строки");

    // Номер и длительность — на базовой линии названия, а не на её центре:
    // у моно-шрифта базовая линия сидит в строке иначе (M5-R11).
    let title_baseline = text_baseline(&shapes, "Private Investigations")
        .expect("базовая линия строки 1 не найдена")
        - window.min.y;

    let number = text_baseline(&shapes, "01").expect("номер первой строки не найден");
    assert_near(
        number - window.min.y,
        title_baseline,
        "номер на базовой линии",
    );

    let duration = text_baseline(&shapes, "6:46").expect("длительность первой строки не найдена");
    assert_near(
        duration - window.min.y,
        title_baseline,
        "длительность на базовой линии",
    );

    let (pos, size) = text_shape(&shapes, "Alchemy Live").expect("альбом не найден");
    let anchor = left_anchor(pos, size);
    assert_near(
        anchor.x - window.min.x,
        playlist::ROW_TITLE_X,
        "x строки 2 (альбом)",
    );
    assert_near(
        anchor.y - window.min.y,
        top + row_height / 2.0 + playlist::ROW_LINE2_CENTER_OFFSET,
        "центр строки 2",
    );

    let (pos, size) = text_shape(&shapes, "6:46").expect("длительность первой строки не найдена");
    let anchor = right_anchor(pos, size);
    let x = anchor.x - window.min.x;
    let right = playlist::WIDTH - playlist::ROW_DURATION_RIGHT_OFFSET;
    assert_near(x, right, "правый край длительности строки");
}

/// C22: подвал — значки у правого края (`x 356/384/412`, центры `y h-20`);
/// кнопок-надписей с рамкой больше нет (M5-R10).
#[test]
fn footer_is_at_spec_position() {
    let (window, shapes) = draw_playlist();
    // Кнопок-надписей не осталось: ни одной рамки цвета `border`.
    let stroke = theme::to_color32(theme::DARK.border);
    assert!(
        rects_where(&shapes, |rect| rect.stroke.color == stroke).is_empty(),
        "в подвале не должно быть рамок кнопок"
    );

    let center_y =
        playlist::HEIGHT - (playlist::FOOTER_TOP_OFFSET + playlist::FOOTER_BOTTOM_OFFSET) / 2.0;
    for (right_offset, what) in [
        (playlist::BUTTON_ADD_RIGHT_OFFSET, "значок «добавить»"),
        (playlist::BUTTON_REMOVE_RIGHT_OFFSET, "значок «удалить»"),
        (playlist::BUTTON_ALL_RIGHT_OFFSET, "значок «выделить всё»"),
    ] {
        let x = playlist::WIDTH - right_offset - playlist::BUTTON_SIZE / 2.0;
        let zone = egui::Rect::from_center_size(
            egui::Pos2::new(x, center_y),
            egui::Vec2::splat(playlist::BUTTON_SIZE),
        );
        let points = glyph_points(&shapes, zone);
        assert!(!points.is_empty(), "{what}: глиф не найден в хит-зоне");
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for point in &points {
            min_x = min_x.min(point.x);
            max_x = max_x.max(point.x);
            min_y = min_y.min(point.y);
            max_y = max_y.max(point.y);
        }
        let center = egui::Pos2::new((min_x + max_x) / 2.0, (min_y + max_y) / 2.0);
        assert_near(
            center.x - window.min.x,
            x,
            &format!("{what}: центр глифа по x"),
        );
        assert_near(
            center.y - window.min.y,
            center_y,
            &format!("{what}: центр глифа по y"),
        );
    }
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
