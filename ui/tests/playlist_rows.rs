//! Виртуализация строк плейлиста: в кадре только видимые строки плюс запас.
//!
//! Проверка INV-10: список из 10 000 строк нельзя рисовать целиком — виджет
//! обязан ограничить число нарисованных строк диапазоном `visible_range`
//! (видимые + запас) и обрезать лишнее по клип-ректу области списка.
//! Харнесс — `build` (замыкание на `egui::Context`), как в
//! `ui/tests/player_geometry.rs`.
//!
//! Вторая группа проверок — прокрутка: диапазон строк едет за смещением, а
//! ползунок скроллбара (L-10) стоит у правого края окна.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use egui_kittest::Harness;
use gladplayer_library::{Playlist, TrackId};
use gladplayer_ui::widgets::playlist_rows::{
    self, EmptyState, FOOTER_RESERVE, PlaylistRow, PlaylistScroll, ROW_LINE1_CENTER_OFFSET,
    ROW_LINE2_CENTER_OFFSET, ROW_MARKER_RADIUS, ROW_OVERSCAN, ROWS_TOP, RowsInteraction,
    SCROLLBAR_MIN_LENGTH, SCROLLBAR_WIDTH, visible_range,
};
use gladplayer_ui::{Density, i18n, theme};

/// Окно плейлиста в харнессе: харнесс рисует ровно в окно, поэтому координаты
/// фигур считаются от его верхнего левого угла.
const WINDOW: egui::Rect =
    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(420.0, 292.0));
/// Плотность строк в тестах: плотный список.
const DENSITY: Density = Density::Dense;
/// Высота строки при плотности `Dense`, px — закреплена числом: проверка
/// против самой себя ничего не сторожит (M5-R10: строка двухстрочная).
const ROW_H: f32 = 36.0;
/// Число строк в большом списке.
const BIG: usize = 10_000;
/// Допуск сравнения координат, px.
const EPS: f32 = 0.01;
/// Высота области списка в окне 420×292: `h - 50 - 2`.
const LIST_H: f32 = WINDOW.max.y - FOOTER_RESERVE - ROWS_TOP;

/// Список из `count` строк: номер, название, длительность.
///
/// Идентификатор строки выдаёт только модель плейлиста, поэтому строки
/// получают настоящие `TrackId` из пустого списка.
fn rows(count: usize) -> Vec<PlaylistRow> {
    rows_with_ids(count).0
}

/// Строки и их идентификаторы — из одного списка.
///
/// Идентификатор выдаёт только модель плейлиста, поэтому у каждого списка
/// свои номера: сравнивать надо с тем же списком.
fn rows_with_ids(count: usize) -> (Vec<PlaylistRow>, Vec<TrackId>) {
    let mut playlist = Playlist::new();
    let ids: Vec<TrackId> = (0..count)
        .map(|index| playlist.push(Path::new(&format!("/music/трек-{index}.mp3"))))
        .collect();
    let rows = (1..=count as u32)
        .map(|number| PlaylistRow {
            id: ids[(number - 1) as usize],
            number,
            title: format!("Трек {number}"),
            album: None,
            duration: Some(format!("{}:{:02}", number % 4 + 1, number % 60)),
            state: gladplayer_library::TrackState::Ok,
            playing: false,
            selected: false,
        })
        .collect();
    (rows, ids)
}

/// Прокрутка: смещение, число строк в содержимом и индекс первой строки среза.
fn scroll(offset: f32, total_rows: usize, first_row: usize) -> PlaylistScroll {
    PlaylistScroll {
        offset,
        total_rows,
        first_row,
    }
}

/// Видимый срез списка: строки диапазона `range`.
///
/// Срез готовит приложение, а виджет ограничивает число нарисованных строк
/// диапазоном `visible_range` (INV-10).
fn visible_slice(count: usize, range: std::ops::Range<usize>) -> Vec<PlaylistRow> {
    rows(count)
        .into_iter()
        .skip(range.start)
        .take(range.len())
        .collect()
}

/// Нарисовать строки в окне плейлиста: нарисованные фигуры.
fn draw_list(
    rows: Vec<PlaylistRow>,
    empty: EmptyState,
    scroll: PlaylistScroll,
) -> Vec<egui::epaint::ClippedShape> {
    let mut frame = 0_u32;
    let mut harness = Harness::builder()
        .with_size(WINDOW.size())
        .build(move |ctx| {
            frame += 1;
            if frame == 1 {
                let mut definitions = egui::FontDefinitions::default();
                let bold = egui::FontFamily::Name(theme::BOLD_FAMILY.into());
                definitions
                    .families
                    .insert(bold, vec!["Ubuntu-Light".to_owned()]);
                ctx.set_fonts(definitions);
                return;
            }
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
                        scroll,
                    );
                });
        });
    harness.run();
    harness.output().shapes.clone()
}

/// Пустой ответ: виджет ничего не сообщил.
fn is_empty(interaction: &RowsInteraction) -> bool {
    interaction.clicked.is_none()
        && interaction.activated.is_none()
        && interaction.moved.is_none()
        && interaction.auto_scroll == 0.0
}

/// Клик по строке: что виджет сообщил о взаимодействии.
///
/// Харнесс рисует ровно в окно, поэтому координаты указателя — координаты
/// окна: строки начинаются с `ROWS_TOP` и идут по `ROW_H`.
fn interaction_on_click(
    x: f32,
    y: f32,
    modifiers: egui::Modifiers,
    double: bool,
) -> RowsInteraction {
    let rows = rows(5);
    let interaction = Rc::new(RefCell::new(RowsInteraction::default()));
    let reported = Rc::clone(&interaction);
    let mut frame = 0_u32;
    let mut harness = Harness::builder()
        .with_size(WINDOW.size())
        .build(move |ctx| {
            frame += 1;
            if frame == 1 {
                // egui применяет новую таблицу шрифтов со следующего кадра,
                // поэтому в первом кадре только регистрируем семейство
                // `system-bold` (на непривязанном семействе egui паникует).
                let mut definitions = egui::FontDefinitions::default();
                let bold = egui::FontFamily::Name(theme::BOLD_FAMILY.into());
                definitions
                    .families
                    .insert(bold, vec!["Ubuntu-Light".to_owned()]);
                ctx.set_fonts(definitions);
                return;
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    let window = ui.max_rect();
                    let result = playlist_rows::draw_rows(
                        ui,
                        &theme::DARK,
                        &rows,
                        EmptyState::None,
                        DENSITY,
                        egui::Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H),
                        window.width(),
                        window.height(),
                        scroll(0.0, 5, 0),
                    );
                    // Ответ за кадр перезаписывается: виджет сообщает только
                    // о том, что произошло в этом кадре, поэтому пустой ответ
                    // не затирает уже найденное.
                    if !is_empty(&result) {
                        *reported.borrow_mut() = result;
                    }
                });
        });
    harness.run();

    let pos = egui::Pos2::new(x, y);
    let press = egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers,
    };
    let release = egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers,
    };
    harness
        .input_mut()
        .events
        .push(egui::Event::PointerMoved(pos));
    // egui держит модификаторы в состоянии ввода: бэкенд присылает их
    // каждый кадр — так же и тест.
    harness.input_mut().modifiers = modifiers;
    harness.input_mut().events.push(press.clone());
    harness.input_mut().events.push(release.clone());
    if double {
        harness.input_mut().events.push(press);
        harness.input_mut().events.push(release);
    }
    harness.step();
    *interaction.borrow()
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

/// Прямоугольники со сплошной заливкой: рамка и её размеры.
fn filled_rects(shapes: &[egui::epaint::ClippedShape], color: egui::Color32) -> Vec<egui::Rect> {
    shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) if rect.fill == color => Some(rect.rect),
            _ => None,
        })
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
    assert_eq!(visible_range(0, ROW_H, LIST_H, 0.0), 0..0, "пустой список");
    assert_eq!(
        visible_range(3, ROW_H, LIST_H, 0.0),
        0..3,
        "короткий список"
    );
    assert_eq!(visible_range(BIG, 0.0, LIST_H, 0.0), 0..0, "нулевая высота");
    assert_eq!(visible_range(BIG, ROW_H, 0.0, 0.0), 0..0, "нулевая область");
}

/// Большой список: диапазон — видимые строки плюс запас, но не весь список.
#[test]
fn visible_range_covers_visible_rows_and_overscan() {
    let visible = (LIST_H / ROW_H).ceil() as usize;
    let range = visible_range(BIG, ROW_H, LIST_H, 0.0);
    let count = range.end - range.start;
    assert_eq!(range.start, 0, "диапазон начинается с первой строки");
    assert_eq!(count, visible + ROW_OVERSCAN, "видимые + запас");
    assert!(range.end < BIG, "диапазон не покрывает весь список");
}

/// Прокрутка: диапазон едет за смещением, размер остаётся прежним.
#[test]
fn visible_range_follows_the_scroll() {
    let visible = (LIST_H / ROW_H).ceil() as usize;
    let offset = 1234.0;
    let range = visible_range(BIG, ROW_H, LIST_H, offset);

    assert_eq!(
        range.start,
        (offset / ROW_H).floor() as usize,
        "первая строка — по смещению"
    );
    assert_eq!(
        range.end - range.start,
        visible + ROW_OVERSCAN,
        "видимые + запас"
    );
    assert!(range.end <= BIG, "диапазон не выходит за список");
}

/// Смещение за пределами содержимого: диапазон остаётся в пределах списка и
/// не показывает строк за краем.
#[test]
fn visible_range_never_leaves_the_list() {
    let beyond = visible_range(BIG, ROW_H, LIST_H, 1_000_000.0);

    assert!(beyond.end <= BIG, "диапазон за списком: {beyond:?}");
    assert!(beyond.is_empty(), "за краем содержимого строк нет");

    let negative = visible_range(BIG, ROW_H, LIST_H, -500.0);
    assert_eq!(negative.start, 0, "смещение вверх не уходит в минус");
}

/// Базовые линии нарисованных текстов: (содержимое, базовая линия).
///
/// `Glyph::pos.y` — базовая линия относительно строки галереи.
fn baselines(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, f32)> {
    shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(t) => {
                let row = t.galley.rows.first()?;
                let glyph = row.glyphs.first()?;
                Some((
                    t.galley.text().to_owned(),
                    t.pos.y + row.pos.y + glyph.pos.y,
                ))
            }
            _ => None,
        })
        .collect()
}

/// INV-10: при 10 000 строк нарисованы только видимые плюс запас.
///
/// Тест ловит вариант «рисуем все строки»: тогда номеров было бы 10 000.
/// Заодно — C22: первая строка ниже титульной полосы, её номер стоит на
/// базовой линии названия (`M5-R11`), а область строк обрезается клип-ректом
/// `y 31…242`.
#[test]
fn draws_only_visible_rows() {
    let range = visible_range(BIG, ROW_H, LIST_H, 0.0);
    let count = range.end - range.start;
    let shapes = draw_list(
        visible_slice(BIG, range.clone()),
        EmptyState::None,
        scroll(0.0, BIG, range.start),
    );
    let texts = texts(&shapes);
    let numbers = numbers(&texts);

    assert!(numbers.len() <= count, "нарисовано {} строк", numbers.len());
    assert!(numbers.len() >= count - ROW_OVERSCAN, "мало строк");
    assert!(numbers.len() < BIG / 10, "целиком: {} строк", numbers.len());
    assert_eq!(numbers.first().copied(), Some("01"), "первая строка");

    let (_, pos, size) = texts
        .iter()
        .find(|(text, _, _)| text == "Трек 1")
        .expect("строка 1 первой строки не найдена");
    let y = pos.y + size.y / 2.0;
    assert!(y >= theme::TITLE_BAR_H, "строка на титульной полосе: {y}");
    near(
        y,
        ROWS_TOP + ROW_H / 2.0 - ROW_LINE1_CENTER_OFFSET,
        "центр строки 1 первой строки",
    );

    // Номер — на базовой линии названия, а не на её центре: у моно-шрифта
    // базовая линия сидит в строке иначе (M5-R11).
    let baselines = baselines(&shapes);
    let title_baseline = baselines
        .iter()
        .find(|(text, _)| text == "Трек 1")
        .expect("базовая линии строки 1 не найдена")
        .1;
    let number_baseline = baselines
        .iter()
        .find(|(text, _)| text == "01")
        .expect("номер первой строки не найден")
        .1;
    near(
        number_baseline,
        title_baseline,
        "номер на базовой линии строки 1",
    );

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

/// Негативный контроль INV-10: виджет получает весь список из 10 000 строк
/// (без среза) и всё равно рисует только «видимые + запас».
///
/// Тест ловит вариант «виджет рисует весь переданный срез»: тогда номеров
/// было бы 10 000, а не число видимых строк. Клип-рект здесь не помогает —
/// он обрезает фигуры при отрисовке, но в список фигур они попадают все.
#[test]
fn draws_only_visible_rows_from_the_whole_list() {
    let visible = (LIST_H / ROW_H).ceil() as usize;
    let limit = visible + ROW_OVERSCAN;
    let shapes = draw_list(rows(BIG), EmptyState::None, scroll(0.0, BIG, 0));
    let texts = texts(&shapes);
    let numbers = numbers(&texts);

    assert!(
        numbers.len() <= limit,
        "нарисовано {} строк, ожидалось не больше {limit}",
        numbers.len()
    );
    assert!(
        numbers.len() < BIG / 10,
        "нарисован весь список: {} строк",
        numbers.len()
    );
    assert_eq!(numbers.first().copied(), Some("01"), "первая строка");
}

/// Прокрученный список: первая нарисованная строка — та, что под смещением,
/// и стоит она выше прежней (содержимое уехало вверх).
#[test]
fn scrolled_list_starts_from_the_scrolled_row() {
    let offset = 5.0 * ROW_H + 6.0;
    let range = visible_range(BIG, ROW_H, LIST_H, offset);
    let first_row = range.start;
    let visible = (LIST_H / ROW_H).ceil() as usize;
    let expected = format!("{:02}", first_row as u32 + 1);
    let shapes = draw_list(
        visible_slice(BIG, range.clone()),
        EmptyState::None,
        scroll(offset, BIG, first_row),
    );
    let texts = texts(&shapes);
    let numbers = numbers(&texts);

    assert_eq!(
        numbers.first().copied(),
        Some(expected.as_str()),
        "первая строка — по смещению"
    );
    assert_eq!(numbers.len(), visible + ROW_OVERSCAN, "столько же строк");

    // Номер первой видимой строки — на базовой линии её названия (M5-R11).
    let baselines = baselines(&shapes);
    let title = format!("Трек {}", first_row as u32 + 1);
    let title_baseline = baselines
        .iter()
        .find(|(text, _)| text == &title)
        .expect("базовая линия первой видимой строки не найдена")
        .1;
    let number_baseline = baselines
        .iter()
        .find(|(text, _)| text == &expected)
        .expect("номер первой видимой строки не найден")
        .1;
    near(
        number_baseline,
        title_baseline,
        "номер на базовой линии первой видимой строки",
    );
}

/// Ползунок скроллбара (L-10): ширина 3, минимальная длина 24, у правого
/// края окна; положение — по смещению.
#[test]
fn scrollbar_thumb_matches_spec() {
    let list = egui::Rect::from_min_max(
        egui::Pos2::new(0.0, ROWS_TOP),
        egui::Pos2::new(WINDOW.max.x, ROWS_TOP + LIST_H),
    );
    let content = BIG as f32 * ROW_H;

    let thumb = playlist_rows::scrollbar_thumb(list, content, 0.0).expect("ползунок есть");
    assert_eq!(thumb.width(), SCROLLBAR_WIDTH, "ширина ползунка");
    assert!(
        thumb.height() >= SCROLLBAR_MIN_LENGTH,
        "минимальная длина ползунка: {}",
        thumb.height()
    );
    near(
        thumb.top(),
        list.top(),
        "ползунок вверху при нулевом смещении",
    );
    assert!(thumb.right() <= list.right(), "ползунок у правого края");

    let middle = playlist_rows::scrollbar_thumb(list, content, (content - LIST_H) / 2.0)
        .expect("ползунок есть");
    assert!(
        middle.top() > thumb.top() && middle.bottom() < list.bottom(),
        "ползунок по середине содержимого"
    );

    let end =
        playlist_rows::scrollbar_thumb(list, content, content - LIST_H).expect("ползунок есть");
    near(end.bottom(), list.bottom(), "ползунок внизу у конца списка");
}

/// Содержимое помещается в область: ползунка нет — прокручивать нечего.
#[test]
fn scrollbar_is_hidden_when_the_list_fits() {
    let list = egui::Rect::from_min_max(
        egui::Pos2::new(0.0, ROWS_TOP),
        egui::Pos2::new(WINDOW.max.x, ROWS_TOP + LIST_H),
    );

    assert!(
        playlist_rows::scrollbar_thumb(list, LIST_H - 1.0, 0.0).is_none(),
        "ползунок не нужен"
    );
}

/// В кадре ползунок нарисован у правого края окна — шириной 3.
#[test]
fn scrollbar_is_drawn_at_the_right_edge() {
    let range = visible_range(BIG, ROW_H, LIST_H, 0.0);
    let shapes = draw_list(
        visible_slice(BIG, range.clone()),
        EmptyState::None,
        scroll(0.0, BIG, range.start),
    );
    let border = theme::to_color32(theme::DARK.border);
    let rects = filled_rects(&shapes, border);

    let thumb = rects
        .iter()
        .find(|rect| (rect.width() - SCROLLBAR_WIDTH).abs() < EPS)
        .expect("ползунок не найден");
    assert!(
        thumb.right() > WINDOW.max.x - SCROLLBAR_WIDTH * 2.0,
        "ползунок у правого края: {:?}",
        thumb.right()
    );
    assert!(thumb.height() >= SCROLLBAR_MIN_LENGTH, "длина ползунка");
}

/// Пустое состояние: две подписи по центру области списка (§4.2).
#[test]
fn empty_state_is_centered() {
    let shapes = draw_list(Vec::new(), EmptyState::Empty, scroll(0.0, 0, 0));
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

/// Фильтр без результатов: одна строка «Ничего не найдено», подсказки про
/// перетаскивание нет (`docs/02-ui-spec.md` §4.2).
///
/// Тест ловит смешение состояний: если бы виджет рисовал пустое состояние
/// плейлиста, подпись была бы другой, а подсказка про файлы — лишней.
#[test]
fn a_filter_without_results_shows_only_the_notice() {
    let shapes = draw_list(Vec::new(), EmptyState::NoResults, scroll(0.0, 0, 0));
    let texts = texts(&shapes);
    let notice = i18n::t("window.playlist.no_results");
    let empty = i18n::t("window.playlist.empty");
    let hint = i18n::t("window.playlist.empty_hint");

    let found: Vec<_> = texts
        .iter()
        .filter(|(text, _, _)| *text == notice)
        .collect();
    assert_eq!(found.len(), 1, "одна строка «ничего не найдено»");
    assert!(
        texts.iter().all(|(text, _, _)| *text != hint),
        "подсказка про перетаскивание лишняя"
    );
    assert!(
        texts.iter().all(|(text, _, _)| *text != empty),
        "список не пуст: подпись «плейлист пуст» лишняя"
    );
    assert!(numbers(&texts).is_empty(), "строк списка нет");

    let (_, pos, size) = found[0];
    let center_y = pos.y + size.y / 2.0;
    let want = (ROWS_TOP + WINDOW.max.y - FOOTER_RESERVE) / 2.0;
    near(center_y, want, "центр подписи");
}

/// Цвет строки «Ничего не найдено» — `textMuted` (§4.2, INV-1).
#[test]
fn the_notice_is_muted() {
    let shapes = draw_list(Vec::new(), EmptyState::NoResults, scroll(0.0, 0, 0));
    let notice = i18n::t("window.playlist.no_results");

    let color = shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text() == notice => Some(text.fallback_color),
            _ => None,
        })
        .expect("подпись не найдена");

    assert_eq!(
        color,
        theme::to_color32(theme::DARK.text_muted),
        "цвет подписи"
    );
}

#[test]
fn playing_marker_radius_matches_spec() {
    // Радиус метки играющего трека — из эталона `design/make_mockup.py`.
    assert_eq!(ROW_MARKER_RADIUS, 1, "радиус метки играющего трека");
}

/// Клик по строке: виджет сообщает, какая строка и с какими клавишами.
#[test]
fn a_click_reports_the_row_and_the_keys() {
    let (_, ids) = rows_with_ids(5);
    // Строка 0: с `ROWS_TOP` (31) по 67 при плотном списке.
    let interaction = interaction_on_click(100.0, 50.0, egui::Modifiers::default(), false);

    let click = interaction.clicked.expect("клик по строке");
    assert_eq!(click.index, 0, "кликнута первая строка");
    assert_eq!(click.id, ids[0], "сообщён идентификатор строки");
    assert!(!click.modifiers.shift, "модификаторов нет");
}

/// Клик по второй строке: номер строки — в видимом срезе.
#[test]
fn a_click_reports_the_row_under_the_pointer() {
    let (_, ids) = rows_with_ids(5);
    // Строка 1: с 67 по 103 при плотном списке.
    let interaction = interaction_on_click(100.0, 80.0, egui::Modifiers::default(), false);

    let click = interaction.clicked.expect("клик по строке");
    assert_eq!(click.index, 1, "кликнута вторая строка");
    assert_eq!(click.id, ids[1], "сообщён идентификатор второй строки");
}

/// `Shift+клик`: клавиши-модификаторы доезжают до приложения.
#[test]
fn a_click_reports_the_modifiers() {
    let modifiers = egui::Modifiers {
        shift: true,
        ..egui::Modifiers::default()
    };

    let interaction = interaction_on_click(100.0, 50.0, modifiers, false);

    let click = interaction.clicked.expect("клик по строке");
    assert!(click.modifiers.shift, "сообщён `Shift`");
}

/// Двойной клик: виджет сообщает, что трек надо играть.
#[test]
fn a_double_click_reports_the_track() {
    let (_, ids) = rows_with_ids(5);
    let interaction = interaction_on_click(100.0, 50.0, egui::Modifiers::default(), true);

    assert_eq!(
        interaction.activated,
        Some(ids[0]),
        "двойной клик — играть трек"
    );
}

/// Двойной клик сразу после одиночного: egui считает последний клик тройным,
/// но трек всё равно должен играть.
#[test]
fn a_double_click_after_a_single_click_activates_the_track() {
    let (_, ids) = rows_with_ids(5);
    let rows = rows(5);
    let reported = Rc::new(RefCell::new(RowsInteraction::default()));
    let sink = Rc::clone(&reported);
    let mut frame = 0_u32;
    let mut harness = Harness::builder()
        .with_size(WINDOW.size())
        .build(move |ctx| {
            frame += 1;
            if frame == 1 {
                let mut definitions = egui::FontDefinitions::default();
                let bold = egui::FontFamily::Name(theme::BOLD_FAMILY.into());
                definitions
                    .families
                    .insert(bold, vec!["Ubuntu-Light".to_owned()]);
                ctx.set_fonts(definitions);
                return;
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    let window = ui.max_rect();
                    let result = playlist_rows::draw_rows(
                        ui,
                        &theme::DARK,
                        &rows,
                        EmptyState::None,
                        DENSITY,
                        egui::Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H),
                        window.width(),
                        window.height(),
                        scroll(0.0, 5, 0),
                    );
                    if !is_empty(&result) {
                        *sink.borrow_mut() = result;
                    }
                });
        });
    harness.run();

    let pos = egui::Pos2::new(100.0, 50.0);
    // Одиночный клик в 0.0, затем двойной в 0.35 и 0.50: последний клик
    // egui считает тройным (прошло меньше 0.6 с с первого клика).
    for time in [0.0_f64, 0.35, 0.5] {
        harness.input_mut().time = Some(time);
        harness
            .input_mut()
            .events
            .push(egui::Event::PointerMoved(pos));
        for pressed in [true, false] {
            harness.input_mut().events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            });
        }
        *reported.borrow_mut() = RowsInteraction::default();
        harness.step();
    }

    assert_eq!(
        reported.borrow().activated,
        Some(ids[0]),
        "тройной клик после одиночного — тоже играть трек"
    );
}

/// Строка с заданным состоянием файла (D7).
fn row_with_state(state: gladplayer_library::TrackState, duration: Option<String>) -> PlaylistRow {
    let mut playlist = Playlist::new();
    let id = playlist.push(Path::new("/music/one.mp3"));
    PlaylistRow {
        id,
        number: 1,
        title: "Трек".to_owned(),
        album: None,
        duration,
        state,
        playing: false,
        selected: false,
    }
}

/// Найти цвет текста с заданным содержимым.
fn text_color(shapes: &[egui::epaint::ClippedShape], wanted: &str) -> Option<egui::Color32> {
    shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Text(text) if text.galley.text() == wanted => Some(text.fallback_color),
        _ => None,
    })
}

/// Нет файла и неподдерживаемый формат — разные подписи, оба цвета
/// `accentAttention`; название приглушено `textMuted` (D7).
#[test]
fn missing_and_unsupported_rows_show_distinct_notices() {
    let missing = row_with_state(gladplayer_library::TrackState::Missing, None);
    let shapes = draw_list(vec![missing], EmptyState::None, scroll(0.0, 1, 0));
    let notice = i18n::t("window.playlist.missing");
    assert_eq!(
        text_color(&shapes, &notice),
        Some(theme::to_color32(theme::DARK.accent_attention)),
        "подпись «нет файла» цветом accentAttention"
    );
    assert_eq!(
        text_color(&shapes, "Трек"),
        Some(theme::to_color32(theme::DARK.text_muted)),
        "название недоступного трека приглушено"
    );
    assert!(
        text_color(&shapes, &i18n::t("window.playlist.unsupported")).is_none(),
        "у Missing не должно быть подписи Unsupported"
    );

    let unsupported = row_with_state(gladplayer_library::TrackState::Unsupported, None);
    let shapes = draw_list(vec![unsupported], EmptyState::None, scroll(0.0, 1, 0));
    let notice = i18n::t("window.playlist.unsupported");
    assert_eq!(
        text_color(&shapes, &notice),
        Some(theme::to_color32(theme::DARK.accent_attention)),
        "подпись «не поддерживается» цветом accentAttention"
    );
    assert_eq!(
        text_color(&shapes, "Трек"),
        Some(theme::to_color32(theme::DARK.text_muted)),
        "название неподдерживаемого трека приглушено"
    );
    assert!(
        text_color(&shapes, &i18n::t("window.playlist.missing")).is_none(),
        "у Unsupported не должно быть подписи Missing"
    );
}

/// Непрочитанный тег: вместо времени — прочерк, а не подпись ошибки (D7).
#[test]
fn unknown_row_shows_a_dash() {
    let dash = i18n::t("window.player.placeholder_dash");
    let row = row_with_state(gladplayer_library::TrackState::Unknown, Some(dash.clone()));
    let shapes = draw_list(vec![row], EmptyState::None, scroll(0.0, 1, 0));

    assert_eq!(
        text_color(&shapes, &dash),
        Some(theme::to_color32(theme::DARK.text_muted)),
        "прочерк у непрочитанного трека"
    );
    assert!(text_color(&shapes, &i18n::t("window.playlist.missing")).is_none());
    assert!(text_color(&shapes, &i18n::t("window.playlist.unsupported")).is_none());
}

/// Двухстрочная строка (§4.1, M5-R10): альбом — на строке 2, центр блока
/// «строка 1 + строка 2» симметричен относительно высоты строки.
#[test]
fn the_album_is_drawn_on_the_second_line() {
    let mut list = rows(1);
    list[0].album = Some("Альбом".to_owned());
    let shapes = draw_list(list, EmptyState::None, scroll(0.0, 1, 0));
    let texts = texts(&shapes);

    let (_, title_pos, title_size) = texts
        .iter()
        .find(|(text, _, _)| text == "Трек 1")
        .expect("строка 1 не найдена");
    near(
        title_pos.y + title_size.y / 2.0,
        ROWS_TOP + ROW_H / 2.0 - ROW_LINE1_CENTER_OFFSET,
        "центр строки 1",
    );

    let (_, album_pos, album_size) = texts
        .iter()
        .find(|(text, _, _)| text == "Альбом")
        .expect("альбом не найден");
    near(
        album_pos.y + album_size.y / 2.0,
        ROWS_TOP + ROW_H / 2.0 + ROW_LINE2_CENTER_OFFSET,
        "центр строки 2",
    );
}

/// Альбом приглушён `textMuted` (§4.1): это второстепенная строка.
#[test]
fn the_album_is_muted() {
    let mut list = rows(1);
    list[0].album = Some("Альбом".to_owned());
    let shapes = draw_list(list, EmptyState::None, scroll(0.0, 1, 0));

    assert_eq!(
        text_color(&shapes, "Альбом"),
        Some(theme::to_color32(theme::DARK.text_muted)),
        "альбом цветом textMuted"
    );
}

/// Пустой альбом не рисуется (§4.1): в кадре только номер, строка 1 и
/// длительность, высота строки не меняется.
#[test]
fn an_empty_album_is_not_drawn() {
    let shapes = draw_list(rows(1), EmptyState::None, scroll(0.0, 1, 0));
    let texts = texts(&shapes);

    assert_eq!(texts.len(), 3, "номер, строка 1 и длительность");
    assert!(
        texts.iter().all(|(text, _, _)| text != "Альбом"),
        "пустого альбома в кадре быть не должно"
    );
}

/// Играющая строка выделяется полужирным шрифтом только на строке 1
/// («Исполнитель — Название»); номер, длительность и альбом остаются обычными.
#[test]
fn playing_row_title_uses_bold_font_only() {
    let mut list = rows(2);
    list[0].playing = true;
    list[0].album = Some("Альбом".to_owned());
    let shapes = draw_list(list, EmptyState::None, scroll(0.0, 2, 0));

    let font_of = |needle: &str| {
        shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text() == needle => {
                Some(text.galley.job.sections[0].format.font_id.family.clone())
            }
            _ => None,
        })
    };

    assert_eq!(font_of("Трек 1"), Some(theme::bold_family()));
    assert_eq!(font_of("Трек 2"), Some(egui::FontFamily::Proportional));
    assert_eq!(font_of("01"), Some(egui::FontFamily::Monospace));
    assert_eq!(font_of("2:01"), Some(egui::FontFamily::Monospace));
    assert_eq!(font_of("Альбом"), Some(egui::FontFamily::Proportional));
}
