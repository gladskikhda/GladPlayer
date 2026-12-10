//! Диалог выбора файлов: выбор файлов, переход по каталогам и кнопки.
//!
//! Виджет сообщает о действии, политику решает крейт `app` (INV-5). Тест
//! проверяет, что виджет сообщает именно о том, на что нажали: выбор
//! файла, открытие каталога, «Открыть» и «Отмена».
//!
//! Кнопки находятся по нарисованному тексту: модальное окно центрируется,
//! и координаты зависят от размера экрана — надёжнее искать подпись.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use egui_kittest::Harness;
use gladplayer_library::import::DirEntry;
use gladplayer_ui::i18n;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::file_dialog::{self, FileDialogAction, FileDialogMode, FileDialogView};

/// Экран харнесса: модальное окно центрируется в нём.
const SCREEN: egui::Vec2 = egui::Vec2::new(800.0, 600.0);

/// Содержимое каталога: подкаталог и два файла.
fn entries() -> Vec<DirEntry> {
    vec![
        DirEntry {
            name: "album".to_owned(),
            path: PathBuf::from("/music/album"),
            is_dir: true,
        },
        DirEntry {
            name: "one.mp3".to_owned(),
            path: PathBuf::from("/music/one.mp3"),
            is_dir: false,
        },
        DirEntry {
            name: "two.flac".to_owned(),
            path: PathBuf::from("/music/two.flac"),
            is_dir: false,
        },
    ]
}

/// Точка, где нарисован текст: середина глифов.
fn text_point(harness: &Harness, text: &str) -> Option<egui::Pos2> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.text() == text => {
                let pos = shape.pos;
                let size = shape.galley.size();
                Some(pos + size / 2.0)
            }
            _ => None,
        })
        .next()
}

/// Кликнуть по нарисованному тексту: виджет сообщает о нажатии.
fn click_text(harness: &mut Harness, text: &str) {
    let point = text_point(harness, text).unwrap_or_else(|| panic!("текст «{text}» не нарисован"));
    harness
        .input_mut()
        .events
        .push(egui::Event::PointerMoved(point));
    harness.input_mut().events.push(egui::Event::PointerButton {
        pos: point,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    harness.input_mut().events.push(egui::Event::PointerButton {
        pos: point,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::default(),
    });
    harness.step();
}

/// Действие диалога после клика по тексту.
///
/// Диалог рисуется заново каждый кадр, а действие приходит из последнего
/// кадра: пустой ответ не затирает уже найденного.
fn action_after_click(text: &str, selected: &[PathBuf]) -> FileDialogAction {
    action_after_click_in(text, selected, Path::new("/music"))
}

/// То же самое, но диалог открыт в другом каталоге.
fn action_after_click_in(text: &str, selected: &[PathBuf], dir: &Path) -> FileDialogAction {
    let entries = entries();
    let action = Rc::new(RefCell::new(FileDialogAction::None));
    let reported = Rc::clone(&action);
    let mut frame = 0_u32;
    let mut harness = Harness::builder().with_size(SCREEN).build(move |ctx| {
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
                let view = FileDialogView {
                    mode: FileDialogMode::Files,
                    dir,
                    entries: &entries,
                    selected,
                    filter: "",
                    loading: false,
                    error: None,
                };
                let result = file_dialog::draw(ui, &theme::DARK, &view);
                if result != FileDialogAction::None {
                    *reported.borrow_mut() = result;
                }
            });
    });
    harness.run();
    click_text(&mut harness, text);
    action.borrow().clone()
}

/// Клик по файлу: выбор меняется, выбранным становится этот файл.
#[test]
fn clicking_a_file_selects_it() {
    assert_eq!(
        action_after_click("one.mp3", &[]),
        FileDialogAction::Selection {
            selected: vec![PathBuf::from("/music/one.mp3")],
        },
        "файл не выбрался"
    );
}

/// Клик по выбранному файлу: выбор снимается.
#[test]
fn clicking_a_selected_file_unselects_it() {
    assert_eq!(
        action_after_click("one.mp3", &[PathBuf::from("/music/one.mp3")]),
        FileDialogAction::Selection { selected: vec![] },
        "выбор не снялся"
    );
}

/// Клик по каталогу: виджет просит открыть его.
#[test]
fn clicking_a_directory_opens_it() {
    assert_eq!(
        action_after_click("album", &[]),
        FileDialogAction::Open {
            dir: PathBuf::from("/music/album"),
        },
        "каталог не открылся"
    );
}

/// Дерево показывает путь до каталога: клик по предку открывает его.
///
/// Проверка кусается: без дерева предков предок не нарисован, и клик по его
/// подписи ничего не делает.
#[test]
fn the_tree_shows_the_path_to_the_current_folder() {
    assert_eq!(
        action_after_click_in("music", &[], Path::new("/music/album")),
        FileDialogAction::Open {
            dir: PathBuf::from("/music"),
        },
        "предок не открылся"
    );
}

/// «Открыть»: выбранные файлы уходят в плейлист.
#[test]
fn the_open_button_accepts_the_selection() {
    assert_eq!(
        action_after_click(&i18n::t("dialog.open"), &[PathBuf::from("/music/one.mp3")]),
        FileDialogAction::Accept {
            paths: vec![PathBuf::from("/music/one.mp3")],
        },
        "выбор не принят"
    );
}

/// «Отмена»: диалог закрывается без выбора.
#[test]
fn the_cancel_button_closes_the_dialog() {
    assert_eq!(
        action_after_click(
            &i18n::t("dialog.cancel"),
            &[PathBuf::from("/music/one.mp3")]
        ),
        FileDialogAction::Cancel,
        "диалог не закрылся"
    );
}
