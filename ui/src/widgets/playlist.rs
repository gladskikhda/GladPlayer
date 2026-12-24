//! Окно плейлиста: 420×292, ресайзится (docs/02-ui-spec.md, §4).
//!
//! Логики нет: виджет рисует переданные данные (INV-5). Здесь только каркас
//! окна — подвал (поле поиска, счётчик, значки действий); шапки над списком
//! нет (M5-R10). Строки списка рисует модуль `playlist_rows` (виртуализация,
//! INV-10).
//!
//! Виджет сообщает о действии (`PlaylistAction`), политику решает крейт
//! `app`: так же, как рамка окна сообщает `FrameAction`
//! (`docs/superpowers/specs/2026-12-09-m2-playlist-design.md`, §10.2).
//!
//! Координаты констант — от верхнего левого угла окна. Содержимое рисуется
//! ниже титульной полосы: начало координат — `окно.min.y + 29`, а каждая
//! координата `y` переводится один раз, как `y − theme::TITLE_BAR_H` (C22).

use std::path::PathBuf;

use egui::{Align2, CornerRadius, Modifiers, Pos2, Rect, Vec2};
use gladplayer_library::{TrackId, TrackState};

use crate::theme::{self, Palette, TypeScale, body_font, bold_font, mono_font};
use crate::widgets::icons::Icon;
use crate::widgets::playlist_rows;
use crate::widgets::text::{draw_tracked, draw_truncated};
use crate::{Density, i18n};

pub use crate::widgets::playlist_rows::{
    EmptyState, PlaylistRow, PlaylistScroll, ROW_DURATION_RIGHT_OFFSET, ROW_LINE1_CENTER_OFFSET,
    ROW_LINE2_CENTER_OFFSET, ROW_MARKER_LEFT, ROW_MARKER_RIGHT, ROW_NUMBER_X, ROW_TITLE_X,
    ROWS_TOP, SCROLLBAR_MIN_LENGTH, SCROLLBAR_WIDTH,
};

/// Ширина окна, px.
pub const WIDTH: f32 = theme::size::PLAYLIST_W;
/// Высота окна, px.
pub const HEIGHT: f32 = theme::size::PLAYLIST_H;
/// Поле поиска: левая граница (L-4).
pub const SEARCH_LEFT: f32 = 12.0;
/// Поле поиска: правая граница (L-4).
pub const SEARCH_RIGHT: f32 = 192.0;
/// Иконка поиска: центр по горизонтали (L-4).
pub const SEARCH_ICON_X: f32 = 24.0;
/// Плейсхолдер поиска: x (L-4).
pub const SEARCH_TEXT_X: f32 = 36.0;
/// Счётчик: смещение центра по вертикали от низа окна (L-3).
pub const COUNTER_BOTTOM_OFFSET: f32 = 40.0;
/// Разделитель подвала: смещение от низа окна (L-2).
///
/// Значение берётся из модуля строк: там же считается низ области списка,
/// и в коде не должно быть двух копий одного числа.
pub const FOOTER_DIVIDER_OFFSET: f32 = playlist_rows::FOOTER_RESERVE;
/// Верх строки поиска и значков: смещение от низа окна (L-4, L-5).
pub const FOOTER_TOP_OFFSET: f32 = 32.0;
/// Низ строки поиска и значков: смещение от низа окна (L-4, L-5).
pub const FOOTER_BOTTOM_OFFSET: f32 = 8.0;
/// Кнопка-значок: сторона хит-зоны (L-5).
pub const BUTTON_SIZE: f32 = 24.0;
/// Кнопки-значки: зазор между хит-зонами (L-5), шаг 28.
pub const BUTTON_GAP: f32 = 4.0;
/// Значок «добавить»: отступ правого края хит-зоны от правого края окна (L-5).
///
/// Зазор значков до правого края равен нижнему — 8 px (M5-R11).
pub const BUTTON_ADD_RIGHT_OFFSET: f32 = 64.0;
/// Значок «удалить»: отступ правого края хит-зоны от правого края окна (L-5).
pub const BUTTON_REMOVE_RIGHT_OFFSET: f32 = 36.0;
/// Значок «выделить всё»: отступ правого края хит-зоны от правого края окна
/// (L-5).
pub const BUTTON_ALL_RIGHT_OFFSET: f32 = 8.0;
/// Меню импорта: ширина карточки (§7).
pub const IMPORT_MENU_W: f32 = 140.0;
/// Меню импорта: высота пункта (§7).
pub const IMPORT_MENU_ITEM_H: f32 = 26.0;
/// Меню импорта: зазор между карточкой и значком (§7).
pub const IMPORT_MENU_GAP: f32 = 4.0;
/// Меню импорта: отступ текста пункта от края (§7).
pub const IMPORT_MENU_PAD: f32 = 12.0;
/// Контекстное меню строки: ширина карточки (D2, §7).
pub const CONTEXT_MENU_W: f32 = 200.0;
/// Контекстное меню строки: высота пункта (D2, §7).
pub const CONTEXT_MENU_ITEM_H: f32 = 26.0;
/// Контекстное меню строки: высота разделителя.
pub const CONTEXT_MENU_SEPARATOR_H: f32 = 9.0;
/// Контекстное меню строки: отступ текста пункта от края.
pub const CONTEXT_MENU_PAD: f32 = 12.0;
/// Контекстное меню строки: число пунктов-строк.
const CONTEXT_MENU_ROWS: usize = 7;
/// Контекстное меню строки: число разделителей.
const CONTEXT_MENU_SEPARATORS: usize = 2;
/// Контекстное меню строки: высота содержимого карточки, px.
const CONTEXT_MENU_CONTENT_H: f32 = CONTEXT_MENU_ROWS as f32 * CONTEXT_MENU_ITEM_H
    + CONTEXT_MENU_SEPARATORS as f32 * CONTEXT_MENU_SEPARATOR_H;

/// Отступ разделителей от краёв окна, px.
const DIVIDER_INSET: f32 = theme::space::MEDIUM;

/// Кнопка подвала плейлиста (L-5).
///
/// Кроме значков подвала сюда попадают и команды с клавиатуры: те же
/// действия, только другим способом (`Enter` — играть, `Delete` — убрать из
/// списка, `Ctrl+A` — выделить всё, `Ctrl+Z` — отменить).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaylistButton {
    /// Значок «добавить»: открыть меню импорта («Файлы…» или «Папка…»).
    ///
    /// Во время обхода каталога на месте значка — крестик, действие то же:
    /// приложение решает по состоянию обхода — отменить его или открыть меню.
    Add,
    /// Значок «удалить» и `Delete`: убрать выделенное из списка.
    Remove,
    /// Значок «выделить всё»: выделить все треки списка — то же, что
    /// `Ctrl+A` (`docs/02-ui-spec.md` §4.1).
    All,
    /// `Ctrl+A`: выделить всё (`docs/02-ui-spec.md`, §4.1).
    SelectAll,
    /// `Enter`: играть выделенное.
    Play,
    /// `Ctrl+Z`: отменить последнее действие.
    Undo,
}

/// Модальная карточка плейлиста: ширина (D4).
pub const DIALOG_W: f32 = 360.0;
/// Модальная карточка плейлиста: отступ содержимого от края (D4).
pub const DIALOG_PAD: f32 = theme::space::MEDIUM;
/// Модальная карточка плейлиста: высота кнопки (D4).
pub const DIALOG_BUTTON_H: f32 = 26.0;
/// Модальная карточка плейлиста: ширина кнопки (D4).
pub const DIALOG_BUTTON_W: f32 = 84.0;
/// «Свойства»: высота строки значения.
pub const PROPERTIES_ROW_H: f32 = 24.0;
/// «Свойства»: высота заголовка.
const PROPERTIES_TITLE_H: f32 = theme::space::XLARGE;
/// «Свойства»: высота карточки, px.
const PROPERTIES_H: f32 = DIALOG_PAD
    + PROPERTIES_TITLE_H
    + 6.0 * PROPERTIES_ROW_H
    + theme::space::MEDIUM
    + DIALOG_BUTTON_H
    + DIALOG_PAD;
/// «Свойства»: x колонки значений от левого края карточки.
const PROPERTIES_VALUE_X: f32 = 120.0;
/// Подтверждение очистки: высота карточки, px.
const CLEAR_DIALOG_H: f32 = 112.0;

/// Пункт контекстного меню строки плейлиста (D2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContextAction {
    /// Играть трек.
    Play,
    /// Поставить трек следующим в очередь.
    PlayNext,
    /// Показать файл в папке.
    Reveal,
    /// Скопировать путь в буфер обмена.
    CopyPath,
    /// Убрать выделенные треки.
    Remove,
    /// Открыть карточку «Свойства» трека.
    Properties,
    /// Открыть подтверждение очистки списка.
    ClearList,
}

/// Данные контекстного меню строки для виджета (D2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContextMenuView {
    /// Точка курсора в координатах окна — у неё открывается карточка.
    pub pos: Pos2,
    /// Пункты «Играть»/«Играть следующим» доступны (файл не отсутствует).
    pub can_play: bool,
    /// Пункт «Играть следующим» доступен (трек не текущий).
    pub can_play_next: bool,
    /// Пункт «Убрать» доступен (есть выделение).
    pub can_remove: bool,
    /// Пункт «Очистить список» доступен (список не пуст).
    pub can_clear: bool,
}

/// Данные карточки «Свойства» трека (D4).
#[derive(Clone, Debug)]
pub struct PropertiesView<'a> {
    /// Название трека.
    pub title: &'a str,
    /// Исполнитель; пусто — прочерк.
    pub artist: &'a str,
    /// Альбом; пусто — прочерк.
    pub album: &'a str,
    /// Длительность; пусто — прочерк.
    pub duration: &'a str,
    /// Путь к файлу.
    pub path: &'a str,
    /// Состояние файла.
    pub state: TrackState,
}

/// Что выбрано в меню импорта (§7).
///
/// Пункты меню открывают нативные окна ОС: выбор файлов или выбор каталога
/// (`docs/02-ui-spec.md` §7; ADR-0021).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImportChoice {
    /// Файлы: мультивыбор.
    Files,
    /// Каталог: обход папки целиком.
    Folder,
}

/// Действие плейлиста.
///
/// Виджет только сообщает, что произошло; политику решает крейт `app`
/// (INV-5) — так же, как `FrameAction` у рамки окна.
///
/// Форма — по дизайн-спеке вехи, §10.2. Виджет сообщает о всех действиях
/// пользователя: выделении, навигации, прокрутке, поиске и командах; политику
/// решает крейт `app` (INV-5).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum PlaylistAction {
    /// Ничего не произошло.
    #[default]
    None,
    /// Клик по строке: выделение.
    RowClicked {
        /// Трек, по которому кликнули.
        id: TrackId,
        /// Индекс строки в видимом списке.
        index: u32,
        /// Клавиши-модификаторы в момент клика.
        modifiers: Modifiers,
    },
    /// Двойной клик: играть трек.
    RowActivated {
        /// Трек, который нужно включить.
        id: TrackId,
    },
    /// Правый клик по строке: открыть контекстное меню (D2).
    ContextMenuOpened {
        /// Трек, на котором открыли меню.
        id: TrackId,
        /// Индекс строки в видимом списке.
        index: u32,
        /// Точка курсора в координатах окна.
        pos: Pos2,
    },
    /// Выбран пункт контекстного меню строки (D2).
    ContextAction(ContextAction),
    /// Контекстное меню закрыто (выбор пункта, `Esc`, клик вне, прокрутка).
    ContextMenuClosed,
    /// Карточка «Свойства» закрыта (D4).
    CloseProperties,
    /// «Очистить список» подтверждён (D4).
    ClearConfirmed,
    /// Подтверждение очистки отменено (D4).
    ClearCancelled,
    /// Клавиатурная навигация: переместить выделение.
    SelectionMoved {
        /// Новый выделенный трек; `None` — выделения нет.
        id: Option<TrackId>,
    },
    /// Прокрутка списка.
    Scrolled {
        /// Дельта колеса, px (`egui::InputState::smooth_scroll_delta`).
        delta: f32,
    },
    /// Изменился текст поиска.
    SearchChanged {
        /// Новый текст запроса.
        text: String,
    },
    /// Нажата кнопка подвала.
    Button(PlaylistButton),
    /// Выбран пункт меню импорта: файлы или каталог (§7).
    Import(ImportChoice),
    /// Меню импорта закрыто по `Esc` (§7).
    MenuClosed,
    /// Строку перетащили на новое место.
    RowMoved {
        /// Откуда перетащили (индекс в видимом списке).
        from: u32,
        /// Куда перетащили (индекс в видимом списке).
        to: u32,
    },
    /// В окно бросили файлы.
    FilesDropped {
        /// Пути брошенных файлов.
        paths: Vec<PathBuf>,
        /// Индекс строки, между которой вставлять; `None` — в конец.
        index: Option<u32>,
    },
}

/// Куда перемещать выделение с клавиатуры.
///
/// Цели считает приложение: виджет только сообщает, куда переместить
/// выделение (INV-5). Список видимый — под фильтром навигация идёт по
/// видимым строкам, как и диапазон `Shift+клик`.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlaylistNav {
    /// Строка выше выделенной.
    pub prev: Option<TrackId>,
    /// Строка ниже выделенной.
    pub next: Option<TrackId>,
    /// Первая строка списка.
    pub first: Option<TrackId>,
    /// Последняя строка списка.
    pub last: Option<TrackId>,
    /// Строка на экран выше выделенной.
    pub page_up: Option<TrackId>,
    /// Строка на экран ниже выделенной.
    pub page_down: Option<TrackId>,
}

/// Данные окна плейлиста.
#[derive(Clone, Debug)]
pub struct PlaylistView<'a> {
    /// Текст в поле поиска: значение из состояния (INV-5).
    ///
    /// Виджет его не хранит: правка текста приходит действием
    /// `PlaylistAction::SearchChanged`.
    pub query: &'a str,
    /// Счётчик над подвалом: «N из M» при активном фильтре, иначе
    /// «M треков · время» — данные, а не переводимая строка (INV-9): числа
    /// не переводятся, формат задан ключом i18n.
    pub counter: &'a str,
    /// Строки списка: только видимые (INV-10).
    pub rows: &'a [PlaylistRow],
    /// Состояние списка, когда строк нет: плейлист пуст или фильтр ничего
    /// не нашёл (`docs/02-ui-spec.md` §4.2).
    pub empty: EmptyState,
    /// Плотность строк.
    pub density: Density,
    /// Прокрутка: смещение и границы содержимого.
    pub scroll: PlaylistScroll,
    /// Цели навигации с клавиатуры.
    pub nav: PlaylistNav,
    /// Идёт ли обход каталога: на месте значка «добавить» — крестик
    /// «Отмена» (`docs/02-ui-spec.md` §4.2).
    pub scanning: bool,
    /// Открыто ли меню импорта: его показывает значок «добавить» (§7).
    pub import_menu: bool,
    /// Открытое контекстное меню строки; `None` — закрыто (D2).
    pub context_menu: Option<ContextMenuView>,
    /// Открытая карточка «Свойства» трека; `None` — закрыта (D4).
    pub properties: Option<PropertiesView<'a>>,
    /// Открыто подтверждение «Очистить список?» (D4).
    pub clear_confirm: bool,
}

/// Прямоугольник карточки контекстного меню у точки `pos`, прижатый к окну.
///
/// Высота ограничена содержимым и высотой окна: остальное прокручивается.
pub fn context_menu_rect(window: Rect, pos: Pos2) -> Rect {
    let height = CONTEXT_MENU_CONTENT_H.min(window.height().max(0.0));
    let max_left = (window.right() - CONTEXT_MENU_W).max(window.left());
    let max_top = (window.bottom() - height).max(window.top());
    let left = pos.x.clamp(window.left(), max_left);
    let top = pos.y.clamp(window.top(), max_top);
    Rect::from_min_size(Pos2::new(left, top), Vec2::new(CONTEXT_MENU_W, height))
}

/// Прямоугольник карточки «Свойства» по центру окна плейлиста (D4).
pub fn properties_rect(window: Rect) -> Rect {
    dialog_rect(window, PROPERTIES_H)
}

/// Прямоугольник подтверждения «Очистить список?» по центру окна (D4).
pub fn clear_confirm_rect(window: Rect) -> Rect {
    dialog_rect(window, CLEAR_DIALOG_H)
}

/// Прямоугольник модальной карточки: ширина 360 или уже, по центру окна.
fn dialog_rect(window: Rect, height: f32) -> Rect {
    let width = DIALOG_W.min((window.width() - 2.0 * theme::space::MEDIUM).max(0.0));
    let height = height.min(window.height().max(0.0));
    Rect::from_center_size(window.center(), Vec2::new(width, height))
}

/// Прямоугольник кнопки диалога: `slot` считается от правого нижнего угла.
pub fn dialog_button_rect(card: Rect, slot: usize) -> Rect {
    let top = card.bottom() - DIALOG_PAD - DIALOG_BUTTON_H;
    let right = card.right() - DIALOG_PAD;
    let offset = (DIALOG_BUTTON_W + theme::space::BASE) * slot as f32;
    Rect::from_min_size(
        Pos2::new(right - offset - DIALOG_BUTTON_W, top),
        Vec2::new(DIALOG_BUTTON_W, DIALOG_BUTTON_H),
    )
}

/// Нарисовать окно плейлиста.
///
/// Возвращает запрошенное действие: виджет сообщает, политику решает крейт
/// `app` (INV-5). За кадр сообщается одно действие: приоритет у поиска, потом
/// у строк (клик, двойной клик, перетаскивание), потом у клавиатуры, и
/// последним — прокрутка.
pub fn draw(ui: &mut egui::Ui, palette: &Palette, view: &PlaylistView) -> PlaylistAction {
    // Содержимое рисуется ниже титульной полосы: начало области содержимого —
    // `окно.min.y + 29`, а координаты таблицы переводятся как
    // `y_содержимого = y_окна − 29` (C22, дизайн-спека, §6).
    let window = ui.max_rect();
    let origin = Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H);
    let width = window.width();
    let height = window.height();

    let modal = view.properties.is_some() || view.clear_confirm;
    let search = draw_search(
        ui,
        palette,
        view,
        origin,
        height,
        view.context_menu.is_none() && !view.import_menu && !modal,
    );
    // Строки рисует модуль строк: там виртуализация (INV-10), ползунок
    // скроллбара (L-6) и пустое состояние (§4.2) — здесь они не дублируются.
    let rows = playlist_rows::draw_rows(
        ui,
        palette,
        view.rows,
        view.empty,
        view.density,
        origin,
        width,
        height,
        view.scroll,
    );
    let footer = draw_footer(ui, palette, view, origin, width, height);
    // Файлы, брошенные в окно: пути из ввода egui и точка дропа — по
    // указателю над списком (`docs/05-playlist.md` §2).
    let dropped = dropped_files(ui, view, origin, width, height);

    // Клавиатура списка: пока фокус в поле поиска или открыто меню импорта,
    // клавиши списка не перехватываются (`docs/02-ui-spec.md`, §4.1).
    let keys = if search.focused || view.import_menu {
        PlaylistAction::None
    } else {
        keyboard_action(ui, &view.nav)
    };
    let scroll = scroll_action(ui, view, origin, width, height);
    // Модальные карточки «Свойства» и «Очистить список?» рисуются поверх
    // содержимого и перекрывают ввод списка (D4).
    if let Some(properties) = view.properties.as_ref() {
        return draw_properties_dialog(ui, palette, window, properties);
    }
    if view.clear_confirm {
        return draw_clear_confirm_dialog(ui, palette, window);
    }
    // Контекстное меню рисуется поверх содержимого: его пункты регистрируются
    // последними и перехватывают клик раньше строк и подвала (D2).
    let context = view
        .context_menu
        .map(|menu| draw_context_menu(ui, palette, window, menu));

    if let Some(outcome) = context {
        return match outcome {
            ContextOutcome::Action(action) => PlaylistAction::ContextAction(action),
            ContextOutcome::Closed => PlaylistAction::ContextMenuClosed,
            ContextOutcome::Open => PlaylistAction::None,
        };
    }
    // Меню импорта рисуется поверх списка и перехватывает ввод: клик/скролл
    // снаружи и `Esc` закрывают меню, не пропуская клик к строкам позади.
    if view.import_menu {
        return match draw_import_menu(ui, palette, origin, width, height) {
            ImportOutcome::Choice(choice) => PlaylistAction::Import(choice),
            ImportOutcome::Closed => PlaylistAction::MenuClosed,
            ImportOutcome::Open => {
                if let Some(action) = footer {
                    action
                } else {
                    PlaylistAction::None
                }
            }
        };
    }
    if let Some(action) = dropped {
        action
    } else if search.action != PlaylistAction::None {
        search.action
    } else if let Some(id) = rows.activated {
        PlaylistAction::RowActivated { id }
    } else if let Some(context) = rows.context_opened {
        PlaylistAction::ContextMenuOpened {
            id: context.id,
            index: context.index,
            pos: context.pos,
        }
    } else if let Some(click) = rows.clicked {
        PlaylistAction::RowClicked {
            id: click.id,
            index: click.index,
            modifiers: click.modifiers,
        }
    } else if let Some((from, to)) = rows.moved {
        PlaylistAction::RowMoved { from, to }
    } else if keys != PlaylistAction::None {
        keys
    } else if let Some(action) = footer {
        action
    } else if rows.auto_scroll != 0.0 {
        // Автоскролл у края области: скорость — px за кадр (§4.1).
        PlaylistAction::Scrolled {
            delta: rows.auto_scroll,
        }
    } else {
        scroll
    }
}

/// Файлы, брошенные в окно: пути и точка вставки.
///
/// Пути берутся из ввода egui: брошенный каталог приложение разбирает сам
/// (рекурсивный обход), а файлы добавляет как есть.
fn dropped_files(
    ui: &egui::Ui,
    view: &PlaylistView<'_>,
    origin: Pos2,
    width: f32,
    height: f32,
) -> Option<PlaylistAction> {
    let dropped = ui.input(|input| input.raw.dropped_files.clone());
    if dropped.is_empty() {
        return None;
    }
    let paths: Vec<PathBuf> = dropped.into_iter().filter_map(|file| file.path).collect();
    if paths.is_empty() {
        return None;
    }
    let pointer = ui.input(|input| input.pointer.hover_pos());
    let list = playlist_rows::list_rect(origin, width, height);
    let row_height = theme::size::list_row_height(view.density);
    let index = playlist_rows::drop_insert_index(pointer, list, view.scroll, row_height);
    Some(PlaylistAction::FilesDropped { paths, index })
}

/// Клавиатура списка: навигация и команды (спека вехи, §10.3).
///
/// `↑`/`↓` — на строку, `PageUp`/`PageDown` — на экран, `Home`/`End` — в
/// начало и конец, `Enter` — играть выделенное, `Delete` — убрать из списка,
/// `Ctrl+A` — выделить всё, `Ctrl+Z` — отменить.
fn keyboard_action(ui: &egui::Ui, nav: &PlaylistNav) -> PlaylistAction {
    ui.input(|input| {
        // Клавиши достаются окну, в фокусе которого пользователь: иначе
        // стрелки в окне проигрывателя двигали бы выделение плейлиста.
        if !input.focused {
            return PlaylistAction::None;
        }
        // `command` — это `Ctrl` на Windows и Linux и `⌘` на macOS.
        let command = input.modifiers.command && !input.modifiers.shift;
        if input.key_pressed(egui::Key::ArrowUp) {
            return moved(nav.prev);
        }
        if input.key_pressed(egui::Key::ArrowDown) {
            return moved(nav.next);
        }
        if input.key_pressed(egui::Key::PageUp) {
            return moved(nav.page_up);
        }
        if input.key_pressed(egui::Key::PageDown) {
            return moved(nav.page_down);
        }
        if input.key_pressed(egui::Key::Home) {
            return moved(nav.first);
        }
        if input.key_pressed(egui::Key::End) {
            return moved(nav.last);
        }
        if command && input.key_pressed(egui::Key::A) {
            return PlaylistAction::Button(PlaylistButton::SelectAll);
        }
        if command && input.key_pressed(egui::Key::Z) {
            return PlaylistAction::Button(PlaylistButton::Undo);
        }
        if input.key_pressed(egui::Key::Enter) {
            return PlaylistAction::Button(PlaylistButton::Play);
        }
        if input.key_pressed(egui::Key::Delete) {
            return PlaylistAction::Button(PlaylistButton::Remove);
        }
        PlaylistAction::None
    })
}

/// Переместить выделение на строку.
///
/// Двигаться некуда — значит ничего не сообщать: выделение остаётся
/// прежним, а не снимается.
fn moved(id: Option<TrackId>) -> PlaylistAction {
    match id {
        Some(id) => PlaylistAction::SelectionMoved { id: Some(id) },
        None => PlaylistAction::None,
    }
}

/// Колесо над списком: виджет сообщает о прокрутке, решение — в `app`.
///
/// Берётся сглаженная дельта egui (`smooth_scroll_delta`): она размазана по
/// кадрам, поэтому список идёт плавно, без рывков.
///
/// Знак дельты egui: положительная `y` двигает содержимое вниз, поэтому
/// смещение прокрутки уменьшается — как в `egui::ScrollArea`.
fn scroll_action(
    ui: &egui::Ui,
    view: &PlaylistView,
    origin: Pos2,
    width: f32,
    height: f32,
) -> PlaylistAction {
    if view.empty != EmptyState::None {
        return PlaylistAction::None;
    }
    let list = playlist_rows::list_rect(origin, width, height);
    if !ui.rect_contains_pointer(list) {
        return PlaylistAction::None;
    }
    let delta = ui.input(|input| input.smooth_scroll_delta.y);
    if delta == 0.0 {
        return PlaylistAction::None;
    }
    PlaylistAction::Scrolled { delta }
}

/// Поле поиска в подвале (L-4).
///
/// Поле — настоящий ввод egui: фон и иконку рисует виджет, текст правит
/// `TextEdit`. Изменение текста и `Esc` — действие: политику решает крейт
/// `app` (INV-5). Заодно виджет сообщает, в фокусе ли поле: пока фокус в
/// поле, клавиши остаются текстовыми.
fn draw_search(
    ui: &mut egui::Ui,
    palette: &Palette,
    view: &PlaylistView,
    origin: Pos2,
    height: f32,
    interactive: bool,
) -> SearchOutcome {
    let painter = ui.painter();
    // Поле стоит в строке значков подвала (L-4): высота строки — 24 px,
    // как у поля поиска прежней шапки.
    let field = Rect::from_min_max(
        Pos2::new(
            origin.x + SEARCH_LEFT,
            origin.y + height - FOOTER_TOP_OFFSET - theme::TITLE_BAR_H,
        ),
        Pos2::new(
            origin.x + SEARCH_RIGHT,
            origin.y + height - FOOTER_BOTTOM_OFFSET - theme::TITLE_BAR_H,
        ),
    );
    painter.rect_filled(
        field,
        CornerRadius::same(theme::radius::CONTROL as u8),
        theme::to_color32(palette.surface_sunken),
    );
    let center = field.center();
    crate::widgets::icons::draw(
        ui,
        Icon::Search,
        Pos2::new(origin.x + SEARCH_ICON_X, center.y),
        theme::icon::SMALL,
        theme::to_color32(palette.text_muted),
    );
    search_field(ui, palette, view, field, interactive)
}

/// Поле поиска: действие и признак фокуса.
struct SearchOutcome {
    /// Что сделал пользователь в поле.
    action: PlaylistAction,
    /// Фокус в поле: тогда клавиши остаются текстовыми.
    focused: bool,
}

/// Буфер поля поиска.
///
/// Поле — настоящий ввод, а egui правит строку на месте: буфер нужен самому
/// виджету. Источник истины — состояние приложения (INV-5): значение поля
/// приходит в `PlaylistView`, а изменения сообщаются действием.
#[derive(Clone, Debug, Default)]
struct SearchBuffer {
    /// Текст, который правит пользователь.
    text: String,
    /// Значение из состояния на прошлом кадре: расходится с `text` — значит,
    /// поле изменили снаружи (очистка по `Esc`), и буфер надо переписать.
    external: String,
}

/// Ключ буфера поля поиска в памяти egui.
const SEARCH_BUFFER_ID: &str = "playlist.search";

/// Передать клавиатурный фокус полю поиска плейлиста (`Ctrl/⌘+F`).
pub fn request_search_focus(ui: &egui::Ui) {
    let id = ui.id().with(SEARCH_BUFFER_ID);
    ui.memory_mut(|memory| memory.request_focus(id));
}

/// Поле ввода запроса (L-1).
///
/// `TextEdit` без рамки: фон и иконку рисует виджет. Значение поля приходит
/// из состояния (`PlaylistView::query`), а правка сообщается действием
/// `PlaylistAction::SearchChanged` — политику решает крейт `app` (INV-5).
///
/// `Esc` очищает поле: список возвращается целиком (спека вехи §6).
fn search_field(
    ui: &mut egui::Ui,
    palette: &Palette,
    view: &PlaylistView,
    field: Rect,
    interactive: bool,
) -> SearchOutcome {
    let id = ui.id().with(SEARCH_BUFFER_ID);
    let mut buffer = ui
        .data_mut(|data| data.get_temp::<SearchBuffer>(id))
        .unwrap_or_default();
    if buffer.external != view.query {
        // Поле изменили снаружи: значение из состояния — источник истины.
        buffer.text = view.query.to_owned();
        buffer.external = view.query.to_owned();
    }

    // Текст начинается правее иконки (L-1): `x 36`.
    let text_rect = Rect::from_min_max(
        Pos2::new(field.left() + SEARCH_TEXT_X - SEARCH_LEFT, field.top()),
        Pos2::new(field.right(), field.bottom()),
    );
    let mut text = buffer.text.clone();
    let output = ui
        .scope_builder(egui::UiBuilder::new().max_rect(text_rect), |ui| {
            // Плейсхолдер — `textMuted` (L-1). egui берёт цвет подсказки из
            // визуалов, поэтому он задаётся токеном палитры (INV-1).
            ui.visuals_mut().weak_text_color = Some(theme::to_color32(palette.text_muted));
            egui::TextEdit::singleline(&mut text)
                .id(id)
                .hint_text(i18n::t("window.playlist.search"))
                .font(egui::FontSelection::FontId(
                    body_font(TypeScale::footnote()),
                ))
                .hint_text_font(egui::FontSelection::FontId(
                    body_font(TypeScale::footnote()),
                ))
                .text_color(theme::to_color32(palette.text_secondary))
                .frame(false)
                .margin(egui::Margin::ZERO)
                .horizontal_align(egui::Align::LEFT)
                .vertical_align(egui::Align::Center)
                .desired_width(text_rect.width())
                .min_size(text_rect.size())
                .interactive(interactive)
                .show(ui)
        })
        .inner;

    if !interactive {
        ui.data_mut(|data| data.insert_temp(id, buffer));
        return SearchOutcome {
            action: PlaylistAction::None,
            focused: false,
        };
    }
    let mut action = PlaylistAction::None;
    // Фокус в поле: пока он есть, клавиши списка не перехватываются.
    let mut focused = output.response.has_focus();
    if text != buffer.text {
        buffer.text = text.clone();
        action = PlaylistAction::SearchChanged { text };
    } else if ui.input(|input| input.key_pressed(egui::Key::Escape) && input.focused)
        && (focused || ui.memory(|memory| memory.had_focus_last_frame(id)))
    {
        // `Esc` очищает поле и возвращает полный список (спека вехи §6).
        //
        // egui сам снимает фокус с поля по `Esc` в начале кадра, поэтому
        // «был ли фокус» проверяется по прошлому кадру: нажатие пришло
        // в поле, если в прошлом кадре оно было сфокусировано.
        buffer.text.clear();
        focused = ui.memory(|memory| memory.had_focus_last_frame(id));
        action = PlaylistAction::SearchChanged {
            text: String::new(),
        };
    }
    ui.data_mut(|data| data.insert_temp(id, buffer));
    SearchOutcome { action, focused }
}

/// Подвал: разделитель, счётчик, значки действий (L-2…L-5).
///
/// Значки кликабельны: «добавить» открывает меню импорта (а во время
/// сканирования на этом месте — крестик «Отмена», `docs/02-ui-spec.md` §4.2),
/// «удалить» убирает выделенное, «выделить всё» выделяет все треки. Виджет
/// сообщает о нажатии, политику решает крейт `app` (INV-5).
fn draw_footer(
    ui: &egui::Ui,
    palette: &Palette,
    view: &PlaylistView<'_>,
    origin: Pos2,
    width: f32,
    height: f32,
) -> Option<PlaylistAction> {
    let painter = ui.painter();
    let divider_y = origin.y + height - FOOTER_DIVIDER_OFFSET - theme::TITLE_BAR_H;
    painter.hline(
        egui::emath::Rangef::new(origin.x + DIVIDER_INSET, origin.x + width - DIVIDER_INSET),
        divider_y,
        egui::Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.divider)),
    );

    // Счётчик — над подвалом по центру окна (L-3): строка данных
    // (`view.counter`), а не переводимая строка (INV-9).
    painter.text(
        Pos2::new(
            origin.x + width / 2.0,
            origin.y + height - COUNTER_BOTTOM_OFFSET - theme::TITLE_BAR_H,
        ),
        Align2::CENTER_CENTER,
        view.counter,
        mono_font(TypeScale::mono_caption()),
        theme::to_color32(palette.text_muted),
    );

    let top = origin.y + height - FOOTER_TOP_OFFSET - theme::TITLE_BAR_H;
    let bottom = origin.y + height - FOOTER_BOTTOM_OFFSET - theme::TITLE_BAR_H;
    // Во время сканирования на месте значка «добавить» — крестик (§4.2).
    // Действие у значка одно: приложение решает по состоянию обхода —
    // отменить обход или открыть меню импорта.
    let add_icon = if view.scanning {
        Icon::Close
    } else {
        Icon::Plus
    };
    let mut pressed = None;
    for (right_offset, icon, button) in [
        (BUTTON_ADD_RIGHT_OFFSET, add_icon, PlaylistButton::Add),
        (
            BUTTON_REMOVE_RIGHT_OFFSET,
            Icon::Minus,
            PlaylistButton::Remove,
        ),
        (
            BUTTON_ALL_RIGHT_OFFSET,
            Icon::SelectAll,
            PlaylistButton::All,
        ),
    ] {
        let rect = Rect::from_min_max(
            Pos2::new(origin.x + width - right_offset - BUTTON_SIZE, top),
            Pos2::new(origin.x + width - right_offset, bottom),
        );
        crate::widgets::icons::draw(
            ui,
            icon,
            rect.center(),
            theme::icon::MEDIUM,
            theme::to_color32(palette.text_secondary),
        );
        let response = ui.interact(
            rect,
            ui.id().with(("playlist.button", button)),
            egui::Sense::click(),
        );
        if response.clicked() && pressed.is_none() {
            pressed = Some(button);
        }
    }

    pressed.map(PlaylistAction::Button)
}

/// Исход кадра с открытым меню импорта.
enum ImportOutcome {
    /// Выбран пункт меню.
    Choice(ImportChoice),
    /// Меню закрыто (`Esc`, клик или прокрутка снаружи).
    Closed,
    /// Меню остаётся открытым.
    Open,
}

/// Исход кадра с открытым контекстным меню.
enum ContextOutcome {
    /// Выбран пункт меню.
    Action(ContextAction),
    /// Меню закрыто: `Esc`, клик вне, прокрутка или перетаскивание.
    Closed,
    /// Меню остаётся открытым.
    Open,
}

/// Пункт контекстного меню: действие или разделитель.
enum ContextItem {
    /// Кликабельный пункт.
    Action {
        /// Ключ i18n подписи.
        key: &'static str,
        /// Действие, которое сообщает виджет.
        action: ContextAction,
        /// Доступен ли пункт.
        enabled: bool,
    },
    /// Разделитель групп.
    Separator,
}

/// Пункты контекстного меню строки в порядке D2/§7.
fn context_items(view: &ContextMenuView) -> Vec<ContextItem> {
    vec![
        ContextItem::Action {
            key: "window.playlist.context.play",
            action: ContextAction::Play,
            enabled: view.can_play,
        },
        ContextItem::Action {
            key: "window.playlist.context.play_next",
            action: ContextAction::PlayNext,
            enabled: view.can_play && view.can_play_next,
        },
        ContextItem::Separator,
        ContextItem::Action {
            key: "window.playlist.context.reveal",
            action: ContextAction::Reveal,
            enabled: true,
        },
        ContextItem::Action {
            key: "window.playlist.context.properties",
            action: ContextAction::Properties,
            enabled: true,
        },
        ContextItem::Action {
            key: "window.playlist.context.copy_path",
            action: ContextAction::CopyPath,
            enabled: true,
        },
        ContextItem::Separator,
        ContextItem::Action {
            key: "window.playlist.context.remove",
            action: ContextAction::Remove,
            enabled: view.can_remove,
        },
        ContextItem::Action {
            key: "window.playlist.context.clear_list",
            action: ContextAction::ClearList,
            enabled: view.can_clear,
        },
    ]
}

/// Затемнить содержимое окна под модальной карточкой (D4).
fn draw_modal_backdrop(ui: &egui::Ui, palette: &Palette, window: Rect) {
    ui.painter().rect_filled(
        window,
        CornerRadius::ZERO,
        theme::to_color32_alpha(palette.surface, 0.6),
    );
}

/// Карточка модального диалога: фон, рамка и радиус 6 (D4).
fn draw_dialog_card(ui: &egui::Ui, palette: &Palette, card: Rect) {
    let radius = CornerRadius::same(theme::radius::DIALOG as u8);
    let painter = ui.painter();
    painter.rect_filled(card, radius, theme::to_color32(palette.card_surface));
    painter.rect_stroke(
        card,
        radius,
        egui::Stroke::new(
            theme::stroke::HAIRLINE,
            theme::to_color32(palette.card_border),
        ),
        egui::StrokeKind::Inside,
    );
}

/// Основная кнопка диалога: заливка `accent`, текст `on_accent`.
fn dialog_primary_button(
    ui: &egui::Ui,
    palette: &Palette,
    rect: Rect,
    key: &str,
    id: egui::Id,
) -> bool {
    let response = ui.interact(rect, id, egui::Sense::click());
    let radius = CornerRadius::same(theme::radius::CONTROL as u8);
    ui.painter()
        .rect_filled(rect, radius, theme::to_color32(palette.accent));
    draw_tracked(
        ui,
        rect.center(),
        Align2::CENTER_CENTER,
        &i18n::t(key),
        bold_font(TypeScale::caption()),
        theme::to_color32(palette.on_accent),
        theme::CAPTION_TRACKING,
    );
    response.clicked()
}

/// Вторичная кнопка диалога: рамка `border`, текст `text_secondary`.
fn dialog_secondary_button(
    ui: &egui::Ui,
    palette: &Palette,
    rect: Rect,
    key: &str,
    id: egui::Id,
) -> bool {
    let response = ui.interact(rect, id, egui::Sense::click());
    let radius = CornerRadius::same(theme::radius::CONTROL as u8);
    ui.painter().rect_stroke(
        rect,
        radius,
        egui::Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.border)),
        egui::StrokeKind::Inside,
    );
    draw_tracked(
        ui,
        rect.center(),
        Align2::CENTER_CENTER,
        &i18n::t(key),
        bold_font(TypeScale::caption()),
        theme::to_color32(palette.text_secondary),
        theme::CAPTION_TRACKING,
    );
    response.clicked()
}

/// Ключ i18n подписи состояния файла (D4).
fn track_state_key(state: TrackState) -> &'static str {
    match state {
        TrackState::Ok => "window.playlist.properties.state_ok",
        TrackState::Missing => "window.playlist.properties.state_missing",
        TrackState::Unsupported => "window.playlist.properties.state_unsupported",
        TrackState::Unknown => "window.playlist.properties.state_unknown",
    }
}

/// Модальная карточка «Свойства» трека (D4).
fn draw_properties_dialog(
    ui: &mut egui::Ui,
    palette: &Palette,
    window: Rect,
    view: &PropertiesView<'_>,
) -> PlaylistAction {
    draw_modal_backdrop(ui, palette, window);
    let card = properties_rect(window);
    draw_dialog_card(ui, palette, card);

    let painter = ui.painter();
    painter.text(
        Pos2::new(
            card.left() + DIALOG_PAD,
            card.top() + DIALOG_PAD + theme::space::BASE,
        ),
        Align2::LEFT_CENTER,
        i18n::t("window.playlist.properties.title"),
        bold_font(TypeScale::footnote()),
        theme::to_color32(palette.text_primary),
    );
    let rows = [
        ("window.playlist.properties.name", view.title.to_owned()),
        ("window.playlist.properties.artist", view.artist.to_owned()),
        ("window.playlist.properties.album", view.album.to_owned()),
        (
            "window.playlist.properties.duration",
            view.duration.to_owned(),
        ),
        ("window.playlist.properties.path", view.path.to_owned()),
        (
            "window.playlist.properties.state",
            i18n::t(track_state_key(view.state)),
        ),
    ];
    let close = dialog_button_rect(card, 0);
    let row_top = card.top() + DIALOG_PAD + PROPERTIES_TITLE_H;
    let rows_bottom = (close.top() - theme::space::BASE).max(row_top);
    let rows_area = Rect::from_min_max(
        Pos2::new(card.left() + DIALOG_PAD, row_top),
        Pos2::new(card.right() - DIALOG_PAD, rows_bottom),
    );
    // При минимальной высоте окна плейлиста (`PLAYLIST_MIN_H = 200 px`) 6 строк
    // не помещаются целиком над кнопкой «Закрыть»: прокручиваем и обрезаем
    // их внутри `rows_area`, чтобы кнопка не перекрывала текст.
    ui.scope_builder(egui::UiBuilder::new().max_rect(rows_area), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("playlist.properties.rows")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let row_w = rows_area.width().max(0.0);
                let value_offset = (PROPERTIES_VALUE_X - DIALOG_PAD).max(0.0);
                for (label_key, value) in &rows {
                    let (row_rect, _) = ui.allocate_exact_size(
                        Vec2::new(row_w, PROPERTIES_ROW_H),
                        egui::Sense::hover(),
                    );
                    let y = row_rect.center().y;
                    ui.painter().text(
                        Pos2::new(row_rect.left(), y),
                        Align2::LEFT_CENTER,
                        i18n::t(label_key),
                        body_font(TypeScale::caption()),
                        theme::to_color32(palette.text_muted),
                    );
                    let value_x = row_rect.left() + value_offset;
                    let max_width = (row_rect.right() - value_x).max(0.0);
                    draw_truncated(
                        ui,
                        Pos2::new(value_x, y),
                        Align2::LEFT_CENTER,
                        value,
                        body_font(TypeScale::body_small()),
                        theme::to_color32(palette.text_primary),
                        max_width,
                    );
                }
            });
    });

    let closed = dialog_primary_button(
        ui,
        palette,
        close,
        "window.playlist.properties.close",
        ui.id().with("playlist.properties.close"),
    );
    if closed || ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        PlaylistAction::CloseProperties
    } else {
        PlaylistAction::None
    }
}

/// Модальное подтверждение «Очистить список?» (D4).
fn draw_clear_confirm_dialog(ui: &mut egui::Ui, palette: &Palette, window: Rect) -> PlaylistAction {
    draw_modal_backdrop(ui, palette, window);
    let card = clear_confirm_rect(window);
    draw_dialog_card(ui, palette, card);

    let painter = ui.painter();
    painter.text(
        Pos2::new(
            card.left() + DIALOG_PAD,
            card.top() + DIALOG_PAD + theme::space::BASE,
        ),
        Align2::LEFT_CENTER,
        i18n::t("window.playlist.clear.title"),
        bold_font(TypeScale::footnote()),
        theme::to_color32(palette.text_primary),
    );
    painter.text(
        Pos2::new(
            card.left() + DIALOG_PAD,
            card.top() + DIALOG_PAD + theme::space::XLARGE + theme::space::BASE,
        ),
        Align2::LEFT_CENTER,
        i18n::t("window.playlist.clear.prompt"),
        body_font(TypeScale::footnote()),
        theme::to_color32(palette.text_secondary),
    );

    let confirm = dialog_button_rect(card, 0);
    let cancel = dialog_button_rect(card, 1);
    let confirmed = dialog_primary_button(
        ui,
        palette,
        confirm,
        "window.playlist.clear.confirm",
        ui.id().with("playlist.clear.confirm"),
    );
    let cancelled = dialog_secondary_button(
        ui,
        palette,
        cancel,
        "window.playlist.clear.cancel",
        ui.id().with("playlist.clear.cancel"),
    );
    if confirmed {
        PlaylistAction::ClearConfirmed
    } else if cancelled || ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        PlaylistAction::ClearCancelled
    } else {
        PlaylistAction::None
    }
}

/// Контекстное меню строки: карточка у курсора (D2).
fn draw_context_menu(
    ui: &mut egui::Ui,
    palette: &Palette,
    window: Rect,
    view: ContextMenuView,
) -> ContextOutcome {
    let card = context_menu_rect(window, view.pos);
    let radius = CornerRadius::same(theme::radius::DIALOG as u8);
    ui.painter()
        .rect_filled(card, radius, theme::to_color32(palette.card_surface));

    let items = context_items(&view);
    let inner = card.shrink(theme::stroke::HAIRLINE);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child.set_clip_rect(inner);
    child.spacing_mut().item_spacing = Vec2::ZERO;

    let mut chosen = None;
    egui::ScrollArea::vertical()
        .id_salt("playlist.context.menu")
        .max_height(inner.height())
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let width = ui.available_width();
            for item in &items {
                match item {
                    ContextItem::Separator => {
                        let (separator, _) = ui.allocate_exact_size(
                            Vec2::new(width, CONTEXT_MENU_SEPARATOR_H),
                            egui::Sense::hover(),
                        );
                        let line = Rect::from_min_max(
                            Pos2::new(
                                separator.left() + CONTEXT_MENU_PAD,
                                separator.center().y - theme::stroke::HAIRLINE / 2.0,
                            ),
                            Pos2::new(
                                separator.right() - CONTEXT_MENU_PAD,
                                separator.center().y + theme::stroke::HAIRLINE / 2.0,
                            ),
                        );
                        ui.painter().rect_filled(
                            line,
                            CornerRadius::ZERO,
                            theme::to_color32(palette.divider),
                        );
                    }
                    ContextItem::Action {
                        key,
                        action,
                        enabled,
                    } => {
                        let sense = if *enabled {
                            egui::Sense::click()
                        } else {
                            egui::Sense::hover()
                        };
                        let (rect, response) =
                            ui.allocate_exact_size(Vec2::new(width, CONTEXT_MENU_ITEM_H), sense);
                        if *enabled && response.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::ZERO,
                                theme::to_color32(palette.card_surface_muted),
                            );
                        }
                        let color = if *enabled {
                            palette.text_primary
                        } else {
                            palette.text_muted
                        };
                        ui.painter().text(
                            rect.left_center() + Vec2::new(CONTEXT_MENU_PAD, 0.0),
                            Align2::LEFT_CENTER,
                            i18n::t(key),
                            body_font(TypeScale::body_small()),
                            theme::to_color32(color),
                        );
                        if *enabled && response.clicked() {
                            chosen = Some(*action);
                        }
                    }
                }
            }
        });

    ui.painter().rect_stroke(
        card,
        radius,
        egui::Stroke::new(
            theme::stroke::HAIRLINE,
            theme::to_color32(palette.card_border),
        ),
        egui::StrokeKind::Inside,
    );

    if let Some(action) = chosen {
        return ContextOutcome::Action(action);
    }
    let (pointer, escape, scroll, dragging) = ui.input(|input| {
        (
            input.pointer.interact_pos().or(input.pointer.hover_pos()),
            input.key_pressed(egui::Key::Escape),
            input.raw_scroll_delta.y != 0.0 || input.smooth_scroll_delta.y != 0.0,
            input.pointer.is_decidedly_dragging(),
        )
    });
    if escape {
        return ContextOutcome::Closed;
    }
    if let Some(pointer) = pointer {
        if (scroll || dragging) && !card.contains(pointer) {
            return ContextOutcome::Closed;
        }
        let clicked =
            ui.input(|input| input.pointer.primary_clicked() || input.pointer.secondary_clicked());
        if clicked && !card.contains(pointer) {
            return ContextOutcome::Closed;
        }
    }
    ContextOutcome::Open
}

/// Меню импорта: «Файлы…» и «Папка…» (§7).
///
/// Карточка стоит над значком «добавить», у правого края окна с полем 12 px:
/// при узком окне она не выходит за поле. Пункты кликабельны: виджет
/// сообщает, что выбрали, политику решает крейт `app` (INV-5).
fn draw_import_menu(
    ui: &egui::Ui,
    palette: &Palette,
    origin: Pos2,
    width: f32,
    height: f32,
) -> ImportOutcome {
    let painter = ui.painter();
    let right = origin.x + width - theme::space::MEDIUM;
    let left = right - IMPORT_MENU_W;
    let bottom = origin.y + height - FOOTER_TOP_OFFSET - IMPORT_MENU_GAP - theme::TITLE_BAR_H;
    let top = bottom - IMPORT_MENU_ITEM_H * 2.0;
    let card = Rect::from_min_max(Pos2::new(left, top), Pos2::new(right, bottom));
    painter.rect_filled(
        card,
        CornerRadius::same(theme::radius::DIALOG as u8),
        theme::to_color32(palette.card_surface),
    );
    painter.rect_stroke(
        card,
        CornerRadius::same(theme::radius::DIALOG as u8),
        egui::Stroke::new(
            theme::stroke::HAIRLINE,
            theme::to_color32(palette.card_border),
        ),
        egui::StrokeKind::Inside,
    );
    let mut chosen = None;
    for (index, (key, choice)) in [
        ("window.playlist.import.files", ImportChoice::Files),
        ("window.playlist.import.folder", ImportChoice::Folder),
    ]
    .into_iter()
    .enumerate()
    {
        let item_top = top + IMPORT_MENU_ITEM_H * index as f32;
        let item = Rect::from_min_max(
            Pos2::new(left, item_top),
            Pos2::new(left + IMPORT_MENU_W, item_top + IMPORT_MENU_ITEM_H),
        );
        painter.text(
            item.left_top() + Vec2::new(IMPORT_MENU_PAD, IMPORT_MENU_ITEM_H / 2.0),
            Align2::LEFT_CENTER,
            i18n::t(key),
            body_font(TypeScale::body_small()),
            theme::to_color32(palette.text_primary),
        );
        let response = ui.interact(
            item,
            ui.id().with(("playlist.import", choice)),
            egui::Sense::click(),
        );
        if response.clicked() {
            chosen = Some(choice);
        }
    }
    if let Some(choice) = chosen {
        return ImportOutcome::Choice(choice);
    }
    let add_top = origin.y + height - FOOTER_TOP_OFFSET - theme::TITLE_BAR_H;
    let add_bottom = origin.y + height - FOOTER_BOTTOM_OFFSET - theme::TITLE_BAR_H;
    let add_button = Rect::from_min_max(
        Pos2::new(
            origin.x + width - BUTTON_ADD_RIGHT_OFFSET - BUTTON_SIZE,
            add_top,
        ),
        Pos2::new(origin.x + width - BUTTON_ADD_RIGHT_OFFSET, add_bottom),
    );
    let (pointer, escape, scroll, clicked) = ui.input(|input| {
        (
            input.pointer.interact_pos().or(input.pointer.hover_pos()),
            input.key_pressed(egui::Key::Escape),
            input.raw_scroll_delta.y != 0.0 || input.smooth_scroll_delta.y != 0.0,
            input.pointer.primary_clicked() || input.pointer.secondary_clicked(),
        )
    });
    if escape {
        return ImportOutcome::Closed;
    }
    if let Some(pointer) = pointer {
        if scroll && !card.contains(pointer) {
            return ImportOutcome::Closed;
        }
        if clicked && !card.contains(pointer) && !add_button.contains(pointer) {
            return ImportOutcome::Closed;
        }
    }
    ImportOutcome::Open
}
