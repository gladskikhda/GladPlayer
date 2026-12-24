//! Строки плейлиста: модель строки, виртуализация, скроллбар и пустое
//! состояние.
//!
//! Виджет рисует только видимые строки (INV-10): диапазон строк считает
//! приложение чистой функцией `visible_range`, а виджет по тому же диапазону
//! ограничивает число нарисованных строк — даже если ему передали весь
//! список. Лишнее обрезается ещё и по клип-ректу области списка.
//! Смещение прокрутки приходит из состояния приложения (INV-5): виджет не
//! хранит прокрутку у себя — он рисует по переданному смещению и сообщает о
//! прокрутке действием.

use std::ops::Range;

use egui::{Align2, CornerRadius, Modifiers, Pos2, Rect, Vec2};
use gladplayer_library::{TrackId, TrackState};

use crate::theme::{self, Palette, TypeScale, body_font, bold_font, mono_font};
use crate::widgets::text::draw_truncated_in;
use crate::{Density, i18n};

/// Строки списка: верх первой строки (L-1).
///
/// Шапки над списком нет (M5-R10): список начинается сразу под титульной
/// полосой, с зазором 2 px, чтобы фон выделения первой строки не прилипал
/// к разделителю титула.
pub const ROWS_TOP: f32 = 31.0;
/// Метка играющего трека: левая граница (§4.1).
pub const ROW_MARKER_LEFT: f32 = 6.0;
/// Метка играющего трека: правая граница (§4.1).
pub const ROW_MARKER_RIGHT: f32 = 8.0;
/// Радиус метки играющего трека, px.
pub const ROW_MARKER_RADIUS: u8 = theme::radius::TINY as u8;
/// Номер строки: правый край (§4.1).
pub const ROW_NUMBER_X: f32 = 30.0;
/// Строка 1 и строка 2: x (§4.1).
pub const ROW_TITLE_X: f32 = 48.0;
/// Длительность строки: отступ от правого края окна (§4.1).
pub const ROW_DURATION_RIGHT_OFFSET: f32 = 14.0;
/// Центр строки 1 от верха строки (§4.1): блок «строка 1 + строка 2»
/// центрирован по высоте строки, поэтому смещения симметричны относительно
/// середины — минус и плюс.
pub const ROW_LINE1_CENTER_OFFSET: f32 = 7.0;
/// Центр строки 2 (альбом) от верха строки (§4.1).
pub const ROW_LINE2_CENTER_OFFSET: f32 = 8.0;
/// Нижний резерв области списка: разделитель подвала на `y = h - 50` (L-2).
///
/// Подвал двухъярусный (M5-R10): счётчик над строкой поиска и значков.
pub const FOOTER_RESERVE: f32 = 50.0;

/// Число строк запаса сверху и снизу.
///
/// `docs/02-ui-spec.md`, §4.2: «в кадре только видимые + 2 строки запаса».
pub const ROW_OVERSCAN: usize = 2;

/// Ширина ползунка скроллбара, px (L-10).
pub const SCROLLBAR_WIDTH: f32 = 3.0;
/// Минимальная длина ползунка скроллбара, px (L-10).
pub const SCROLLBAR_MIN_LENGTH: f32 = 24.0;

/// Внутренний отступ фона выделенной строки, px.
const ROW_INSET: f32 = theme::space::TINY;
/// Половина высоты метки играющего трека, px (высота 14, §4.1).
const MARKER_HALF_H: f32 = 7.0;
/// Смещение подсказки пустого состояния от центра области, px.
const EMPTY_HINT_OFFSET: f32 = 18.0;

/// Зона автоскролла у края области списка, px (`docs/02-ui-spec.md`, §4.1).
///
/// У края указатель ведёт список сам: прокрутка идёт, пока строку тянут.
pub const AUTOSCROLL_ZONE: f32 = 20.0;
/// Скорость автоскролла, px за кадр (`docs/02-ui-spec.md`, §4.1).
pub const AUTOSCROLL_SPEED: f32 = 8.0;

/// Прокрутка списка: смещение и границы содержимого.
///
/// Смещение живёт в состоянии приложения (INV-5): виджет не хранит
/// прокрутку у себя — он рисует по переданному смещению и сообщает о
/// прокрутке действием.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlaylistScroll {
    /// Смещение от начала содержимого, px.
    pub offset: f32,
    /// Число строк в содержимом (полный видимый список).
    pub total_rows: usize,
    /// Индекс первой строки среза `rows` в содержимом.
    pub first_row: usize,
}

/// Состояние списка, когда строк нет.
///
/// Плейлист пуст и фильтр без результатов — разные состояния: в первом
/// список ждёт файлов, во втором запрос ничего не нашёл
/// (`docs/02-ui-spec.md` §4.2). Поэтому это перечисление, а не флаг.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EmptyState {
    /// Строки есть.
    #[default]
    None,
    /// Плейлист пуст целиком.
    Empty,
    /// Фильтр активен, но ничего не найдено.
    NoResults,
}

/// Диапазон строк, которые рисуются: видимые плюс запас.
///
/// Чистая функция: диапазон строк считает приложение, а виджет по этому же
/// диапазону ограничивает число нарисованных строк — INV-10 запрещает цикл
/// «по всем трекам» в отрисовке. Лишнее обрезается ещё и по клип-ректу
/// области списка.
///
/// `scroll_y` — смещение прокрутки от начала содержимого, px
/// (`docs/05-playlist.md`, §4): `first = floor(scroll_y / row_h)`,
/// `count = ceil(viewport_h / row_h) + 2`. Диапазон всегда в пределах
/// `0..rows`: смещение за пределами содержимого даёт пустой диапазон, а не
/// выход за список.
pub fn visible_range(
    rows: usize,
    row_height: f32,
    list_height: f32,
    scroll_y: f32,
) -> Range<usize> {
    if rows == 0
        || !row_height.is_finite()
        || !list_height.is_finite()
        || !scroll_y.is_finite()
        || row_height <= 0.0
        || list_height <= 0.0
    {
        return 0..0;
    }
    let scroll_y = scroll_y.max(0.0);
    let first = (scroll_y / row_height).floor() as usize;
    let visible = (list_height / row_height).ceil() as usize;
    let count = visible.saturating_add(ROW_OVERSCAN);
    let start = first.min(rows);
    let end = start.saturating_add(count).min(rows);
    start..end
}

/// Предельная ширина строки 1 до колонки длительности, px.
///
/// Колонка длительности прижата к правому краю: её отступ
/// `ROW_DURATION_RIGHT_OFFSET` и резерв под текст длительности
/// (`XLARGE + BASE`, 32 px).
pub fn title_max_width(width: f32) -> f32 {
    (width - ROW_TITLE_X - ROW_DURATION_RIGHT_OFFSET - theme::space::XLARGE - theme::space::BASE)
        .max(0.0)
}

/// Предельная ширина строки 2 (альбом) до поля окна, px.
///
/// Справа на строке 2 ничего нет, поэтому альбом идёт до правого поля окна
/// (`MEDIUM`, 12 px).
pub fn album_max_width(width: f32) -> f32 {
    (width - ROW_TITLE_X - theme::space::MEDIUM).max(0.0)
}

/// Смещение базовой линии текста от вертикального центра его галереи, px.
///
/// egui центрирует галерею по полной высоте строки (ascent+descent), а
/// базовая линия у разных шрифтов сидит на разной высоте: у моно-шрифта
/// иначе, чем у пропорционального. Номер и длительность выравниваются по
/// базовой линии строки 1 (`docs/02-ui-spec.md` §4.1, M5-R11) — виджету
/// нужна именно эта величина, а не центр строки-бокса.
pub fn baseline_offset(fonts: &egui::text::Fonts, text: &str, font: egui::FontId) -> f32 {
    let galley = fonts.layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE);
    let Some(row) = galley.rows.first() else {
        return 0.0;
    };
    let Some(glyph) = row.glyphs.first() else {
        return 0.0;
    };
    let baseline = row.pos.y + glyph.pos.y;
    baseline - galley.rect.height() / 2.0
}

/// Высота области списка в окне высотой `height`, px.
///
/// Область списка — от `ROWS_TOP` до разделителя подвала. Формула одна на
/// виджет и приложение: иначе диапазон строк и ползунок скроллбара считались
/// бы по разным высотам.
pub fn list_height(height: f32) -> f32 {
    height - FOOTER_RESERVE - ROWS_TOP
}

/// Прямоугольник области списка в координатах содержимого окна.
///
/// `origin` — начало координат содержимого (под титульной полосой), поэтому
/// координаты таблицы переводятся один раз, как `y - theme::TITLE_BAR_H`
/// (C22).
pub fn list_rect(origin: Pos2, width: f32, height: f32) -> Rect {
    Rect::from_min_max(
        Pos2::new(origin.x, origin.y + ROWS_TOP - theme::TITLE_BAR_H),
        Pos2::new(
            origin.x + width,
            origin.y + height - FOOTER_RESERVE - theme::TITLE_BAR_H,
        ),
    )
}

/// Прямоугольник ползунка скроллбара (L-10).
///
/// `None`, когда прокручивать нечего: содержимое помещается в область.
///
/// Длина ползунка пропорциональна видимой доле содержимого, но не короче
/// `SCROLLBAR_MIN_LENGTH`; положение — по смещению. Трека нет: рисуется
/// только ползунок.
pub fn scrollbar_thumb(list: Rect, content_height: f32, offset: f32) -> Option<Rect> {
    let viewport = list.height();
    if !viewport.is_finite()
        || !content_height.is_finite()
        || !offset.is_finite()
        || viewport <= 0.0
        || content_height <= viewport
    {
        return None;
    }
    let length = (viewport * viewport / content_height)
        .max(SCROLLBAR_MIN_LENGTH)
        .min(viewport);
    let max_offset = content_height - viewport;
    let progress = (offset / max_offset).clamp(0.0, 1.0);
    let top = list.top() + (viewport - length) * progress;
    // Ползунок у правого края окна (L-10). Отступ на толщину рамки окна:
    // рамка рисуется последней и закрыла бы внешний пиксель полоски.
    let right = list.right() - theme::stroke::HAIRLINE;
    Some(Rect::from_min_max(
        Pos2::new(right - SCROLLBAR_WIDTH, top),
        Pos2::new(right, top + length),
    ))
}

/// Клик по строке: трек, его номер в видимом списке и клавиши-модификаторы.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowClick {
    /// Трек, по которому кликнули.
    pub id: TrackId,
    /// Номер строки в видимом списке.
    pub index: u32,
    /// Клавиши-модификаторы в момент клика.
    pub modifiers: Modifiers,
}

/// Правый клик по строке: трек, номер в видимом списке и точка окна (D2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowContext {
    /// Трек, на котором открыли меню.
    pub id: TrackId,
    /// Номер строки в видимом списке.
    pub index: u32,
    /// Точка указателя в координатах окна.
    pub pos: Pos2,
}

/// Что виджет сообщил о взаимодействии со строками.
///
/// Виджет только сообщает: правила выделения, перестановку и автоскролл
/// решает крейт `app` (INV-5).
#[derive(Clone, Copy, Debug, Default)]
pub struct RowsInteraction {
    /// Клик по строке: выделение.
    pub clicked: Option<RowClick>,
    /// Правый клик по строке: открыть контекстное меню (D2).
    pub context_opened: Option<RowContext>,
    /// Двойной клик: играть трек.
    pub activated: Option<TrackId>,
    /// Строку перетащили на новое место: откуда и куда (в видимом срезе).
    pub moved: Option<(u32, u32)>,
    /// Автоскролл у края области: дельта колеса, px.
    pub auto_scroll: f32,
}

/// Строка плейлиста.
#[derive(Clone, Debug)]
pub struct PlaylistRow {
    /// Трек строки: по нему виджет сообщает о клике.
    pub id: TrackId,
    /// Порядковый номер.
    pub number: u32,
    /// Строка 1: «Исполнитель — Название»; без исполнителя — название.
    ///
    /// Составляет приложение: строки интерфейса — через i18n (INV-9),
    /// виджет рисует готовый текст.
    pub title: String,
    /// Строка 2: альбом; `None` — не рисуется (пустое поле, §4.1).
    pub album: Option<String>,
    /// Длительность; `None` — файл недоступен.
    pub duration: Option<String>,
    /// Состояние файла: по нему виджет выбирает подпись (`Missing` —
    /// «нет файла», `Unsupported` — «не поддерживается»).
    pub state: TrackState,
    /// Играет ли трек.
    pub playing: bool,
    /// Выделена ли строка.
    pub selected: bool,
}

/// Нарисовать строки списка и ползунок скроллбара.
///
/// Начало координат — верх области содержимого (ниже титульной полосы);
/// координаты таблицы переводятся как `y - theme::TITLE_BAR_H` (C22).
/// Ширина и высота — размеры окна: правые колонки считаются от правого края,
/// потому что окно ресайзится.
///
/// `rows` — срез строк, который готовит приложение; виджет сам ограничивает
/// число нарисованных строк (INV-10), `scroll` — смещение прокрутки и
/// границы содержимого: по ним считается положение строк и ползунка.
/// `empty` — состояние списка, когда строк нет: плейлист пуст или фильтр
/// ничего не нашёл (`docs/02-ui-spec.md` §4.2).
///
/// Возвращает interaction: клик, двойной клик, перетаскивание и автоскролл —
/// виджет только сообщает, политику решает крейт `app` (INV-5).
// Линт отключён намеренно: модуль не зависит от модели окна (модель появится
// в задаче 8b), поэтому данные приходят отдельными аргументами.
#[allow(clippy::too_many_arguments)]
pub fn draw_rows(
    ui: &egui::Ui,
    palette: &Palette,
    rows: &[PlaylistRow],
    empty: EmptyState,
    density: Density,
    origin: Pos2,
    width: f32,
    height: f32,
    scroll: PlaylistScroll,
) -> RowsInteraction {
    let mut interaction = RowsInteraction::default();
    let painter = ui.painter();
    let list = list_rect(origin, width, height);
    let list_top = list.top();
    let list_bottom = list.bottom();

    // Оба пустых состояния рисуются по центру области списка
    // (`docs/02-ui-spec.md`, §4.2).
    let center = Pos2::new(origin.x + width / 2.0, (list_top + list_bottom) / 2.0);
    match empty {
        EmptyState::None => {}
        EmptyState::Empty => {
            // Пустое состояние — по центру `surface` область (§4.2:
            // «по центру `surface` область»): `captionSize` 11 обычным
            // начертанием, трекинга нет.
            painter.text(
                center,
                Align2::CENTER_CENTER,
                i18n::t("window.playlist.empty"),
                body_font(TypeScale::caption()),
                theme::to_color32(palette.text_muted),
            );
            painter.text(
                center + Vec2::new(0.0, EMPTY_HINT_OFFSET),
                Align2::CENTER_CENTER,
                i18n::t("window.playlist.empty_hint"),
                body_font(TypeScale::footnote()),
                theme::to_color32(palette.text_muted),
            );
            return interaction;
        }
        EmptyState::NoResults => {
            // Фильтр без результатов: одна строка, подсказки про файлы нет —
            // список не пуст, запрос ничего не нашёл (§4.2).
            painter.text(
                center,
                Align2::CENTER_CENTER,
                i18n::t("window.playlist.no_results"),
                body_font(TypeScale::caption()),
                theme::to_color32(palette.text_muted),
            );
            return interaction;
        }
    }

    let row_height = theme::size::list_row_height(density);

    // INV-10: в кадре только видимые строки (плюс запас). Диапазон строк
    // считает приложение чистой функцией `visible_range`, а виджет по тому же
    // диапазону ограничивает число нарисованных строк: даже если передали
    // весь список, в кадр попадут только «видимые + запас». Лишнее обрезается
    // ещё и по клип-ректу области списка.
    //
    // Высота области — та же формула `list_height`, что и у приложения: иначе
    // виджет считал бы лимит по одной высоте, а приложение — по другой.
    let limit = visible_range(
        scroll.total_rows,
        row_height,
        list_height(height),
        scroll.offset,
    )
    .len();
    let painter = painter.with_clip_rect(list);

    // Клавиши-модификаторы в момент клика: egui отдаёт их на уровне кадра,
    // отдельных кнопок у `Response` нет.
    let modifiers = ui.input(|input| input.modifiers);

    // Колонка длительности привязана к правому краю окна: ширина меняется
    // при ресайзе, поэтому координата считается от ширины.
    let duration_x = origin.x + width - ROW_DURATION_RIGHT_OFFSET;

    // Номер и длительность стоят на базовой линии строки 1 (§4.1, M5-R11):
    // egui центрирует галерею по высоте строки, а базовая линия моно-шрифта
    // сидит в ней иначе, чем у пропорционального — без поправки цифры
    // уезжают от названия. Поправка одна на кадр: она зависит только от
    // шрифтов, а не от текста строки.
    let mono_shift = ui.ctx().fonts(|fonts| {
        baseline_offset(fonts, "0", body_font(TypeScale::body_small()))
            - baseline_offset(fonts, "0", mono_font(TypeScale::mono_caption()))
    });

    for (offset, row) in rows.iter().take(limit).enumerate() {
        // Номер строки в содержимом: срез начинается с `first_row`.
        let index = scroll.first_row + offset;
        let top = list_top + index as f32 * row_height - scroll.offset;
        let center = Pos2::new(origin.x, top + row_height / 2.0);

        // Строка — интерактивная область: клик, двойной клик и перетаскивание
        // (INV-5: виджет только сообщает, политику решает `app`).
        let row_rect = Rect::from_min_max(
            Pos2::new(origin.x, top),
            Pos2::new(origin.x + width, top + row_height),
        );
        // Кликается только видимая часть строки: за краем области списка
        // строки не нарисованы, значит и нажимать на них нельзя.
        let clickable = row_rect.intersect(list);
        if clickable.width() > 0.0 && clickable.height() > 0.0 {
            let response = ui.interact(
                clickable,
                ui.id().with(("playlist.row", row.id)),
                egui::Sense::click_and_drag(),
            );
            if response.clicked() {
                interaction.clicked = Some(RowClick {
                    id: row.id,
                    index: index as u32,
                    modifiers,
                });
            }
            // egui считает клик тройным, если перед двойным кликом был ещё
            // один быстрый клик (в том числе по другой строке), и тогда
            // `double_clicked()` ложно, а `triple_clicked()` истинно — трек
            // всё равно должен играть.
            if response.double_clicked() || response.triple_clicked() {
                interaction.activated = Some(row.id);
            }
            if response.secondary_clicked() {
                let pos = response
                    .interact_pointer_pos()
                    .or_else(|| ui.input(|input| input.pointer.interact_pos()))
                    .unwrap_or(Pos2::ZERO);
                interaction.context_opened = Some(RowContext {
                    id: row.id,
                    index: index as u32,
                    pos,
                });
            }
            if response.drag_started() {
                ui.ctx().data_mut(|data| {
                    data.insert_temp(ui.id().with("playlist.row.active_drag"), index as u32);
                });
            }
            if response.drag_started() || response.dragged() || response.drag_stopped() {
                // Перетаскивание: у края области список прокручивается сам
                // (`docs/02-ui-spec.md`, §4.1).
                interaction.auto_scroll = auto_scroll_delta(response.interact_pointer_pos, list);
                if response.drag_stopped() {
                    ui.ctx().data_mut(|data| {
                        data.remove_temp::<u32>(ui.id().with("playlist.row.active_drag"));
                    });
                    if let Some(to) =
                        drop_index(response.interact_pointer_pos, list, scroll, row_height)
                    {
                        interaction.moved = Some((index as u32, to));
                    }
                }
            }
        }

        if row.selected || row.playing {
            let background = Rect::from_min_max(
                Pos2::new(origin.x + ROW_MARKER_LEFT, top + ROW_INSET),
                Pos2::new(
                    origin.x + width - ROW_MARKER_LEFT,
                    top + row_height - ROW_INSET,
                ),
            );
            painter.rect_filled(
                background,
                CornerRadius::same(theme::radius::CONTROL as u8),
                theme::to_color32(palette.selected),
            );
        }
        if row.playing {
            let marker = Rect::from_min_max(
                Pos2::new(origin.x + ROW_MARKER_LEFT, center.y - MARKER_HALF_H),
                Pos2::new(origin.x + ROW_MARKER_RIGHT, center.y + MARKER_HALF_H),
            );
            painter.rect_filled(
                marker,
                CornerRadius::same(ROW_MARKER_RADIUS),
                theme::to_color32(palette.accent),
            );
        }

        let number_color = if row.playing {
            theme::to_color32(palette.text_primary)
        } else {
            theme::to_color32(palette.text_muted)
        };
        // Центры строк 1 и 2: блок текста центрирован по высоте строки (§4.1).
        let line1_y = center.y - ROW_LINE1_CENTER_OFFSET;
        let line2_y = center.y + ROW_LINE2_CENTER_OFFSET;
        painter.text(
            Pos2::new(origin.x + ROW_NUMBER_X, line1_y + mono_shift),
            Align2::RIGHT_CENTER,
            format!("{:02}", row.number),
            mono_font(TypeScale::mono_caption()),
            number_color,
        );

        // §4.1: у недоступного файла строка 1 приглушена (D7).
        let unavailable = matches!(row.state, TrackState::Missing | TrackState::Unsupported);
        let title_color = if row.playing {
            theme::to_color32(palette.text_primary)
        } else if unavailable || row.duration.is_none() {
            theme::to_color32(palette.text_muted)
        } else {
            theme::to_color32(palette.text_secondary)
        };
        let title_font = if row.playing {
            bold_font(TypeScale::body_small())
        } else {
            body_font(TypeScale::body_small())
        };
        draw_truncated_in(
            &painter,
            Pos2::new(origin.x + ROW_TITLE_X, line1_y),
            Align2::LEFT_CENTER,
            &row.title,
            title_font,
            title_color,
            title_max_width(width),
        );

        // Строка 2 — альбом: пустое поле не рисуется (§4.1), высота строки
        // не меняется — остальной текст стоит на своих местах.
        if let Some(album) = &row.album {
            draw_truncated_in(
                &painter,
                Pos2::new(origin.x + ROW_TITLE_X, line2_y),
                Align2::LEFT_CENTER,
                album,
                body_font(TypeScale::footnote()),
                theme::to_color32(palette.text_muted),
                album_max_width(width),
            );
        }

        // Недоступный файл: вместо длительности — подпись `accentAttention`
        // по состоянию файла (D7).
        let (duration_text, duration_font, duration_color) = match row.state {
            TrackState::Missing => (
                i18n::t("window.playlist.missing"),
                body_font(TypeScale::caption()),
                theme::to_color32(palette.accent_attention),
            ),
            TrackState::Unsupported => (
                i18n::t("window.playlist.unsupported"),
                body_font(TypeScale::caption()),
                theme::to_color32(palette.accent_attention),
            ),
            TrackState::Ok | TrackState::Unknown => match &row.duration {
                Some(duration) => (
                    duration.clone(),
                    mono_font(TypeScale::mono_caption()),
                    theme::to_color32(palette.text_muted),
                ),
                None => (
                    i18n::t("window.player.placeholder_dash"),
                    mono_font(TypeScale::mono_caption()),
                    theme::to_color32(palette.text_muted),
                ),
            },
        };
        painter.text(
            Pos2::new(duration_x, line1_y + mono_shift),
            Align2::RIGHT_CENTER,
            duration_text,
            duration_font,
            duration_color,
        );
    }

    // Продолжение перетаскивания, когда исходная строка уже ушла за пределы
    // виртуализированного окна (`visible_range`) при автопрокрутке: следим за
    // указателем на уровне области списка, пока кнопка мыши удерживается.
    let drag_key = ui.id().with("playlist.row.active_drag");
    if interaction.moved.is_none()
        && let Some(source_index) = ui.ctx().data(|data| data.get_temp::<u32>(drag_key))
    {
        let (primary_down, escape, pointer_pos) = ui.input(|input| {
            (
                input.pointer.primary_down(),
                input.key_pressed(egui::Key::Escape),
                input
                    .pointer
                    .interact_pos()
                    .or_else(|| input.pointer.hover_pos()),
            )
        });
        if escape {
            ui.ctx().data_mut(|data| {
                data.remove_temp::<u32>(drag_key);
            });
            interaction.auto_scroll = 0.0;
        } else if primary_down {
            if interaction.auto_scroll == 0.0 {
                interaction.auto_scroll = auto_scroll_delta(pointer_pos, list);
            }
        } else {
            ui.ctx().data_mut(|data| {
                data.remove_temp::<u32>(drag_key);
            });
            if let Some(to) = drop_index(pointer_pos, list, scroll, row_height)
                && to != source_index
            {
                interaction.moved = Some((source_index, to));
            }
        }
    }

    // Скроллбар L-10: только ползунок, без трека. Цвет — `border`, при
    // наведении `textMuted`.
    let content_height = scroll.total_rows as f32 * row_height;
    if let Some(thumb) = scrollbar_thumb(list, content_height, scroll.offset) {
        let color = if ui.rect_contains_pointer(thumb) {
            palette.text_muted
        } else {
            palette.border
        };
        painter.rect_filled(thumb, CornerRadius::ZERO, theme::to_color32(color));
    }
    interaction
}

/// Индекс строки, под которой стоит указатель: цель сброса при перетаскивании.
///
/// Номер — в видимом срезе: под фильтром видимая строка `2` — это не третий
/// трек списка, и путать их нельзя.
fn drop_index(
    pointer: Option<Pos2>,
    list: Rect,
    scroll: PlaylistScroll,
    row_height: f32,
) -> Option<u32> {
    let pointer = pointer?;
    if row_height <= 0.0 || scroll.total_rows == 0 {
        return None;
    }
    let y = pointer.y - list.top() + scroll.offset;
    let last = (scroll.total_rows - 1) as f32;
    Some((y / row_height).floor().clamp(0.0, last) as u32)
}

/// Место вставки файлов, брошенных в окно.
///
/// Номер — в видимом срезе: строка, под которой брошены файлы, — это
/// «точка дропа» (`docs/05-playlist.md` §2). Указатель ниже последней строки
/// или вне области списка — вставка в конец (`None`).
pub fn drop_insert_index(
    pointer: Option<Pos2>,
    list: Rect,
    scroll: PlaylistScroll,
    row_height: f32,
) -> Option<u32> {
    let pointer = pointer?;
    if row_height <= 0.0 || scroll.total_rows == 0 {
        return None;
    }
    if !list.contains(pointer) {
        // Файлы брошены мимо списка: они встают в конец.
        return None;
    }
    let y = pointer.y - list.top() + scroll.offset;
    if y < 0.0 {
        return Some(0);
    }
    let row = (y / row_height).floor() as u32;
    if row >= scroll.total_rows as u32 {
        // Ниже последней строки: вставка в конец.
        return None;
    }
    Some(row)
}

/// Автоскролл у краёв области списка: зона 20 px, скорость 8 px за кадр.
///
/// Знак дельты — как у колеса: положительная `y` двигает содержимое вниз,
/// поэтому у верхнего края дельта положительна (`docs/05-playlist.md`, §4).
fn auto_scroll_delta(pointer: Option<Pos2>, list: Rect) -> f32 {
    let Some(pointer) = pointer else {
        return 0.0;
    };
    if pointer.y < list.top() + AUTOSCROLL_ZONE {
        return AUTOSCROLL_SPEED;
    }
    if pointer.y > list.bottom() - AUTOSCROLL_ZONE {
        return -AUTOSCROLL_SPEED;
    }
    0.0
}
