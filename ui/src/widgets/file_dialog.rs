//! Модальный диалог выбора файлов: дерево каталогов, список файлов и
//! мультивыбор (спека вехи §10.4, `docs/02-ui-spec.md` §7).
//!
//! Диалог — окно самого приложения, а не системное: системный потребовал бы
//! `rfd` или `native-dialog` (ADR-0019, решение D5 спеки). Содержимое
//! каталога приходит из io-пула: виджет рисует готовый список, а диск в
//! UI-потоке не читается (INV-4).
//!
//! Состояния у виджета нет (INV-5): открыт ли диалог, какой каталог показан,
//! что выбрано и каков фильтр — всё приходит в [`FileDialogView`]. Виджет
//! только сообщает о действии, политику решает крейт `app`.

use std::path::{Path, PathBuf};

use egui::{Align2, CornerRadius, Pos2, Rect, Vec2};
use gladplayer_library::import::{DirEntry, is_supported};

use crate::i18n;
use crate::theme::{self, Palette, TypeScale, body_font, bold_font, mono_font};
use crate::widgets::text::{draw_tracked, draw_truncated};

/// Режим диалога: файлы или каталог.
///
/// `Ctrl+O` — файлы, `Ctrl+Shift+O` — каталог (`docs/05-playlist.md` §2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileDialogMode {
    /// Выбор файлов: справа список файлов, «Открыть» добавляет выбранное.
    #[default]
    Files,
    /// Выбор каталога: «Открыть» импортирует текущий каталог целиком.
    Folder,
}

/// Данные диалога из состояния приложения (INV-5).
#[derive(Clone, Debug)]
pub struct FileDialogView<'a> {
    /// Режим диалога.
    pub mode: FileDialogMode,
    /// Текущий каталог.
    pub dir: &'a Path,
    /// Содержимое каталога на один уровень — пришло из io-пула.
    pub entries: &'a [DirEntry],
    /// Выбранные файлы: мультивыбор.
    pub selected: &'a [PathBuf],
    /// Фильтр по расширениям.
    pub filter: &'a str,
    /// Идёт ли листинг каталога: список ещё не пришёл.
    pub loading: bool,
    /// Ошибка чтения каталога.
    pub error: Option<&'a str>,
}

/// Действие диалога.
///
/// Виджет только сообщает, что произошло; политику решает крейт `app`
/// (INV-5) — так же, как `PlaylistAction` у списка.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum FileDialogAction {
    /// Ничего не произошло.
    #[default]
    None,
    /// Открыть другой каталог.
    Open {
        /// Каталог, который пользователь открыл.
        dir: PathBuf,
    },
    /// Выбор изменился.
    Selection {
        /// Выбранные файлы.
        selected: Vec<PathBuf>,
    },
    /// Фильтр по расширениям изменился.
    Filter {
        /// Новый текст фильтра.
        text: String,
    },
    /// Выбор принят: файлы добавятся в плейлист.
    Accept {
        /// Выбранные пути: файлы или каталог — по режиму диалога.
        paths: Vec<PathBuf>,
    },
    /// Диалог закрыт без выбора.
    Cancel,
}

/// Ширина диалога, px (`docs/02-ui-spec.md` §7).
pub const WIDTH: f32 = 360.0;
/// Ширина содержимого диалога: без полей рамки.
const CONTENT_W: f32 = WIDTH - 2.0 * theme::space::MEDIUM;
/// Высота заголовка, px.
const TITLE_H: f32 = 24.0;
/// Высота строки пути, px.
const PATH_H: f32 = 16.0;
/// Высота подписи колонки, px.
const CAPTION_H: f32 = 14.0;
/// Высота списка: минимум, px.
const LIST_MIN_H: f32 = 96.0;
/// Высота списка: максимум, px.
const LIST_MAX_H: f32 = 260.0;
/// Ширина колонки каталогов, px.
const TREE_W: f32 = 132.0;
/// Зазор между колонками, px.
const COLUMN_GAP: f32 = theme::space::BASE;
/// Зазор между блоками, px.
const GAP: f32 = theme::space::BASE;
/// Высота поля фильтра, px.
const FIELD_H: f32 = theme::size::CONTROL_HEIGHT;
/// Высота кнопок, px.
const BUTTON_H: f32 = theme::size::CONTROL_HEIGHT;
/// Отступ текста кнопки от края, px.
const BUTTON_PADDING: f32 = theme::space::BASE;

/// Идентификатор модального окна в памяти egui.
const MODAL_ID: &str = "gladplayer.file_dialog";

/// Ключ буфера поля фильтра в памяти egui.
const FILTER_BUFFER_ID: &str = "file_dialog.filter";

/// Буфер поля фильтра.
///
/// Поле — настоящий ввод egui, и egui правит строку на месте: буфер нужен
/// самому виджету. Источник истины — состояние приложения (INV-5): значение
/// поля приходит в [`FileDialogView`], а изменения сообщаются действием.
#[derive(Clone, Debug, Default)]
struct FilterBuffer {
    /// Текст, который правит пользователь.
    text: String,
    /// Значение из состояния на прошлом кадре: расходится с `text` — значит,
    /// поле изменили снаружи, и буфер надо переписать.
    external: String,
}

/// Что изменилось в содержимом каталога.
enum ContentChange {
    /// Ничего не изменилось.
    None,
    /// Выбор файлов изменился.
    Selection(Vec<PathBuf>),
    /// Открыт другой каталог.
    Open(PathBuf),
}

/// Нарисовать модальный диалог выбора файлов.
///
/// Возвращает запрошенное действие: виджет сообщает, политику решает крейт
/// `app` (INV-5). `Esc` и клик по фону закрывают диалог без выбора.
pub fn draw(ui: &mut egui::Ui, palette: &Palette, view: &FileDialogView) -> FileDialogAction {
    let mut action = FileDialogAction::None;
    let frame = dialog_frame(ui, palette);
    let response = egui::Modal::new(egui::Id::new(MODAL_ID))
        .frame(frame)
        .show(ui.ctx(), |ui| {
            // Диалог живёт поверх окна плейлиста, а оно ресайзится: высота
            // списка подстраивается под окно, чтобы диалог в него помещался.
            let screen = ui.ctx().screen_rect();
            let list = list_height(screen.height());
            let (area, _) = ui.allocate_exact_size(
                Vec2::new(CONTENT_W, content_height(list)),
                egui::Sense::hover(),
            );
            action = draw_contents(ui, palette, view, area, list);
        });
    if response.should_close() {
        // `Esc` или клик по фону: диалог закрывается без выбора.
        action = FileDialogAction::Cancel;
    }
    action
}

/// Рамка диалога: радиус `dialogRadius` 6, поля и рамка — из токенов.
fn dialog_frame(ui: &egui::Ui, palette: &Palette) -> egui::Frame {
    egui::Frame::popup(ui.style())
        .fill(theme::to_color32(palette.surface))
        .corner_radius(theme::radius::DIALOG as u8)
        .inner_margin(egui::Margin::symmetric(
            theme::space::MEDIUM as i8,
            theme::space::MEDIUM as i8,
        ))
        .stroke(egui::Stroke::new(
            theme::stroke::HAIRLINE,
            theme::to_color32(palette.border),
        ))
}

/// Высота содержимого диалога: блоки и зазоры между ними.
fn content_height(list: f32) -> f32 {
    TITLE_H + PATH_H + GAP + CAPTION_H + list + GAP + FIELD_H + GAP + BUTTON_H
}

/// Высота списка: по высоте окна, в котором живёт диалог.
///
/// Окно плейлиста ресайзится, а диалог поверх него — нет: список занимает
/// всё свободное место и вписывается в окно.
fn list_height(screen_height: f32) -> f32 {
    let fixed = TITLE_H + PATH_H + GAP + CAPTION_H + GAP + FIELD_H + GAP + BUTTON_H;
    let available = screen_height - 2.0 * theme::space::MEDIUM - fixed;
    available.clamp(LIST_MIN_H, LIST_MAX_H)
}

/// Содержимое диалога: заголовок, путь, две колонки, фильтр и кнопки.
fn draw_contents(
    ui: &mut egui::Ui,
    palette: &Palette,
    view: &FileDialogView,
    area: Rect,
    list: f32,
) -> FileDialogAction {
    let left = area.left();
    let mut top = area.top();

    // Цвета виджетов — из палитры (INV-1): выделенная строка и текст списка.
    {
        let visuals = ui.visuals_mut();
        visuals.selection.bg_fill = theme::to_color32(palette.selected);
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(
            theme::stroke::HAIRLINE,
            theme::to_color32(palette.text_secondary),
        );
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(
            theme::stroke::HAIRLINE,
            theme::to_color32(palette.text_primary),
        );
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(
            theme::stroke::HAIRLINE,
            theme::to_color32(palette.text_primary),
        );
    }
    let painter = ui.painter();

    // Заголовок диалога: по режиму — «Выбор файлов» или «Выбор папки».
    let title = match view.mode {
        FileDialogMode::Files => i18n::t("dialog.file.title"),
        FileDialogMode::Folder => i18n::t("dialog.folder.title"),
    };
    painter.text(
        Pos2::new(left, top + TITLE_H / 2.0),
        Align2::LEFT_CENTER,
        title,
        bold_font(TypeScale::subheading()),
        theme::to_color32(palette.text_primary),
    );
    top += TITLE_H;

    // Путь текущего каталога: имя выбранного пути (§7).
    draw_truncated(
        ui,
        Pos2::new(left, top + PATH_H / 2.0),
        Align2::LEFT_CENTER,
        &view.dir.display().to_string(),
        mono_font(TypeScale::mono_caption()),
        theme::to_color32(palette.text_muted),
        CONTENT_W,
    );
    top += PATH_H + GAP;

    // Подписи колонок: «Каталоги» слева, «Файлы» или «Каталоги» справа.
    let right_caption = match view.mode {
        FileDialogMode::Files => i18n::t("dialog.files"),
        FileDialogMode::Folder => i18n::t("dialog.directories"),
    };
    for (x, caption) in [
        (left, i18n::t("dialog.directories")),
        (left + TREE_W + COLUMN_GAP, right_caption),
    ] {
        draw_tracked(
            ui,
            Pos2::new(x, top + CAPTION_H / 2.0),
            Align2::LEFT_CENTER,
            &caption,
            bold_font(TypeScale::caption()),
            theme::to_color32(palette.text_muted),
            theme::CAPTION_TRACKING,
        );
    }
    top += CAPTION_H;

    // Списки: слева дерево каталогов, справа содержимое.
    let tree = Rect::from_min_size(Pos2::new(left, top), Vec2::new(TREE_W, list));
    let content = Rect::from_min_size(
        Pos2::new(left + TREE_W + COLUMN_GAP, top),
        Vec2::new(CONTENT_W - TREE_W - COLUMN_GAP, list),
    );
    let opened = draw_tree(ui, view, tree);
    let changed = draw_content(ui, view, content);
    top += list + GAP;

    // Поле фильтра: расширения через запятую или пробел.
    let field = Rect::from_min_size(Pos2::new(left, top), Vec2::new(CONTENT_W, FIELD_H));
    let filter = draw_filter(ui, palette, view, field);
    top += FIELD_H + GAP;

    // Кнопки справа внизу: «Отмена» и «Открыть» (§7).
    let buttons = Rect::from_min_size(Pos2::new(left, top), Vec2::new(CONTENT_W, BUTTON_H));
    let pressed = draw_buttons(ui, palette, view, buttons);

    // Приоритет действий: кнопки, потом навигация, потом выбор, потом фильтр.
    if let Some(pressed) = pressed {
        return pressed;
    }
    match opened {
        Some(dir) => FileDialogAction::Open { dir },
        None => match changed {
            ContentChange::Selection(selected) => FileDialogAction::Selection { selected },
            ContentChange::Open(dir) => FileDialogAction::Open { dir },
            ContentChange::None => match filter {
                Some(text) => FileDialogAction::Filter { text },
                None => FileDialogAction::None,
            },
        },
    }
}

/// Дерево каталогов: цепочка каталогов до текущего и его подкаталоги.
///
/// Слева — путь до текущего каталога («C: → Users → gladskih → Музыка»),
/// под ним — подкаталоги текущего каталога. Клик по любому узлу открывает
/// его: содержимое читает io-пул (INV-4).
///
/// Дерево показывает уровень, на котором пользователь находится: глубже
/// одного шага за раз (вложенные каталоги) не раскрываются — их содержимое
/// пришлось бы читать заранее, а это диск в UI-потоке (INV-4).
fn draw_tree(ui: &mut egui::Ui, view: &FileDialogView, area: Rect) -> Option<PathBuf> {
    let mut opened = None;
    let ancestors = ancestors(view.dir);
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("dialog.tree")
            .show(ui, |ui| {
                for (depth, dir) in ancestors.iter().enumerate() {
                    if tree_row(ui, area.width(), depth, &dir_name(dir)).clicked() {
                        opened = Some(dir.clone());
                    }
                }
                for entry in view.entries.iter().filter(|entry| entry.is_dir) {
                    if tree_row(ui, area.width(), ancestors.len(), &entry.name).clicked() {
                        opened = Some(entry.path.clone());
                    }
                }
            });
    });
    opened
}

/// Цепочка каталогов от корня до текущего: корень — первый.
fn ancestors(dir: &Path) -> Vec<PathBuf> {
    let mut chain: Vec<PathBuf> = Vec::new();
    let mut current = dir.to_path_buf();
    loop {
        if current.as_os_str().is_empty() {
            break;
        }
        chain.push(current.clone());
        match current.parent() {
            Some(parent) if parent != current => current = parent.to_path_buf(),
            _ => break,
        }
    }
    chain.reverse();
    chain
}

/// Имя каталога: последний элемент пути, у корня — сам путь.
fn dir_name(dir: &Path) -> String {
    dir.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| dir.display().to_string())
}

/// Строка дерева: имя каталога, вложенность — отступом.
fn tree_row(ui: &mut egui::Ui, width: f32, depth: usize, name: &str) -> egui::Response {
    let indent = depth as f32 * theme::space::BASE;
    let row_width = (width - indent).max(theme::size::ROW_LARGE);
    ui.horizontal(|ui| {
        ui.add_space(indent);
        ui.add_sized(
            [row_width, theme::size::ROW_LARGE],
            egui::Button::selectable(false, name),
        )
    })
    .inner
}

/// Содержимое каталога: файлы (мультивыбор) или подкаталоги.
///
/// Возвращает, что изменилось: выбор файлов или открытый каталог.
fn draw_content(ui: &mut egui::Ui, view: &FileDialogView, area: Rect) -> ContentChange {
    let extensions = filter_extensions(view.filter);
    let mut change = ContentChange::None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("dialog.content")
            .show(ui, |ui| {
                if view.loading {
                    ui.label(i18n::t("dialog.loading"));
                    return;
                }
                if let Some(error) = view.error {
                    ui.label(error.to_owned());
                    return;
                }
                let mut shown = 0;
                for entry in view.entries {
                    if view.mode == FileDialogMode::Folder {
                        if !entry.is_dir {
                            continue;
                        }
                        if row(ui, area.width(), &entry.name, false).clicked() {
                            change = ContentChange::Open(entry.path.clone());
                        }
                        shown += 1;
                        continue;
                    }
                    if entry.is_dir || !matches_filter(&entry.path, &extensions) {
                        continue;
                    }
                    let checked = view.selected.contains(&entry.path);
                    if row(ui, area.width(), &entry.name, checked).clicked() {
                        let mut selected = view.selected.to_vec();
                        if let Some(position) = selected.iter().position(|path| path == &entry.path)
                        {
                            selected.remove(position);
                        } else {
                            selected.push(entry.path.clone());
                        }
                        change = ContentChange::Selection(selected);
                    }
                    shown += 1;
                }
                if shown == 0 && !view.loading && view.error.is_none() {
                    ui.label(i18n::t("dialog.empty"));
                }
            });
    });
    change
}

/// Строка списка: имя файла или каталога, выделенная — меткой выбора.
fn row(ui: &mut egui::Ui, width: f32, name: &str, selected: bool) -> egui::Response {
    ui.add_sized(
        [width, theme::size::ROW_LARGE],
        egui::Button::selectable(selected, name),
    )
}

/// Поле фильтра: расширения, которыми сужается список файлов.
fn draw_filter(
    ui: &mut egui::Ui,
    palette: &Palette,
    view: &FileDialogView,
    area: Rect,
) -> Option<String> {
    let id = ui.id().with(FILTER_BUFFER_ID);
    let mut buffer = ui
        .data_mut(|data| data.get_temp::<FilterBuffer>(id))
        .unwrap_or_default();
    if buffer.external != view.filter {
        buffer.text = view.filter.to_owned();
        buffer.external = view.filter.to_owned();
    }

    // Фон поля — `surfaceSunken`, как у поля поиска плейлиста.
    ui.painter().rect_filled(
        area,
        CornerRadius::same(theme::radius::CONTROL as u8),
        theme::to_color32(palette.surface_sunken),
    );

    let mut text = buffer.text.clone();
    let changed = ui
        .scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            let visuals = ui.visuals_mut();
            visuals.weak_text_color = Some(theme::to_color32(palette.text_muted));
            visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(
                theme::stroke::HAIRLINE,
                theme::to_color32(palette.text_secondary),
            );
            egui::TextEdit::singleline(&mut text)
                .id(id)
                .hint_text(i18n::t("dialog.filter.hint"))
                .font(egui::FontSelection::FontId(
                    body_font(TypeScale::footnote()),
                ))
                .text_color(theme::to_color32(palette.text_secondary))
                .frame(false)
                .margin(egui::Margin::ZERO)
                .desired_width(area.width())
                .show(ui)
                .response
                .changed()
        })
        .inner;

    let mut result = None;
    if changed {
        buffer.text = text.clone();
        result = Some(text);
    }
    ui.data_mut(|data| data.insert_temp(id, buffer));
    result
}

/// Кнопки диалога: «Отмена» — вторичная, «Открыть» — основная (§7).
fn draw_buttons(
    ui: &mut egui::Ui,
    palette: &Palette,
    view: &FileDialogView,
    area: Rect,
) -> Option<FileDialogAction> {
    let cancel = i18n::t("dialog.cancel");
    let accept = i18n::t("dialog.open");
    let cancel_width = text_width(ui, palette, &cancel) + 2.0 * BUTTON_PADDING;
    let accept_width = text_width(ui, palette, &accept) + 2.0 * BUTTON_PADDING;
    let accept_rect = Rect::from_min_size(
        Pos2::new(area.right() - accept_width, area.top()),
        Vec2::new(accept_width, BUTTON_H),
    );
    let cancel_rect = Rect::from_min_size(
        Pos2::new(accept_rect.left() - COLUMN_GAP - cancel_width, area.top()),
        Vec2::new(cancel_width, BUTTON_H),
    );

    let painter = ui.painter();
    // Основная кнопка — заливка `accent`, текст `on_accent`.
    painter.rect_filled(
        accept_rect,
        CornerRadius::same(theme::radius::CONTROL as u8),
        theme::to_color32(palette.accent),
    );
    painter.text(
        accept_rect.center(),
        Align2::CENTER_CENTER,
        accept,
        bold_font(TypeScale::caption()),
        theme::to_color32(palette.on_accent),
    );
    // Вторичная кнопка — рамка `border`, текст `textSecondary`.
    painter.rect_stroke(
        cancel_rect,
        CornerRadius::same(theme::radius::CONTROL as u8),
        egui::Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.border)),
        egui::StrokeKind::Inside,
    );
    painter.text(
        cancel_rect.center(),
        Align2::CENTER_CENTER,
        cancel,
        bold_font(TypeScale::caption()),
        theme::to_color32(palette.text_secondary),
    );

    let accept_response = ui.interact(
        accept_rect,
        ui.id().with("dialog.accept"),
        egui::Sense::click(),
    );
    if accept_response.clicked() {
        // В режиме каталога импортируется текущий каталог, в режиме файлов —
        // выбранные файлы.
        let paths = match view.mode {
            FileDialogMode::Files => view.selected.to_vec(),
            FileDialogMode::Folder => vec![view.dir.to_path_buf()],
        };
        return Some(FileDialogAction::Accept { paths });
    }
    let cancel_response = ui.interact(
        cancel_rect,
        ui.id().with("dialog.cancel"),
        egui::Sense::click(),
    );
    if cancel_response.clicked() {
        return Some(FileDialogAction::Cancel);
    }
    None
}

/// Ширина надписи в пикселях: кнопка по ней и считается.
fn text_width(ui: &egui::Ui, palette: &Palette, text: &str) -> f32 {
    let font = bold_font(TypeScale::caption());
    ui.ctx().fonts(|fonts| {
        fonts
            .layout_no_wrap(
                text.to_owned(),
                font,
                theme::to_color32(palette.text_primary),
            )
            .size()
            .x
    })
}

/// Расширения фильтра: список без точки, в нижнем регистре.
fn filter_extensions(text: &str) -> Vec<String> {
    text.split(|symbol: char| symbol == ',' || symbol.is_whitespace())
        .map(|part| part.trim().trim_start_matches('.').to_lowercase())
        .filter(|part| !part.is_empty())
        .collect()
}

/// Подходит ли файл под фильтр.
///
/// Показываются только файлы поддерживаемых форматов: фильтр сужает их
/// набор, а не расширяет (`docs/05-playlist.md` §2).
fn matches_filter(path: &Path, extensions: &[String]) -> bool {
    if !is_supported(path) {
        return false;
    }
    if extensions.is_empty() {
        return true;
    }
    let Some(extension) = path.extension().and_then(|value| value.to_str()) else {
        return false;
    };
    extensions
        .iter()
        .any(|wanted| extension.eq_ignore_ascii_case(wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Фильтр пустой: в списке все поддерживаемые файлы.
    #[test]
    fn an_empty_filter_keeps_every_supported_file() {
        assert!(matches_filter(
            Path::new("/music/song.mp3"),
            &filter_extensions("")
        ));
        assert!(matches_filter(
            Path::new("/music/song.flac"),
            &filter_extensions("  ")
        ));
    }

    /// Файл неподдерживаемого формата в список не попадает никогда.
    #[test]
    fn an_unsupported_file_is_never_shown() {
        assert!(!matches_filter(
            Path::new("/music/cover.jpg"),
            &filter_extensions("")
        ));
        assert!(!matches_filter(
            Path::new("/music/cover.jpg"),
            &filter_extensions("jpg")
        ));
    }

    /// Фильтр по расширениям сужает список файлов.
    #[test]
    fn the_filter_narrows_the_list() {
        let filter = filter_extensions("mp3, FLAC");
        assert!(matches_filter(Path::new("/music/song.mp3"), &filter));
        assert!(matches_filter(Path::new("/music/song.FLAC"), &filter));
        assert!(!matches_filter(Path::new("/music/song.ogg"), &filter));
    }

    /// Расширения фильтра читаются без точки и в нижнем регистре.
    #[test]
    fn filter_extensions_are_normalized() {
        assert_eq!(filter_extensions("MP3, .Flac  ogg"), ["mp3", "flac", "ogg"]);
    }

    /// Диалог помещается в окно плейлиста: он живёт поверх него, а окно
    /// плейлиста — 420×292 (`docs/02-ui-spec.md`, §4).
    #[test]
    fn the_dialog_fits_the_playlist_window() {
        let screen_height = theme::size::PLAYLIST_H;
        let height = content_height(list_height(screen_height)) + 2.0 * theme::space::MEDIUM;

        assert!(
            height <= screen_height,
            "диалог выше окна плейлиста: {height} > {screen_height}"
        );
        // Ширина диалога — 360 (§7): в окно плейлиста 420 она входит.
        assert_eq!(WIDTH, 360.0, "ширина диалога — не как в спецификации");
    }

    /// Окно плейлиста больше — список в диалоге выше: диалог растёт вместе с
    /// окном, а не вылезает за его край.
    #[test]
    fn the_dialog_grows_with_the_window() {
        let small = list_height(theme::size::PLAYLIST_H);
        let big = list_height(theme::size::PLAYLIST_H * 2.0);

        assert!(big > small, "список не вырос вместе с окном");
        assert!(big <= LIST_MAX_H, "список вырос за предел");
    }
}
