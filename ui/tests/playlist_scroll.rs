//! Прокрутка списка плейлиста: колесо над списком — это действие, а не
//! изменение состояния виджета (INV-5).
//!
//! Виджет только сообщает о прокрутке (`PlaylistAction::Scrolled`), решение
//! принимает крейт `app`: тест проверяет именно сообщение. Знак дельты —
//! как в egui: положительная `y` двигает содержимое вниз.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use egui_kittest::Harness;
use gladplayer_library::{Playlist, TrackId};
use gladplayer_ui::Density;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::playlist::{
    self, EmptyState, PlaylistAction, PlaylistNav, PlaylistRow, PlaylistScroll, PlaylistView,
};

/// Окно плейлиста в харнессе.
const WINDOW: egui::Vec2 = egui::Vec2::new(420.0, 292.0);
/// Указатель над областью списка.
const OVER_LIST: egui::Pos2 = egui::Pos2::new(210.0, 150.0);
/// Указатель над подвалом окна: там список не прокручивается.
const OVER_FOOTER: egui::Pos2 = egui::Pos2::new(210.0, 272.0);
/// Дельта колеса вниз, px.
const WHEEL_DOWN: f32 = -6.0;

/// Строки списка: три трека.
///
/// Идентификатор строки выдаёт только модель плейлиста, поэтому строки
/// получают настоящие `TrackId` из пустого списка.
fn rows() -> Vec<PlaylistRow> {
    let mut playlist = Playlist::new();
    let ids: Vec<TrackId> = (0..3)
        .map(|index| playlist.push(Path::new(&format!("/music/трек-{index}.mp3"))))
        .collect();
    (1..=3)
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

/// Действие, которое виджет сообщил при щелчке колеса в точке `pointer`.
///
/// Харнесс рисует ровно в окно, поэтому координаты указателя — координаты
/// окна.
fn action_on_wheel(pointer: egui::Pos2) -> PlaylistAction {
    let rows = rows();
    let mut frame = 0_u32;
    // Действие живёт за общей ячейкой: замыкание забирает её внутрь себя.
    let action = Rc::new(RefCell::new(PlaylistAction::None));
    let reported = Rc::clone(&action);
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
                    counter: "3 трека · 9:00",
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
                    properties: None,
                    clear_confirm: false,
                };
                *reported.borrow_mut() = playlist::draw(ui, &theme::DARK, &view);
            });
    });
    // Кадры без ввода: регистрация шрифтов и первая отрисовка.
    harness.run();
    harness
        .input_mut()
        .events
        .push(egui::Event::PointerMoved(pointer));
    harness.input_mut().events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::Vec2::new(0.0, WHEEL_DOWN),
        modifiers: egui::Modifiers::default(),
    });
    harness.step();
    action.borrow().clone()
}

/// Колесо над списком: виджет сообщает о прокрутке.
#[test]
fn the_wheel_over_the_list_reports_a_scroll() {
    assert_eq!(
        action_on_wheel(OVER_LIST),
        PlaylistAction::Scrolled { delta: WHEEL_DOWN },
        "колесо над списком — это действие прокрутки"
    );
}

/// Колесо не над списком (подвал окна): прокрутки нет.
#[test]
fn the_wheel_outside_the_list_reports_nothing() {
    assert_eq!(
        action_on_wheel(OVER_FOOTER),
        PlaylistAction::None,
        "под списком список не прокручивается"
    );
}
