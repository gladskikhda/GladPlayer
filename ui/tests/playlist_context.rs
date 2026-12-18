//! Контекстное меню строки плейлиста (D2): геометрия, действия, закрытие.
//!
//! Виджет только сообщает о действии, политику применяет крейт `app`
//! (INV-5). Харнесс рисует окно плейлиста 420×292.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use egui_kittest::Harness;
use gladplayer_library::{Playlist, TrackId};
use gladplayer_ui::Density;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::playlist::{
    self, ContextAction, ContextMenuView, EmptyState, PlaylistAction, PlaylistNav, PlaylistRow,
    PlaylistScroll, PlaylistView,
};

const WINDOW: egui::Vec2 = egui::Vec2::new(playlist::WIDTH, playlist::HEIGHT);

fn window_rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, WINDOW)
}

/// Строки списка: три трека.
fn rows(ids: &[TrackId]) -> Vec<PlaylistRow> {
    (1..=ids.len() as u32)
        .map(|number| PlaylistRow {
            id: ids[(number - 1) as usize],
            number,
            title: format!("Трек {number}"),
            duration: Some("3:00".to_owned()),
            state: gladplayer_library::TrackState::Ok,
            playing: false,
            selected: false,
        })
        .collect()
}

/// Харнесс окна плейлиста и последнее действие виджета.
fn context_harness(
    menu: Option<ContextMenuView>,
) -> (Harness<'static>, Rc<RefCell<PlaylistAction>>) {
    let mut playlist = Playlist::new();
    let ids: Vec<TrackId> = (0..3)
        .map(|index| playlist.push(Path::new(&format!("/music/трек-{index}.mp3"))))
        .collect();
    let rows = rows(&ids);
    let action = Rc::new(RefCell::new(PlaylistAction::None));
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
                let view = PlaylistView {
                    query: "",
                    counter: "3",
                    rows: &rows,
                    empty: EmptyState::None,
                    density: Density::Cozy,
                    footer_time: "0:00 / 3:00",
                    scroll: PlaylistScroll {
                        offset: 0.0,
                        total_rows: rows.len(),
                        first_row: 0,
                    },
                    nav: PlaylistNav::default(),
                    scanning: false,
                    import_menu: false,
                    context_menu: menu,
                    properties: None,
                    clear_confirm: false,
                };
                let result = playlist::draw(ui, &theme::DARK, &view);
                if result != PlaylistAction::None {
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

/// Все пункты доступны.
fn enabled_menu(pos: egui::Pos2) -> Option<ContextMenuView> {
    Some(ContextMenuView {
        pos,
        can_play: true,
        can_play_next: true,
        can_remove: true,
        can_clear: true,
    })
}

/// Смещение центра пункта от верха карточки: порядок D2/§7.
///
/// `Play`, `PlayNext`, разделитель, `Reveal`, `CopyPath`, разделитель,
/// `Remove`.
fn item_center_y(offset: f32) -> f32 {
    let row = playlist::CONTEXT_MENU_ITEM_H;
    let sep = playlist::CONTEXT_MENU_SEPARATOR_H;
    match offset {
        0.0 => row / 2.0,
        1.0 => row + row / 2.0,
        3.0 => 2.0 * row + sep + row / 2.0,
        4.0 => 3.0 * row + sep + row / 2.0,
        5.0 => 4.0 * row + sep + row / 2.0,
        7.0 => 5.0 * row + 2.0 * sep + row / 2.0,
        8.0 => 6.0 * row + 2.0 * sep + row / 2.0,
        _ => panic!("нет пункта с номером {offset}"),
    }
}

#[test]
fn the_card_is_two_hundred_wide_and_clamped_to_the_window() {
    let window = window_rect();
    let rect = playlist::context_menu_rect(window, egui::pos2(10.0, 10.0));
    assert_eq!(rect.width(), playlist::CONTEXT_MENU_W);
    assert_eq!(rect.width(), 200.0);
    assert_eq!(
        rect.height(),
        7.0 * playlist::CONTEXT_MENU_ITEM_H + 2.0 * playlist::CONTEXT_MENU_SEPARATOR_H
    );

    let near_bottom_right = playlist::context_menu_rect(window, egui::pos2(410.0, 290.0));
    assert_eq!(near_bottom_right.right(), window.right());
    assert_eq!(near_bottom_right.bottom(), window.bottom());
    assert!(near_bottom_right.left() >= window.left());
    assert!(near_bottom_right.top() >= window.top());

    let short = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(420.0, 100.0));
    let clamped = playlist::context_menu_rect(short, egui::pos2(10.0, 10.0));
    assert_eq!(clamped.height(), 100.0);
}

#[test]
fn clicking_each_item_reports_its_action() {
    for (index, expected) in [
        (0.0, ContextAction::Play),
        (1.0, ContextAction::PlayNext),
        (3.0, ContextAction::Reveal),
        (4.0, ContextAction::Properties),
        (5.0, ContextAction::CopyPath),
        (7.0, ContextAction::Remove),
        (8.0, ContextAction::ClearList),
    ] {
        let pos = egui::pos2(10.0, 10.0);
        let (mut harness, action) = context_harness(enabled_menu(pos));
        let card = playlist::context_menu_rect(window_rect(), pos);
        click(
            &mut harness,
            egui::pos2(
                card.left() + playlist::CONTEXT_MENU_W / 2.0,
                card.top() + item_center_y(index),
            ),
        );
        assert_eq!(
            action.borrow().clone(),
            PlaylistAction::ContextAction(expected),
            "пункт {index}"
        );
    }
}

#[test]
fn disabled_items_do_not_report_actions() {
    let pos = egui::pos2(10.0, 10.0);
    let menu = Some(ContextMenuView {
        pos,
        can_play: false,
        can_play_next: false,
        can_remove: false,
        can_clear: false,
    });
    let (mut harness, action) = context_harness(menu);
    let card = playlist::context_menu_rect(window_rect(), pos);
    for index in [0.0, 1.0, 7.0, 8.0] {
        click(
            &mut harness,
            egui::pos2(
                card.left() + playlist::CONTEXT_MENU_W / 2.0,
                card.top() + item_center_y(index),
            ),
        );
        assert_eq!(
            action.borrow().clone(),
            PlaylistAction::None,
            "пункт {index}"
        );
    }
}

#[test]
fn escape_closes_the_menu() {
    let (mut harness, action) = context_harness(enabled_menu(egui::pos2(10.0, 10.0)));
    harness.input_mut().events.push(egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    });
    harness.step();
    assert_eq!(action.borrow().clone(), PlaylistAction::ContextMenuClosed);
}

#[test]
fn clicking_outside_closes_the_menu_without_activating_a_row() {
    // Меню прижато справа, клик левее карточки попадает по строке списка.
    let pos = egui::pos2(350.0, 100.0);
    let (mut harness, action) = context_harness(enabled_menu(pos));
    click(&mut harness, egui::pos2(100.0, 100.0));
    assert_eq!(
        action.borrow().clone(),
        PlaylistAction::ContextMenuClosed,
        "клик вне карточки закрывает меню, а не кликает строку"
    );
}

#[test]
fn scrolling_outside_closes_the_menu() {
    let pos = egui::pos2(10.0, 10.0);
    let (mut harness, action) = context_harness(enabled_menu(pos));
    harness
        .input_mut()
        .events
        .push(egui::Event::PointerMoved(egui::pos2(300.0, 270.0)));
    harness.input_mut().events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 120.0),
        modifiers: egui::Modifiers::default(),
    });
    harness.step();
    assert_eq!(action.borrow().clone(), PlaylistAction::ContextMenuClosed);
}
