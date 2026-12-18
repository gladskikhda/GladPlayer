//! Геометрия эквалайзера совпадает со спецификацией
//! (docs/02-ui-spec.md, §3). Расхождение — дефект макета.
//!
//! Первая группа тестов сверяет константы раскладки с таблицей координат
//! E-1…E-12. Вторая группа проверяет, что содержимое действительно нарисовано
//! в этих координатах: сдвиг всего содержимого относительно окна константы
//! не показывают — они остаются верными, а картинка уезжает на титульную
//! полосу.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use egui_kittest::Harness;
use gladplayer_ui::i18n;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::eq;
use gladplayer_ui::widgets::slider;

/// Допуск сравнения координат, px.
const EPS: f32 = 0.01;

#[test]
fn window_size_matches_spec() {
    assert_eq!(eq::WIDTH, 420.0, "ширина эквалайзера");
    assert_eq!(eq::HEIGHT, 190.0, "высота эквалайзера");
}

#[test]
fn toggles_match_spec() {
    assert_eq!(eq::ON_LEFT, 12.0, "левая граница ON");
    assert_eq!(eq::ON_RIGHT, 52.0, "правая граница ON");
    assert_eq!(eq::AUTO_LEFT, 58.0, "левая граница AUTO");
    assert_eq!(eq::AUTO_RIGHT, 110.0, "правая граница AUTO");
    assert_eq!(eq::TOGGLE_TOP, 31.0, "верхняя граница тумблеров");
    assert_eq!(eq::TOGGLE_BOTTOM, 51.0, "нижняя граница тумблеров");
}

#[test]
fn preset_and_reset_match_spec() {
    assert_eq!(eq::PRESET_LEFT, 118.0, "левая граница пресета");
    assert_eq!(eq::PRESET_RIGHT, 238.0, "правая граница пресета");
    assert_eq!(eq::PRESET_HEIGHT, 20.0, "высота пресета");
    assert_eq!(eq::RESET_X, 408.0, "правый край «СБРОС»");
    assert_eq!(eq::RESET_Y, 41.0, "центр «СБРОС»");
}

#[test]
fn scale_and_bands_match_spec() {
    assert_eq!(eq::SCALE_X, 12.0, "x шкалы дБ");
    assert_eq!(eq::GRID_TOP, 70.0, "верх дорожки");
    assert_eq!(eq::GRID_BOTTOM, 142.0, "низ дорожки");
    assert_eq!(eq::PREAMP_X, 46.0, "центр preamp");
    assert_eq!(eq::BAND_FIRST_X, 74.0, "центр первой полосы");
    assert_eq!(eq::BAND_STEP, 36.0, "шаг полос");
    assert_eq!(eq::BAND_COUNT, 10, "число полос");
    assert_eq!(eq::DIVIDER_X, 60.0, "разделитель preamp");
}

/// Полосы занимают поле окна без пустоты слева, а последняя полоса не
/// выходит за правое поле (`docs/02-ui-spec.md`, §3, E-5…E-9).
#[test]
fn bands_fill_the_window_field() {
    let last = eq::BAND_FIRST_X + (eq::BAND_COUNT - 1) as f32 * eq::BAND_STEP;
    // Ползунок полосы — 12 px: его правый край не выходит за поле окна.
    assert_eq!(last + slider::BAND_KNOB_W / 2.0, 404.0, "правый край полос");
    assert!(last + slider::BAND_KNOB_W / 2.0 <= eq::WIDTH - 12.0);
    // Слева пустоты нет: шкала дБ у левого поля, preamp рядом с ней.
    let (scale, preamp, first, divider) =
        (eq::SCALE_X, eq::PREAMP_X, eq::BAND_FIRST_X, eq::DIVIDER_X);
    assert_eq!(scale, 12.0, "шкала дБ у левого поля");
    assert!(scale < preamp, "preamp правее шкалы");
    // Preamp стоит вплотную к полосам: между ним и первой полосой — разделитель.
    assert_eq!(
        first - preamp,
        28.0,
        "расстояние от preamp до первой полосы"
    );
    assert!(
        preamp < divider && divider < first,
        "разделитель между preamp и полосами"
    );
}

#[test]
fn labels_match_spec() {
    assert_eq!(eq::FREQUENCY_Y, 152.0, "подписи частот");
    assert_eq!(eq::PREAMP_LABEL_Y, 152.0, "подпись PRE");
    assert_eq!(eq::FOOTER_X, 12.0, "x подписи футера");
    assert_eq!(eq::FOOTER_Y, 174.0, "y подписи футера");
}

/// Данные окна эквалайзера для отрисовки.
fn view(enabled: bool) -> eq::EqView<'static> {
    eq::EqView {
        enabled,
        auto: false,
        preset: "Rock",
        preamp: 0.0,
        bands: [0.0; eq::BAND_COUNT],
        presets: &[],
        preset_menu: false,
        delete_enabled: false,
        save_dialog: None,
    }
}

/// Отрисовать окно эквалайзера: прямоугольник окна и нарисованные фигуры.
///
/// Окно рисуется в харнессе размером ровно в эквалайзер (420×190), поэтому
/// `ui.max_rect()` — это и есть окно, а координаты фигур считаются от его
/// верхнего левого угла.
fn draw_eq() -> (egui::Rect, Vec<egui::Shape>) {
    draw_eq_view(true)
}

/// Отрисовать окно эквалайзера в заданном состоянии.
fn draw_eq_view(enabled: bool) -> (egui::Rect, Vec<egui::Shape>) {
    let view = view(enabled);
    let window: Arc<Mutex<Option<egui::Rect>>> = Arc::new(Mutex::new(None));
    let sink = Arc::clone(&window);
    let mut frame = 0_u32;
    let mut harness = Harness::builder()
        .with_size(egui::Vec2::new(eq::WIDTH, eq::HEIGHT))
        .build(move |ctx| {
            frame += 1;
            if frame == 1 {
                // egui применяет новую таблицу шрифтов со следующего кадра,
                // поэтому в первом кадре только регистрируем семейство
                // `system-bold` (на непривязанном семействе egui паникует)
                // и ничего не рисуем.
                let mut definitions = egui::FontDefinitions::default();
                definitions.families.insert(
                    egui::FontFamily::Name(theme::BOLD_FAMILY.into()),
                    vec!["Ubuntu-Light".to_owned()],
                );
                ctx.set_fonts(definitions);
                return;
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    *sink.lock().expect("замок не отравлен") = Some(ui.max_rect());
                    let _ = eq::draw(ui, &theme::DARK, &view);
                });
        });
    harness.run();
    let rect = window
        .lock()
        .expect("замок не отравлен")
        .expect("окно эквалайзера отрисовано");
    let shapes = harness
        .output()
        .shapes
        .iter()
        .map(|clipped| clipped.shape.clone())
        .collect();
    (rect, shapes)
}

/// Прямоугольники, залитые заданным цветом токена палитры.
fn rects_filled(shapes: &[egui::Shape], fill: egui::Color32) -> Vec<egui::Rect> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
            _ => None,
        })
        .collect()
}

/// Прямоугольники с непрозрачной заливкой — содержимое окна.
///
/// Фон панели прозрачный, поэтому в выборку он не попадает.
fn rects_opaque(shapes: &[egui::Shape]) -> Vec<egui::Rect> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Rect(rect) if rect.fill.a() > 0 => Some(rect.rect),
            _ => None,
        })
        .collect()
}

/// Текстовые фигуры с указанным содержимым.
///
/// Возвращаются левый верхний угол глифа и его размер: по ним восстанавливается
/// якорь подписи (`Align2`).
fn texts_with(shapes: &[egui::Shape], text: &str) -> Vec<(egui::Pos2, egui::Vec2)> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Text(text_shape) if text_shape.galley.text() == text => {
                Some((text_shape.pos, text_shape.galley.size()))
            }
            _ => None,
        })
        .collect()
}

/// Якорь подписи по центру (`Align2::CENTER_CENTER`).
fn center_anchor(pos: egui::Pos2, size: egui::Vec2) -> egui::Pos2 {
    pos + size / 2.0
}

/// Якорь подписи по левому краю (`Align2::LEFT_CENTER`).
fn left_anchor(pos: egui::Pos2, size: egui::Vec2) -> egui::Pos2 {
    egui::Pos2::new(pos.x, pos.y + size.y / 2.0)
}

/// E-1 OFF: preamp и полосы гаснут до 45 % непрозрачности
/// (`docs/02-ui-spec.md`, §3).
#[test]
fn disabled_eq_dims_the_bands_to_45_percent() {
    let (_, shapes) = draw_eq_view(false);

    let track = theme::to_color32_alpha(theme::DARK.divider, 0.45);
    let tracks = rects_filled(&shapes, track)
        .into_iter()
        .filter(|rect| (rect.width() - slider::BAND_WIDTH).abs() < EPS)
        .count();
    assert_eq!(tracks, eq::CONTROL_COUNT, "число приглушённых дорожек");

    let knob = theme::to_color32_alpha(theme::DARK.accent, 0.45);
    let knobs = rects_filled(&shapes, knob)
        .into_iter()
        .filter(|rect| {
            (rect.width() - slider::BAND_KNOB_W).abs() < EPS
                && (rect.height() - slider::BAND_KNOB_H).abs() < EPS
        })
        .count();
    assert_eq!(knobs, eq::CONTROL_COUNT, "число приглушённых ползунков");

    let fill = theme::to_color32_alpha(theme::DARK.accent, 0.55 * 0.45);
    let fills = rects_filled(&shapes, fill)
        .into_iter()
        .filter(|rect| (rect.width() - slider::BAND_WIDTH).abs() < EPS)
        .count();
    assert_eq!(fills, eq::CONTROL_COUNT, "число приглушённых заливок");
}

/// Карточка меню пресетов не выходит за окно и ограничена по высоте (D4).
#[test]
fn preset_menu_fits_inside_the_window() {
    let origin = egui::Pos2::new(0.0, theme::TITLE_BAR_H);
    let selector = eq::preset_rect(origin);
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(eq::WIDTH, eq::HEIGHT));

    let menu12 = eq::preset_menu_rect(origin, 12);
    assert_eq!(menu12.width(), eq::PRESET_MENU_W, "ширина карточки 200");
    assert!(
        (menu12.top() - (selector.bottom() + 4.0)).abs() < EPS,
        "карточка начинается под селектором с зазором 4"
    );
    assert!(
        menu12.bottom() <= eq::HEIGHT - 8.0 + EPS,
        "низ карточки не ниже нижнего поля окна"
    );

    let menu8 = eq::preset_menu_rect(origin, 8);
    let full8 =
        8.0 * eq::PRESET_MENU_ROW_H + eq::PRESET_MENU_SEPARATOR_H + 2.0 * eq::PRESET_MENU_ROW_H;
    assert!(
        menu8.height() < full8,
        "в окне EQ карточка ниже полной высоты содержимого"
    );
    assert!(
        window.contains_rect(menu8),
        "карточка меню не выходит за окно"
    );
}

/// Диалог «Сохранить как…» — 360 px внутри окна (D5).
#[test]
fn save_dialog_is_360_wide_and_inside_window() {
    let origin = egui::Pos2::new(0.0, theme::TITLE_BAR_H);
    let dialog = eq::save_dialog_rect(origin);
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(eq::WIDTH, eq::HEIGHT));

    assert_eq!(dialog.width(), 360.0, "ширина диалога 360");
    assert_eq!(dialog.height(), 116.0, "высота диалога 116");
    assert!(window.contains_rect(dialog), "диалог внутри окна");
}

/// Пресеты-фикстуры для меню.
static PRESETS: [eq::EqPresetItem<'static>; 2] = [
    eq::EqPresetItem {
        label: "Flat",
        selected: true,
    },
    eq::EqPresetItem {
        label: "Rock",
        selected: false,
    },
];

/// Харнесс окна эквалайзера и последнее действие виджета.
fn action_harness(
    preset_menu: bool,
    delete_enabled: bool,
    save_dialog: Option<eq::EqSaveDialog<'static>>,
) -> (Harness<'static>, Rc<RefCell<Option<eq::EqAction>>>) {
    let action = Rc::new(RefCell::new(None));
    let reported = Rc::clone(&action);
    let mut frame = 0_u32;
    let mut harness = Harness::builder()
        .with_size(egui::Vec2::new(eq::WIDTH, eq::HEIGHT))
        .build(move |ctx| {
            frame += 1;
            if frame == 1 {
                let mut definitions = egui::FontDefinitions::default();
                definitions.families.insert(
                    egui::FontFamily::Name(theme::BOLD_FAMILY.into()),
                    vec!["Ubuntu-Light".to_owned()],
                );
                ctx.set_fonts(definitions);
                return;
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    let view = eq::EqView {
                        enabled: true,
                        auto: false,
                        preset: "Flat",
                        preamp: 0.0,
                        bands: [0.0; eq::BAND_COUNT],
                        presets: &PRESETS,
                        preset_menu,
                        delete_enabled,
                        save_dialog,
                    };
                    if let Some(result) = eq::draw(ui, &theme::DARK, &view) {
                        *reported.borrow_mut() = Some(result);
                    }
                });
        });
    harness.run();
    (harness, action)
}

/// Клик указателем в точке.
fn click(harness: &mut Harness<'_>, pos: egui::Pos2) {
    harness
        .input_mut()
        .events
        .push(egui::Event::PointerMoved(pos));
    harness.input_mut().events.push(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    harness.input_mut().events.push(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::default(),
    });
    harness.step();
}

/// Клавиатурное событие отдельным кадром.
fn key(harness: &mut Harness<'_>, key: egui::Key) {
    harness.input_mut().events.push(egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    });
    harness.step();
}

/// Клик по строке меню возвращает номер пресета (D4).
#[test]
fn preset_menu_selection_returns_action() {
    let (mut harness, action) = action_harness(true, false, None);
    let origin = egui::Pos2::new(0.0, theme::TITLE_BAR_H);
    let menu = eq::preset_menu_rect(origin, PRESETS.len());
    let point = egui::pos2(menu.left() + 40.0, menu.top() + eq::PRESET_MENU_ROW_H * 1.5);

    click(&mut harness, point);

    assert_eq!(
        *action.borrow(),
        Some(eq::EqAction::SelectPreset(1)),
        "клик по второй строке выбирает пресет 1"
    );
}

/// Диалог сообщает об изменении имени, сохраняет по `Enter` и отменяется по `Esc`.
#[test]
fn dialog_returns_name_change_and_cancel() {
    let dialog = eq::EqSaveDialog {
        name: "A",
        error: None,
        save_enabled: true,
    };
    let (mut harness, action) = action_harness(false, false, Some(dialog));

    harness
        .input_mut()
        .events
        .push(egui::Event::Text("B".to_owned()));
    harness.step();
    assert!(
        matches!(&*action.borrow(), Some(eq::EqAction::DialogNameChanged(_))),
        "ввод текста сообщает новое имя: {:?}",
        *action.borrow()
    );
    *action.borrow_mut() = None;

    key(&mut harness, egui::Key::Enter);
    assert_eq!(
        *action.borrow(),
        Some(eq::EqAction::DialogSave),
        "Enter сохраняет"
    );
    *action.borrow_mut() = None;

    key(&mut harness, egui::Key::Escape);
    assert_eq!(
        *action.borrow(),
        Some(eq::EqAction::DialogCancel),
        "Esc отменяет"
    );
}

/// C22: тумблер ON должен лежать в координатах окна (`x 12…52`, `y 31…51`).
///
/// Константы раскладки такой сдвиг не показывают: они остаются верными,
/// а содержимое уезжает на 29 px выше — на титульную полосу.
#[test]
fn on_toggle_is_at_spec_position() {
    let (window, shapes) = draw_eq();
    let fill = theme::to_color32(theme::DARK.accent);
    let width = eq::ON_RIGHT - eq::ON_LEFT;
    let toggle = rects_filled(&shapes, fill)
        .into_iter()
        .find(|rect| (rect.width() - width).abs() < EPS)
        .expect("тумблер ON не найден");

    let left = toggle.left() - window.min.x;
    let right = toggle.right() - window.min.x;
    let top = toggle.top() - window.min.y;
    let bottom = toggle.bottom() - window.min.y;
    assert!(
        (left - eq::ON_LEFT).abs() < EPS,
        "левая граница тумблера ON: ожидалось {}, получено {left}",
        eq::ON_LEFT
    );
    assert!(
        (right - eq::ON_RIGHT).abs() < EPS,
        "правая граница тумблера ON: ожидалось {}, получено {right}",
        eq::ON_RIGHT
    );
    assert!(
        (top - eq::TOGGLE_TOP).abs() < EPS,
        "верх тумблера ON: ожидалось {}, получено {top}",
        eq::TOGGLE_TOP
    );
    assert!(
        (bottom - eq::TOGGLE_BOTTOM).abs() < EPS,
        "низ тумблера ON: ожидалось {}, получено {bottom}",
        eq::TOGGLE_BOTTOM
    );
}

/// C22: дорожки полос должны лежать в координатах окна (`y 70…142`).
///
/// Дорожек одиннадцать: preamp и десять полос. У каждой — заливка `divider`
/// и ширина 3 px; разделитель preamp — 1 px, поэтому в выборку не попадает.
#[test]
fn band_tracks_are_at_spec_position() {
    let (window, shapes) = draw_eq();
    let fill = theme::to_color32(theme::DARK.divider);
    let tracks: Vec<egui::Rect> = rects_filled(&shapes, fill)
        .into_iter()
        .filter(|rect| (rect.width() - slider::BAND_WIDTH).abs() < EPS)
        .collect();

    let mut expected = vec![eq::PREAMP_X];
    expected
        .extend((0..eq::BAND_COUNT).map(|index| eq::BAND_FIRST_X + index as f32 * eq::BAND_STEP));
    assert_eq!(tracks.len(), expected.len(), "число дорожек полос");

    for (index, want) in expected.iter().enumerate() {
        let track = tracks
            .iter()
            .find(|rect| (rect.center().x - window.min.x - want).abs() < EPS)
            .expect("дорожка полосы не найдена");
        let top = track.top() - window.min.y;
        let bottom = track.bottom() - window.min.y;
        assert!(
            (top - eq::GRID_TOP).abs() < EPS,
            "верх дорожки {index}: ожидалось {}, получено {top}",
            eq::GRID_TOP
        );
        assert!(
            (bottom - eq::GRID_BOTTOM).abs() < EPS,
            "низ дорожки {index}: ожидалось {}, получено {bottom}",
            eq::GRID_BOTTOM
        );
    }
}

/// C22: разделитель preamp должен лежать на `x 96`, `y 66…146` (E-9).
#[test]
fn preamp_divider_is_at_spec_position() {
    let (window, shapes) = draw_eq();
    let fill = theme::to_color32(theme::DARK.divider);
    let divider = rects_filled(&shapes, fill)
        .into_iter()
        .find(|rect| (rect.width() - 1.0).abs() < EPS)
        .expect("разделитель preamp не найден");

    let left = divider.left() - window.min.x;
    let top = divider.top() - window.min.y;
    let bottom = divider.bottom() - window.min.y;
    assert!(
        (left - eq::DIVIDER_X).abs() < EPS,
        "разделитель preamp: ожидался x {}, получен {left}",
        eq::DIVIDER_X
    );
    assert!(
        (top - 66.0).abs() < EPS,
        "верх разделителя preamp: ожидалось 66, получен {top}"
    );
    assert!(
        (bottom - 146.0).abs() < EPS,
        "низ разделителя preamp: ожидалось 146, получен {bottom}"
    );
}

/// C22: подписи частот должны лежать на `y 152` в координатах окна.
#[test]
fn frequency_labels_are_at_spec_position() {
    let (window, shapes) = draw_eq();
    for index in 0..eq::BAND_COUNT {
        let text = i18n::t(&format!("window.eq.freq.{}", index + 1));
        let found = texts_with(&shapes, &text);
        assert_eq!(
            found.len(),
            1,
            "подпись «{text}»: найдено {} фигур",
            found.len()
        );
        let (pos, size) = found[0];
        let anchor = center_anchor(pos, size);
        let x = anchor.x - window.min.x;
        let y = anchor.y - window.min.y;
        let want_x = eq::BAND_FIRST_X + index as f32 * eq::BAND_STEP;
        assert!(
            (y - eq::FREQUENCY_Y).abs() < EPS,
            "подпись «{text}»: ожидался y {}, получен {y}",
            eq::FREQUENCY_Y
        );
        assert!(
            (x - want_x).abs() < EPS,
            "подпись «{text}»: ожидался x {want_x}, получен {x}"
        );
    }
}

/// C22: подпись PRE должна лежать в точке `x 64`, `y 152`.
#[test]
fn preamp_label_is_at_spec_position() {
    let (window, shapes) = draw_eq();
    let text = i18n::t("window.eq.preamp");
    let found = texts_with(&shapes, &text);
    assert_eq!(found.len(), 1, "подпись PRE: найдено {} фигур", found.len());
    let (pos, size) = found[0];
    let anchor = center_anchor(pos, size);
    let x = anchor.x - window.min.x;
    let y = anchor.y - window.min.y;
    assert!(
        (x - eq::PREAMP_X).abs() < EPS,
        "подпись PRE: ожидался x {}, получен {x}",
        eq::PREAMP_X
    );
    assert!(
        (y - eq::PREAMP_LABEL_Y).abs() < EPS,
        "подпись PRE: ожидался y {}, получен {y}",
        eq::PREAMP_LABEL_Y
    );
}

/// C22: подпись футера должна лежать в точке `x 12`, `y 174`.
#[test]
fn footer_is_at_spec_position() {
    let (window, shapes) = draw_eq();
    let text = i18n::t("window.eq.footer");
    let found = texts_with(&shapes, &text);
    assert_eq!(found.len(), 1, "футер: найдено {} фигур", found.len());
    let (pos, size) = found[0];
    let anchor = left_anchor(pos, size);
    let x = anchor.x - window.min.x;
    let y = anchor.y - window.min.y;
    assert!(
        (x - eq::FOOTER_X).abs() < EPS,
        "футер: ожидался x {}, получен {x}",
        eq::FOOTER_X
    );
    assert!(
        (y - eq::FOOTER_Y).abs() < EPS,
        "футер: ожидался y {}, получен {y}",
        eq::FOOTER_Y
    );
}

/// C22: содержимое не должно наезжать на титульную полосу и выходить за окно.
///
/// Титульная полоса — первые 29 px окна; содержимое начинается ниже неё.
#[test]
fn content_stays_inside_window() {
    let (window, shapes) = draw_eq();
    for rect in rects_opaque(&shapes) {
        let top = rect.top() - window.min.y;
        let bottom = rect.bottom() - window.min.y;
        let left = rect.left() - window.min.x;
        let right = rect.right() - window.min.x;
        assert!(
            top >= theme::TITLE_BAR_H,
            "элемент залезает на титульную полосу: верх {top}, полоса {}",
            theme::TITLE_BAR_H
        );
        assert!(
            bottom <= eq::HEIGHT + EPS,
            "элемент выходит за низ окна: низ {bottom}, окно {}",
            eq::HEIGHT
        );
        assert!(
            left >= -EPS && right <= eq::WIDTH + EPS,
            "элемент выходит за окно по горизонтали: {left}…{right}"
        );
    }
}

/// M3-2: зоны захвата полос идут встык, координата указателя даёт значение.
#[test]
fn controls_map_pointer_to_values() {
    let origin = egui::pos2(0.0, theme::TITLE_BAR_H);
    for index in 0..eq::CONTROL_COUNT {
        let rect = eq::control_rect(origin, index);
        let center = egui::pos2(origin.x + eq::control_x(index), rect.center().y);
        assert_eq!(eq::control_at(origin, center), Some(index));
        assert!((rect.top() - eq::GRID_TOP).abs() < EPS);
        assert!((rect.bottom() - eq::GRID_BOTTOM).abs() < EPS);
        if index > 0 {
            let prev = eq::control_rect(origin, index - 1);
            assert!((rect.left() - prev.right()).abs() < EPS);
        }
    }
    let middle = (eq::GRID_TOP + eq::GRID_BOTTOM) / 2.0;
    assert!((eq::value_from_y(origin, eq::GRID_TOP) - 1.0).abs() < EPS);
    assert!(eq::value_from_y(origin, middle).abs() < EPS);
    assert!((eq::value_from_y(origin, eq::GRID_BOTTOM) + 1.0).abs() < EPS);
    let knob = eq::knob_rect(origin, 1, 0.5);
    assert!((eq::value_from_y(origin, knob.center().y) - 0.5).abs() < EPS);
}
