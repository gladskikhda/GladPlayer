//! Окно «Справка и настройки» (D3): геометрия, вкладки, горячие клавиши и действия.
//!
//! Виджет только сообщает о действии, политику применяет крейт `app`
//! (INV-5). Харнесс рисует окно 360×460.

use std::cell::RefCell;
use std::rc::Rc;

use egui_kittest::Harness;
use gladplayer_ui::i18n::{self, Language};
use gladplayer_ui::theme::{self, ThemeMode};
use gladplayer_ui::widgets::about::{self, AboutAction, AboutTab, AboutView, HOTKEYS};

const WINDOW: egui::Vec2 = egui::Vec2::new(about::WIDTH, about::HEIGHT);

fn window_rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, WINDOW)
}

fn view(tab: AboutTab) -> AboutView<'static> {
    AboutView {
        name: "GladPlayer",
        version: "0.1.0",
        tab,
        language: Language::Ru,
        theme: ThemeMode::System,
        energy_saving: false,
    }
}

/// Харнесс окна «Справка и настройки» и последнее действие виджета.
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
fn about_window_is_three_sixty_by_four_sixty_with_symmetric_controls() {
    let window = window_rect();
    assert_eq!(about::WIDTH, 360.0);
    assert_eq!(about::HEIGHT, 460.0);

    let tabs = about::tab_rects(window);
    assert!(window.contains_rect(tabs[0].1));
    assert!(window.contains_rect(tabs[1].1));
    assert_eq!(
        tabs[0].1.width(),
        tabs[1].1.width(),
        "вкладки должны быть одинаковой ширины"
    );
    assert_eq!(
        tabs[0].1.right(),
        tabs[1].1.left(),
        "вкладки должны стыковаться по центру"
    );
    assert_eq!(
        tabs[0].1.left(),
        window.right() - tabs[1].1.right(),
        "вкладки должны быть симметричны относительно окна"
    );

    let body = about::body_rect(window);
    let close = about::close_rect(window);
    assert!(window.contains_rect(close));
    assert!(body.bottom() <= close.top(), "содержимое заходит на футер");

    let list = about::hotkeys_rect(window);
    assert!(window.contains_rect(list), "таблица вне окна: {list:?}");
    assert!(list.height() > 0.0, "у таблицы нет высоты");

    let lang = about::language_rects(window);
    for (_, rect) in lang {
        assert!(
            body.contains_rect(rect),
            "кнопка языка вне области вкладок: {rect:?}"
        );
    }
    let theme_buttons = about::theme_rects(window);
    assert_eq!(theme_buttons.len(), 3);
    for (_, rect) in theme_buttons {
        assert!(
            body.contains_rect(rect),
            "кнопка темы вне области вкладок: {rect:?}"
        );
    }
    assert!(
        lang[0].1.bottom() <= theme_buttons[0].1.top(),
        "кнопки языка заходят на кнопки темы"
    );
    let energy = about::energy_rect(window);
    assert!(
        body.contains_rect(energy),
        "переключатель вне области вкладок"
    );
    assert!(
        theme_buttons[0].1.bottom() <= energy.top(),
        "кнопки темы заходят на переключатель"
    );
    assert!(
        energy.bottom() <= close.top(),
        "переключатель заходит на кнопку закрытия"
    );
}

#[test]
fn hotkeys_table_covers_all_shortcuts_from_the_spec() {
    assert_eq!(HOTKEYS.len(), 13, "в таблице §6 тринадцать строк");
    for row in HOTKEYS {
        assert!(!row.key_keys.is_empty(), "у строки нет клавиш: {row:?}");
        for language in [Language::Ru, Language::En] {
            for key_key in row.key_keys {
                for is_macos in [false, true] {
                    let resolved = about::platform_key_id(key_key, is_macos);
                    assert_ne!(
                        i18n::t_for(language, resolved),
                        resolved,
                        "нет ключа клавиши: {resolved}"
                    );
                }
            }
            assert_ne!(
                i18n::t_for(language, row.action_key),
                row.action_key,
                "нет ключа действия: {}",
                row.action_key
            );
        }
    }
    let (harness, _action) = about_harness(view(AboutTab::Hotkeys));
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
    assert!(
        !drawn
            .iter()
            .any(|text| text == &i18n::t_for(Language::Ru, "about.energy_saving")),
        "настройки не должны рисоваться на вкладке горячих клавиш"
    );
}

#[test]
fn modifier_labels_follow_the_operating_system() {
    assert_eq!(
        i18n::t_for(Language::Ru, about::platform_key_id("about.key.ctrl", true)),
        "⌘"
    );
    assert_eq!(
        i18n::t_for(
            Language::Ru,
            about::platform_key_id("about.key.shift", true)
        ),
        "⇧"
    );
    assert_eq!(
        i18n::t_for(
            Language::Ru,
            about::platform_key_id("about.key.ctrl", false)
        ),
        "Ctrl"
    );
    assert_eq!(
        i18n::t_for(
            Language::Ru,
            about::platform_key_id("about.key.shift", false)
        ),
        "Shift"
    );
    assert_eq!(
        i18n::t_for(Language::En, about::platform_key_id("about.key.o", true)),
        "O"
    );

    let (harness, _action) = about_harness(view(AboutTab::Hotkeys));
    let drawn = texts(&harness);
    if cfg!(target_os = "macos") {
        assert!(drawn.iter().any(|text| text == "⌘"));
        assert!(drawn.iter().any(|text| text == "⇧"));
        assert!(!drawn.iter().any(|text| text == "Ctrl"));
    } else {
        assert!(drawn.iter().any(|text| text == "Ctrl"));
        assert!(drawn.iter().any(|text| text == "Shift"));
    }
}

#[test]
fn clicking_inactive_tab_returns_select_tab() {
    let tabs = about::tab_rects(window_rect());

    let (mut harness, action) = about_harness(view(AboutTab::Hotkeys));
    click(&mut harness, tabs[1].1.center());
    assert_eq!(*action.borrow(), AboutAction::SelectTab(AboutTab::Settings));

    let (mut harness, action) = about_harness(view(AboutTab::Settings));
    click(&mut harness, tabs[0].1.center());
    assert_eq!(*action.borrow(), AboutAction::SelectTab(AboutTab::Hotkeys));
}

#[test]
fn language_buttons_return_the_chosen_language_on_settings_tab() {
    for (language, slot) in [(Language::Ru, 0), (Language::En, 1)] {
        let (mut harness, action) = about_harness(view(AboutTab::Settings));
        let rects = about::language_rects(window_rect());
        click(&mut harness, rects[slot].1.center());
        assert_eq!(*action.borrow(), AboutAction::SetLanguage(language));
    }
}

#[test]
fn theme_buttons_return_the_chosen_theme_on_settings_tab() {
    for (mode, slot) in [
        (ThemeMode::Light, 0),
        (ThemeMode::Dark, 1),
        (ThemeMode::System, 2),
    ] {
        let (mut harness, action) = about_harness(view(AboutTab::Settings));
        let rects = about::theme_rects(window_rect());
        click(&mut harness, rects[slot].1.center());
        assert_eq!(*action.borrow(), AboutAction::SetTheme(mode));
    }
}

#[test]
fn energy_toggle_returns_the_toggle_action_on_settings_tab() {
    let (mut harness, action) = about_harness(view(AboutTab::Settings));
    click(&mut harness, about::energy_rect(window_rect()).center());
    assert_eq!(*action.borrow(), AboutAction::ToggleEnergySaving);
}

#[test]
fn close_button_returns_close_on_both_tabs() {
    for tab in [AboutTab::Hotkeys, AboutTab::Settings] {
        let (mut harness, action) = about_harness(view(tab));
        click(&mut harness, about::close_rect(window_rect()).center());
        assert_eq!(*action.borrow(), AboutAction::Close);
    }
}

#[test]
fn about_text_is_localized_by_view_language() {
    let (mut harness, _action) = about_harness(AboutView {
        language: Language::En,
        ..view(AboutTab::Settings)
    });
    harness.run();
    let drawn = texts(&harness);
    for key in [
        "about.tab.hotkeys",
        "about.tab.settings",
        "about.theme.label",
        "about.energy_saving",
        "about.language.label",
    ] {
        let expected = i18n::t_for(Language::En, key);
        assert!(
            drawn.iter().any(|text| text == &expected),
            "нет текста: {expected}"
        );
    }
    // Кнопки темы рисуются через `draw_tracked` посимвольно.
    let joined = drawn.concat();
    for key in [
        "about.theme.light",
        "about.theme.dark",
        "about.theme.system",
    ] {
        let expected = i18n::t_for(Language::En, key);
        assert!(
            joined.contains(&expected),
            "нет подписи кнопки темы: {expected}"
        );
    }
    assert!(
        !drawn
            .iter()
            .any(|text| text == &i18n::t_for(Language::En, "about.action.space")),
        "горячие клавиши не должны рисоваться на вкладке настроек"
    );

    let (mut harness, _action) = about_harness(AboutView {
        language: Language::En,
        ..view(AboutTab::Hotkeys)
    });
    harness.run();
    let drawn = texts(&harness);
    let action = i18n::t_for(Language::En, "about.action.space");
    assert!(drawn.iter().any(|text| text == &action));
}
