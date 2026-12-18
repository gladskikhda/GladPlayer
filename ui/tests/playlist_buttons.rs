//! Кнопки подвала плейлиста (L-7): «+ ФАЙЛ/ПАПКА», «− ФАЙЛ», «ВСЕ».
//!
//! Виджет сообщает о нажатии, политику решает крейт `app` (INV-5): тест
//! проверяет, что кнопки кликабельны и что нажата именно та кнопка.
//!
//! Координаты кнопок — из модуля плейлиста (L-7): `x 12/134/202`, ширины
//! `116/62/44`, `y = h-30 … h-10`. Харнесс рисует ровно в окно, поэтому
//! координаты указателя — координаты окна.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use egui_kittest::Harness;
use gladplayer_library::{Playlist, TrackId};
use gladplayer_ui::Density;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::playlist::{
    self, EmptyState, ImportChoice, PlaylistAction, PlaylistButton, PlaylistNav, PlaylistRow,
    PlaylistScroll, PlaylistView,
};

/// Окно плейлиста в харнессе.
const WINDOW: egui::Vec2 = egui::Vec2::new(playlist::WIDTH, playlist::HEIGHT);
/// Высота окна плейлиста, px.
const HEIGHT: f32 = playlist::HEIGHT;

/// Центр кнопки подвала по её координатам (L-7).
fn button_center(x: f32, width: f32) -> egui::Pos2 {
    egui::Pos2::new(
        x + width / 2.0,
        HEIGHT - (playlist::FOOTER_TOP_OFFSET + playlist::FOOTER_BOTTOM_OFFSET) / 2.0,
    )
}

/// Центр пункта меню импорта: `0` — «Файлы…», `1` — «Папка…» (§7).
fn import_item_center(index: f32) -> egui::Pos2 {
    let button_top = HEIGHT - playlist::FOOTER_TOP_OFFSET;
    let bottom = button_top - playlist::IMPORT_MENU_GAP;
    let top = bottom - playlist::IMPORT_MENU_ITEM_H * 2.0;
    egui::Pos2::new(
        playlist::BUTTON_ADD_X + playlist::IMPORT_MENU_W / 2.0,
        top + playlist::IMPORT_MENU_ITEM_H * (index + 0.5),
    )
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

/// Харнесс окна плейлиста и действие, которое виджет сообщил.
///
/// `scanning` — идёт ли обход, `import_menu` — открыто ли меню импорта.
fn playlist_harness(
    scanning: bool,
    import_menu: bool,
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
                    nav: PlaylistNav::default(),
                    scanning,
                    import_menu,
                    context_menu: None,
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

/// Действие после клика по кнопке подвала.
fn action_on_click(x: f32, width: f32, scanning: bool) -> PlaylistAction {
    let (mut harness, action) = playlist_harness(scanning, false);
    click(&mut harness, button_center(x, width));
    action.borrow().clone()
}

/// «+ ФАЙЛ/ПАПКА»: клик по кнопке открывает меню импорта — виджет сообщает о
/// нажатии.
#[test]
fn the_add_button_is_clickable() {
    assert_eq!(
        action_on_click(playlist::BUTTON_ADD_X, playlist::BUTTON_ADD_W, false),
        PlaylistAction::Button(PlaylistButton::Add),
        "«+ ФАЙЛ/ПАПКА» — открыть меню импорта"
    );
}

/// Пункт «Файлы…» меню импорта: клик выбирает файлы (§7).
#[test]
fn the_files_item_of_the_import_menu_is_clickable() {
    let (mut harness, action) = playlist_harness(false, true);

    click(&mut harness, import_item_center(0.0));

    assert_eq!(
        action.borrow().clone(),
        PlaylistAction::Import(ImportChoice::Files),
        "«Файлы…» — выбрать файлы"
    );
}

/// Пункт «Папка…» меню импорта: клик выбирает каталог (§7).
#[test]
fn the_folder_item_of_the_import_menu_is_clickable() {
    let (mut harness, action) = playlist_harness(false, true);

    click(&mut harness, import_item_center(1.0));

    assert_eq!(
        action.borrow().clone(),
        PlaylistAction::Import(ImportChoice::Folder),
        "«Папка…» — выбрать каталог"
    );
}

/// Закрытое меню импорта не ловит клики: клик по месту пункта не выбирает ни
/// файлы, ни каталог.
#[test]
fn the_closed_import_menu_ignores_clicks() {
    let (mut harness, action) = playlist_harness(false, false);

    click(&mut harness, import_item_center(1.0));

    assert!(
        !matches!(action.borrow().clone(), PlaylistAction::Import(_)),
        "закрытое меню не должно выбирать пункт"
    );
}

/// Открытое меню импорта закрывается по `Esc` (§7).
#[test]
fn the_import_menu_closes_on_escape() {
    let (mut harness, action) = playlist_harness(false, true);

    harness.input_mut().events.push(egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    });
    harness.step();

    assert_eq!(
        action.borrow().clone(),
        PlaylistAction::MenuClosed,
        "«Esc» закрывает меню импорта"
    );
}

/// «− ФАЙЛ»: клик убирает выделенное из списка.
#[test]
fn the_remove_button_is_clickable() {
    assert_eq!(
        action_on_click(playlist::BUTTON_REMOVE_X, playlist::BUTTON_REMOVE_W, false),
        PlaylistAction::Button(PlaylistButton::Remove),
        "«− ФАЙЛ» — убрать выделенное"
    );
}

/// «ВСЕ»: клик выделяет все треки. Это не `Ctrl+A` по кнопке — то же
/// действие, но другим способом.
#[test]
fn the_all_button_is_clickable() {
    assert_eq!(
        action_on_click(playlist::BUTTON_ALL_X, playlist::BUTTON_ALL_W, false),
        PlaylistAction::Button(PlaylistButton::All),
        "«ВСЕ» — выделить всё"
    );
}

/// Во время сканирования на месте «+ ФАЙЛ/ПАПКА» стоит «Отмена» — но действие у
/// кнопки то же: приложение смотрит на состояние обхода.
#[test]
fn the_add_button_cancels_the_scan() {
    assert_eq!(
        action_on_click(playlist::BUTTON_ADD_X, playlist::BUTTON_ADD_W, true),
        PlaylistAction::Button(PlaylistButton::Add),
        "во время сканирования кнопка отменяет обход"
    );
}

/// Клик мимо кнопок подвала ничего не сообщает: список не меняется.
#[test]
fn a_click_between_the_buttons_does_nothing() {
    assert_eq!(
        action_on_click(
            playlist::BUTTON_ALL_X + playlist::BUTTON_ALL_W + 4.0,
            4.0,
            false
        ),
        PlaylistAction::None,
        "клик мимо кнопок ничего не сообщает"
    );
}
