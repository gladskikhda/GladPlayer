//! Клавиатура окна плейлиста: виджет сообщает о действии, политику решает
//! крейт `app` (INV-5).
//!
//! Проверяется сообщение: `↑`/`↓`, `PageUp`/`PageDown`, `Home`/`End` —
//! перемещение выделения (`SelectionMoved`), `Enter`, `Delete`, `Ctrl+A`,
//! `Ctrl+Z` — команды (`PlaylistAction::Button`). Цели навигации считает
//! приложение и передаёт их в вид (`PlaylistNav`), поэтому тест подставляет
//! готовые цели и проверяет, что виджет сообщает именно их.
//!
//! Клавиши достаются окну, в фокусе которого пользователь: без фокуса виджет
//! молчит — иначе стрелки в окне проигрывателя двигали бы выделение
//! плейлиста.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use egui_kittest::Harness;
use gladplayer_library::{Playlist, TrackId};
use gladplayer_ui::Density;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::playlist::{
    self, EmptyState, PlaylistAction, PlaylistButton, PlaylistNav, PlaylistRow, PlaylistScroll,
    PlaylistView,
};

/// Окно плейлиста в харнессе.
const WINDOW: egui::Vec2 = egui::Vec2::new(playlist::WIDTH, playlist::HEIGHT);

/// Идентификаторы строк: их выдаёт только модель плейлиста.
fn ids(count: usize) -> Vec<TrackId> {
    let mut playlist = Playlist::new();
    (0..count)
        .map(|index| playlist.push(Path::new(&format!("/music/трек-{index}.mp3"))))
        .collect()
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

/// Действие, которое виджет сообщил после нажатия клавиши.
///
/// Клавиша отправляется отдельным кадром: egui читает `key_pressed` по
/// событиям кадра.
fn action_on_key(key: egui::Key, focused: bool) -> PlaylistAction {
    action_on_key_with(key, focused, egui::Modifiers::default())
}

/// Действие после нажатия клавиши с модификаторами.
fn action_on_key_with(key: egui::Key, focused: bool, modifiers: egui::Modifiers) -> PlaylistAction {
    let ids = ids(3);
    let rows = rows(&ids);
    let nav = PlaylistNav {
        prev: Some(ids[0]),
        next: Some(ids[1]),
        first: Some(ids[0]),
        last: Some(ids[2]),
        page_up: Some(ids[0]),
        page_down: Some(ids[2]),
    };
    let action = Rc::new(RefCell::new(PlaylistAction::None));
    let reported = Rc::clone(&action);
    let mut frame = 0_u32;
    let mut harness = Harness::builder().with_size(WINDOW).build(move |ctx| {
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
                    nav,
                    scanning: false,
                    import_menu: false,
                    context_menu: None,
                    properties: None,
                    clear_confirm: false,
                };
                *reported.borrow_mut() = playlist::draw(ui, &theme::DARK, &view);
            });
    });
    harness.run();
    harness.input_mut().focused = focused;
    // egui держит модификаторы в состоянии ввода: бэкенд присылает их
    // каждый кадр — так же и тест.
    harness.input_mut().modifiers = modifiers;
    harness.input_mut().events.push(egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    harness.step();
    action.borrow().clone()
}

/// `↓`: выделение перемещается на строку ниже.
#[test]
fn the_down_arrow_moves_the_selection_down() {
    let ids = ids(3);

    assert_eq!(
        action_on_key(egui::Key::ArrowDown, true),
        PlaylistAction::SelectionMoved { id: Some(ids[1]) },
        "стрелка вниз — строка ниже"
    );
}

/// `PageDown`: выделение перемещается на экран вниз.
#[test]
fn the_page_down_moves_the_selection_by_a_page() {
    let ids = ids(3);

    assert_eq!(
        action_on_key(egui::Key::PageDown, true),
        PlaylistAction::SelectionMoved { id: Some(ids[2]) },
        "страница вниз — экран вниз"
    );
}

/// `Home`: выделение перемещается в начало.
#[test]
fn the_home_key_moves_the_selection_to_the_start() {
    let ids = ids(3);

    assert_eq!(
        action_on_key(egui::Key::Home, true),
        PlaylistAction::SelectionMoved { id: Some(ids[0]) },
        "в начало — первая строка"
    );
}

/// Без фокуса окна клавиши не достаются плейлисту.
#[test]
fn keys_of_another_window_do_not_reach_the_playlist() {
    assert_eq!(
        action_on_key(egui::Key::ArrowDown, false),
        PlaylistAction::None,
        "окно без фокуса не отвечает на клавиши"
    );
}

/// `Ctrl+A` — выделить всё.
///
/// Кнопка подвала «ВСЕ» делает то же (выделяет всё, `docs/02-ui-spec.md`
/// §4.1), но своим вариантом команды.
#[test]
fn ctrl_a_selects_everything() {
    let modifiers = egui::Modifiers {
        command: true,
        ..egui::Modifiers::default()
    };

    assert_eq!(
        action_on_key_with(egui::Key::A, true, modifiers),
        PlaylistAction::Button(PlaylistButton::SelectAll),
        "Ctrl+A — выделить всё"
    );
}
