//! Окно «О программе» (D3): геометрия, горячие клавиши и действия.
//!
//! Виджет только сообщает о действии, политику применяет крейт `app`
//! (INV-5). Харнесс рисует окно 360×460.

use std::cell::RefCell;
use std::rc::Rc;

use egui_kittest::Harness;
use gladplayer_ui::i18n::{self, Language};
use gladplayer_ui::theme;
use gladplayer_ui::widgets::about::{self, AboutAction, AboutView, HOTKEYS};

const WINDOW: egui::Vec2 = egui::Vec2::new(about::WIDTH, about::HEIGHT);

fn window_rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, WINDOW)
}

fn view() -> AboutView<'static> {
    AboutView {
        name: "GladPlayer",
        version: "0.1.0",
        language: Language::Ru,
        energy_saving: false,
    }
}

/// Харнесс окна «О программе» и последнее действие виджета.
fn about_harness(initial: AboutView<'static>) -> (Harness<'static>, Rc<RefCell<AboutAction>>) {
    let action = Rc::new(RefCell::new(AboutAction::None));
    let reported = Rc::clone(&action);
    let mut frame = 0_u32;
    let mut harness = Harness::builder().with_size(WINDOW).build(move |ctx| {
        frame += 1;
        if frame == 1 {
            // Шрифты применяются со следующего кадра.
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
                let result = about::draw(ui, &theme::DARK, &initial);
                if result != AboutAction::None {
                    *reported.borrow_mut() = result;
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
    for pressed in [true, false] {
        harness.input_mut().events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    harness.step();
}

/// Тексты, нарисованные окном.
fn texts(harness: &Harness<'_>) -> Vec<String> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

#[test]
fn about_window_is_three_sixty_by_four_sixty_with_controls_inside() {
    let window = window_rect();
    assert_eq!(about::WIDTH, 360.0);
    assert_eq!(about::HEIGHT, 460.0);
    assert!(window.contains_rect(about::close_rect(window)));
    assert!(window.contains_rect(about::energy_rect(window)));
    for (_, rect) in about::language_rects(window) {
        assert!(
            window.contains_rect(rect),
            "кнопка языка вне окна: {rect:?}"
        );
    }
    let list = about::hotkeys_rect(window);
    assert!(window.contains_rect(list), "таблица вне окна: {list:?}");
    assert!(list.height() > 0.0, "у таблицы нет высоты");
    // Кнопки управления не перекрывают таблицу и друг друга.
    let energy = about::energy_rect(window);
    let close = about::close_rect(window);
    assert!(
        list.bottom() <= energy.top(),
        "таблица заходит на переключатель"
    );
    assert!(
        energy.bottom() <= close.top(),
        "переключатель заходит на кнопку"
    );
}

#[test]
fn hotkeys_table_covers_all_shortcuts_from_the_spec() {
    assert_eq!(HOTKEYS.len(), 13, "в таблице §6 тринадцать строк");
    for row in HOTKEYS {
        for language in [Language::Ru, Language::En] {
            assert_ne!(
                i18n::t_for(language, row.keys_key),
                row.keys_key,
                "нет ключа клавиши: {}",
                row.keys_key
            );
            assert_ne!(
                i18n::t_for(language, row.action_key),
                row.action_key,
                "нет ключа действия: {}",
                row.action_key
            );
        }
    }
    let (harness, _action) = about_harness(view());
    let drawn = texts(&harness);
    for row in HOTKEYS {
        let action = i18n::t_for(Language::Ru, row.action_key);
        assert!(
            drawn.iter().any(|text| text == &action),
            "строка таблицы не нарисована: {action}"
        );
    }
    assert!(drawn.iter().any(|text| text == "GladPlayer"));
    let version = i18n::t_with_for(Language::Ru, "about.version", &[("version", "0.1.0")]);
    assert!(
        drawn.iter().any(|text| text == &version),
        "строка версии не нарисована: {version}"
    );
}

#[test]
fn language_buttons_return_the_chosen_language() {
    for (language, slot) in [(Language::Ru, 0), (Language::En, 1)] {
        let (mut harness, action) = about_harness(view());
        let rects = about::language_rects(window_rect());
        click(&mut harness, rects[slot].1.center());
        assert_eq!(*action.borrow(), AboutAction::SetLanguage(language));
    }
}

#[test]
fn energy_toggle_returns_the_toggle_action() {
    let (mut harness, action) = about_harness(view());
    click(&mut harness, about::energy_rect(window_rect()).center());
    assert_eq!(*action.borrow(), AboutAction::ToggleEnergySaving);
}

#[test]
fn close_button_returns_close() {
    let (mut harness, action) = about_harness(view());
    click(&mut harness, about::close_rect(window_rect()).center());
    assert_eq!(*action.borrow(), AboutAction::Close);
}

#[test]
fn about_text_is_localized_by_view_language() {
    let (mut harness, _action) = about_harness(AboutView {
        language: Language::En,
        ..view()
    });
    harness.run();
    let drawn = texts(&harness);
    for key in ["about.energy_saving", "about.language.label"] {
        let expected = i18n::t_for(Language::En, key);
        assert!(
            drawn.iter().any(|text| text == &expected),
            "нет текста: {expected}"
        );
    }
    let action = i18n::t_for(Language::En, "about.action.space");
    assert!(drawn.iter().any(|text| text == &action));
}
