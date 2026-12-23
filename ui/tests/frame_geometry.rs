//! Геометрия рамки окна должна совпадать со спецификацией
//! (docs/02-ui-spec.md, §1). Расхождение — дефект макета.

use gladplayer_ui::widgets::frame;

#[test]
fn title_bar_matches_spec() {
    assert_eq!(frame::TITLE_HEIGHT, 29.0, "высота титульной полосы");
}

#[test]
fn grip_area_matches_spec() {
    assert_eq!(frame::GRIP_LEFT, 12.0, "левая граница грипа");
    assert_eq!(frame::GRIP_RIGHT, 20.0, "правая граница грипа");
    assert_eq!(frame::GRIP_TOP, 12.0, "верхняя граница грипа");
    assert_eq!(frame::GRIP_BOTTOM, 17.0, "нижняя граница грипа");
}

#[test]
fn title_offset_matches_spec() {
    assert_eq!(frame::TITLE_LEFT, 30.0, "отступ заголовка");
}

#[test]
fn window_buttons_match_spec() {
    assert_eq!(frame::MINIMIZE_RIGHT, 46.0, "отступ кнопки «свернуть»");
    assert_eq!(frame::MINIMIZE_WIDTH, 10.0, "ширина кнопки «свернуть»");
    assert_eq!(frame::MAXIMIZE_RIGHT, 27.0, "отступ кнопки «развернуть»");
    assert_eq!(frame::MAXIMIZE_WIDTH, 9.0, "ширина кнопки «развернуть»");
    assert_eq!(frame::CLOSE_RIGHT, 10.0, "отступ кнопки «закрыть»");
    assert_eq!(frame::CLOSE_WIDTH, 9.0, "ширина кнопки «закрыть»");
    assert_eq!(frame::BUTTON_HIT, 22.0, "размер хит-зоны кнопок");
}

#[test]
fn title_bar_button_hitboxes_do_not_overlap() {
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(420.0, 250.0));
    let min = frame::button_rect(window, frame::FrameButton::Minimize);
    let max = frame::button_rect(window, frame::FrameButton::Maximize);
    let close = frame::button_rect(window, frame::FrameButton::Close);

    assert!(
        min.right() <= max.left(),
        "Minimize ({:?}) перекрывает Maximize ({:?})",
        min,
        max
    );
    assert!(
        max.right() <= close.left(),
        "Maximize ({:?}) перекрывает Close ({:?})",
        max,
        close
    );
}
