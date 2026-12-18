//! Модальные карточки плейлиста (D4): «Свойства» и «Очистить список?».
//!
//! Карточка 360 по центру окна, кнопки справа внизу; под ней клики списка
//! не проходят; `Esc` закрывает. Виджет сообщает действие, политику решает
//! крейт `app` (INV-5).

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use egui_kittest::Harness;
use gladplayer_library::{Playlist, TrackId, TrackState};
use gladplayer_ui::Density;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::playlist::{
    self, EmptyState, PlaylistAction, PlaylistNav, PlaylistRow, PlaylistScroll, PlaylistView,
    PropertiesView,
};

const WINDOW: egui::Vec2 = egui::Vec2::new(playlist::WIDTH, playlist::HEIGHT);

fn window_rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, WINDOW)
}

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

/// Харнесс окна плейлиста с открытой карточкой и последним действием.
fn dialog_harness(
    properties: bool,
    clear_confirm: bool,
) -> (Harness<'static>, Rc<RefCell<PlaylistAction>>) {
    let mut playlist = Playlist::new();
    let ids: Vec<TrackId> = (0..3)
        .map(|index| playlist.push(Path::new(&format!("/music/трек-{index}.mp3"))))
        .collect();
    let rows = rows(&ids);
    let title = "Private Investigations".to_owned();
    let artist = "Dire Straits".to_owned();
    let album = "Love over Gold".to_owned();
    let duration = "6:46".to_owned();
    let path = "/music/private.mp3".to_owned();
    let action = Rc::new(RefCell::new(PlaylistAction::None));
    let reported = Rc::clone(&action);
    let mut frame = 0_u32;
    let mut harness = Harness::builder().with_size(WINDOW).build(move |ctx| {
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
                    context_menu: None,
                    properties: properties.then(|| PropertiesView {
                        title: &title,
                        artist: &artist,
                        album: &album,
                        duration: &duration,
                        path: &path,
                        state: TrackState::Ok,
                    }),
                    clear_confirm,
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

fn press_escape(harness: &mut Harness<'_>) {
    harness.input_mut().events.push(egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    });
    harness.step();
}

#[test]
fn dialogs_are_centered_three_sixty_wide_with_buttons_at_bottom_right() {
    let window = window_rect();
    for (card, slots) in [
        (playlist::properties_rect(window), 1),
        (playlist::clear_confirm_rect(window), 2),
    ] {
        assert_eq!(card.width(), 360.0);
        assert_eq!(card.center(), window.center());
        for slot in 0..slots {
            let button = playlist::dialog_button_rect(card, slot);
            assert_eq!(button.bottom(), card.bottom() - playlist::DIALOG_PAD);
            assert_eq!(button.width(), playlist::DIALOG_BUTTON_W);
            assert_eq!(button.height(), playlist::DIALOG_BUTTON_H);
        }
        let rightmost = playlist::dialog_button_rect(card, 0);
        assert_eq!(rightmost.right(), card.right() - playlist::DIALOG_PAD);
    }
    let narrow = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 200.0));
    assert!(
        playlist::properties_rect(narrow).width() <= narrow.width(),
        "в узком окне карточка не шире окна"
    );
}

#[test]
fn properties_close_button_and_escape_close_the_card() {
    let (mut harness, action) = dialog_harness(true, false);
    let card = playlist::properties_rect(window_rect());
    let close = playlist::dialog_button_rect(card, 0);
    click(&mut harness, close.center());
    assert_eq!(action.borrow().clone(), PlaylistAction::CloseProperties);

    let (mut harness, action) = dialog_harness(true, false);
    press_escape(&mut harness);
    assert_eq!(action.borrow().clone(), PlaylistAction::CloseProperties);
}

#[test]
fn clear_confirm_buttons_and_escape_report_actions() {
    let (mut harness, action) = dialog_harness(false, true);
    let card = playlist::clear_confirm_rect(window_rect());
    let confirm = playlist::dialog_button_rect(card, 0);
    click(&mut harness, confirm.center());
    assert_eq!(action.borrow().clone(), PlaylistAction::ClearConfirmed);

    let (mut harness, action) = dialog_harness(false, true);
    let cancel = playlist::dialog_button_rect(card, 1);
    click(&mut harness, cancel.center());
    assert_eq!(action.borrow().clone(), PlaylistAction::ClearCancelled);

    let (mut harness, action) = dialog_harness(false, true);
    press_escape(&mut harness);
    assert_eq!(action.borrow().clone(), PlaylistAction::ClearCancelled);
}

#[test]
fn a_modal_card_blocks_clicks_on_the_list() {
    let (mut harness, action) = dialog_harness(true, false);
    // Точка в поле списка левее карточки: строка под ней должна молчать.
    click(&mut harness, egui::pos2(10.0, 100.0));
    assert_eq!(
        action.borrow().clone(),
        PlaylistAction::None,
        "клик под модальной карточкой не доходит до списка"
    );
}

#[test]
fn properties_card_shows_the_track_fields() {
    let (harness, _action) = dialog_harness(true, false);
    let texts: Vec<String> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    for expected in [
        "Свойства",
        "Название",
        "Private Investigations",
        "Dire Straits",
        "Love over Gold",
        "6:46",
        "/music/private.mp3",
        "прочитан",
    ] {
        assert!(
            texts.iter().any(|text| text == expected),
            "нет текста {expected:?} в карточке свойств: {texts:?}"
        );
    }
}
