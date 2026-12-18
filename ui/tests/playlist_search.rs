//! Поле поиска плейлиста: настоящий ввод egui и очистка по `Esc`.
//!
//! Виджет только сообщает о действии (`PlaylistAction::SearchChanged`),
//! политику решает крейт `app` (INV-5) — тест проверяет именно сообщение.
//!
//! Поле рисуется как настоящий ввод: текст, который напечатали, попадает в
//! поле, а `Esc` очищает его (`docs/05-playlist.md` §5, спека вехи §6).

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use egui_kittest::Harness;
use gladplayer_library::{Playlist, TrackId};
use gladplayer_ui::Density;
use gladplayer_ui::i18n;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::playlist::{
    self, EmptyState, PlaylistAction, PlaylistNav, PlaylistRow, PlaylistScroll, PlaylistView,
};

/// Окно плейлиста в харнессе.
const WINDOW: egui::Vec2 = egui::Vec2::new(playlist::WIDTH, playlist::HEIGHT);
/// Точка внутри текста поля поиска (L-1): текст начинается с `x 36`.
const IN_FIELD: egui::Pos2 = egui::Pos2::new(100.0, 49.0);
/// Допуск сравнения координат, px.
const EPS: f32 = 0.01;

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

/// Харнесс с окном плейлиста и ячейка с последним действием виджета.
///
/// Действие живёт за общей ячейкой: замыкание забирает её внутрь себя.
fn playlist_harness(query: &str) -> (Harness<'static>, Rc<RefCell<PlaylistAction>>) {
    let query = query.to_owned();
    let action = Rc::new(RefCell::new(PlaylistAction::None));
    let reported = Rc::clone(&action);
    let mut frame = 0_u32;
    let harness = Harness::builder().with_size(WINDOW).build(move |ctx| {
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
                let rows = rows();
                let view = PlaylistView {
                    query: &query,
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
                    properties: None,
                    clear_confirm: false,
                };
                *reported.borrow_mut() = playlist::draw(ui, &theme::DARK, &view);
            });
    });
    (harness, action)
}

/// Действие, которое виджет сообщил после событий.
///
/// Харнесс рисует ровно в окно, поэтому координаты указателя — координаты
/// окна.
fn action_after(events: &[egui::Event]) -> PlaylistAction {
    let (mut harness, action) = playlist_harness("");
    // Кадры без ввода: регистрация шрифтов и первая отрисовка.
    harness.run();
    for event in events {
        harness.input_mut().events.push(event.clone());
        harness.step();
    }
    action.borrow().clone()
}

/// Щелчок по полю поиска: поле получает фокус.
fn click_field() -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(IN_FIELD),
        egui::Event::PointerButton {
            pos: IN_FIELD,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        },
        egui::Event::PointerButton {
            pos: IN_FIELD,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        },
    ]
}

/// Нажатие клавиши.
fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    }
}

/// Текст, набранный в поле.
fn typed(text: &str) -> egui::Event {
    egui::Event::Text(text.to_owned())
}

/// Без ввода виджет ничего не сообщает.
#[test]
fn without_input_nothing_is_reported() {
    assert_eq!(action_after(&[]), PlaylistAction::None);
}

/// Набранный текст — это изменение запроса.
#[test]
fn typing_in_the_field_reports_a_search_change() {
    let mut events = click_field();
    events.push(typed("ваймар"));

    assert_eq!(
        action_after(&events),
        PlaylistAction::SearchChanged {
            text: "ваймар".to_owned()
        },
        "набранный текст — это изменение запроса"
    );
}

/// `Esc` очищает поле: список возвращается целиком.
#[test]
fn escape_clears_the_field() {
    let mut events = click_field();
    events.push(key(egui::Key::Escape));
    let action = action_after(&events);

    assert_eq!(
        action,
        PlaylistAction::SearchChanged {
            text: String::new()
        },
        "`Esc` очищает поле: получено {action:?}"
    );
}

/// `Esc` без фокуса в поле ничего не делает: чистить нечего.
#[test]
fn escape_outside_the_field_reports_nothing() {
    assert_eq!(
        action_after(&[key(egui::Key::Escape)]),
        PlaylistAction::None,
        "вне поля `Esc` не чистит запрос"
    );
}

/// Текст поля начинается с `x 36` (L-1): иконка не наезжает на запрос.
#[test]
fn the_query_starts_at_the_spec_position() {
    let (mut harness, _) = playlist_harness("ваймар");
    harness.run();

    let position = harness
        .output()
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "ваймар" => Some(text.pos.x),
            _ => None,
        })
        .expect("запрос не нарисован");

    assert!(
        (position - playlist::SEARCH_TEXT_X).abs() < EPS,
        "текст запроса начинается с x {}, ожидалось {}",
        position,
        playlist::SEARCH_TEXT_X
    );
}

/// Харнесс с окном плейлиста в указанном пустом состоянии.
fn empty_harness(empty: EmptyState) -> Harness<'static> {
    let mut frame = 0_u32;
    Harness::builder().with_size(WINDOW).build(move |ctx| {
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
                    counter: "0 из 128",
                    rows: &[],
                    empty,
                    density: Density::Cozy,
                    footer_time: "0:00 / 3:00",
                    scroll: PlaylistScroll {
                        offset: 0.0,
                        total_rows: 0,
                        first_row: 0,
                    },
                    nav: PlaylistNav::default(),
                    scanning: false,
                    import_menu: false,
                    context_menu: None,
                    properties: None,
                    clear_confirm: false,
                };
                playlist::draw(ui, &theme::DARK, &view);
            });
    })
}

/// Подписи окна: содержимое нарисованного текста.
fn drawn_texts(harness: &Harness<'_>) -> Vec<String> {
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

/// Фильтр без результатов: окно рисует «Ничего не найдено» и не рисует
/// подсказку про перетаскивание файлов (`docs/02-ui-spec.md` §4.2).
#[test]
fn a_filter_without_results_draws_the_notice() {
    let mut harness = empty_harness(EmptyState::NoResults);
    harness.run();
    let texts = drawn_texts(&harness);

    assert!(
        texts
            .iter()
            .any(|text| text == &i18n::t("window.playlist.no_results")),
        "подпись «ничего не найдено»"
    );
    assert!(
        !texts
            .iter()
            .any(|text| text == &i18n::t("window.playlist.empty_hint")),
        "подсказка про перетаскивание лишняя"
    );
    assert!(
        !texts
            .iter()
            .any(|text| text == &i18n::t("window.playlist.empty")),
        "подпись «плейлист пуст» лишняя"
    );
}

/// Пустой плейлист: подсказка про перетаскивание на месте.
#[test]
fn an_empty_playlist_keeps_the_hint() {
    let mut harness = empty_harness(EmptyState::Empty);
    harness.run();
    let texts = drawn_texts(&harness);

    assert!(
        texts
            .iter()
            .any(|text| text == &i18n::t("window.playlist.empty_hint")),
        "подсказка про перетаскивание на месте"
    );
    assert!(
        !texts
            .iter()
            .any(|text| text == &i18n::t("window.playlist.no_results")),
        "подпись «ничего не найдено» лишняя"
    );
}
