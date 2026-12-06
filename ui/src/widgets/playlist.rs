//! Окно плейлиста: 420×292, ресайзится (docs/02-ui-spec.md, §4).
//!
//! Логики нет: виджет рисует переданные данные (INV-5). Здесь только каркас
//! окна — поле поиска, счётчик, шапка колонок и подвал; строки списка рисует
//! модуль `playlist_rows` (виртуализация, INV-10).
//!
//! Координаты констант — от верхнего левого угла окна. Содержимое рисуется
//! ниже титульной полосы: начало координат — `окно.min.y + 29`, а каждая
//! координата `y` переводится один раз, как `y − theme::TITLE_BAR_H` (C22).

use egui::{Align2, CornerRadius, Pos2, Rect, Vec2};

use crate::theme::{self, Palette, TypeScale, body_font, bold_font, mono_font};
use crate::widgets::icons::Icon;
use crate::widgets::playlist_rows;
use crate::widgets::text::draw_tracked;
use crate::{Density, i18n};

pub use crate::widgets::playlist_rows::{
    PlaylistRow, ROW_DURATION_RIGHT_OFFSET, ROW_MARKER_LEFT, ROW_MARKER_RIGHT, ROW_NUMBER_X,
    ROW_TITLE_X, ROWS_TOP,
};

/// Ширина окна, px.
pub const WIDTH: f32 = theme::size::PLAYLIST_W;
/// Высота окна, px.
pub const HEIGHT: f32 = theme::size::PLAYLIST_H;
/// Поле поиска: левая граница (L-1).
pub const SEARCH_LEFT: f32 = 12.0;
/// Поле поиска: правая граница (L-1).
pub const SEARCH_RIGHT: f32 = 192.0;
/// Поле поиска: верхняя граница (L-1).
pub const SEARCH_TOP: f32 = 37.0;
/// Поле поиска: нижняя граница (L-1).
pub const SEARCH_BOTTOM: f32 = 61.0;
/// Иконка поиска: центр по горизонтали (L-1).
pub const SEARCH_ICON_X: f32 = 24.0;
/// Плейсхолдер поиска: x (L-1).
pub const SEARCH_TEXT_X: f32 = 36.0;
/// Счётчик: отступ от правого края окна (L-2).
pub const COUNTER_RIGHT_OFFSET: f32 = 12.0;
/// Счётчик: центр по вертикали (L-2).
pub const COUNTER_Y: f32 = 49.0;
/// Шапка колонок: центр по вертикали (L-3).
pub const HEADER_Y: f32 = 74.0;
/// Разделитель шапки: y (L-4).
pub const HEADER_DIVIDER_Y: f32 = 86.0;
/// Колонка номера: x (L-3).
pub const HEADER_NUMBER_X: f32 = 12.0;
/// Колонка названия: x (L-3).
pub const HEADER_TITLE_X: f32 = 48.0;
/// Колонка длительности: отступ от правого края окна (L-3).
pub const HEADER_DURATION_RIGHT_OFFSET: f32 = 12.0;
/// Разделитель подвала: смещение от низа окна (L-6).
///
/// Значение берётся из модуля строк: там же считается низ области списка,
/// и в коде не должно быть двух копий одного числа.
pub const FOOTER_DIVIDER_OFFSET: f32 = playlist_rows::FOOTER_RESERVE;
/// Верх кнопок подвала: смещение от низа окна (L-7).
pub const FOOTER_TOP_OFFSET: f32 = 30.0;
/// Низ кнопок подвала: смещение от низа окна (L-7).
pub const FOOTER_BOTTOM_OFFSET: f32 = 10.0;
/// Кнопка «+ ФАЙЛ»: x (L-7).
pub const BUTTON_ADD_X: f32 = 12.0;
/// Кнопка «− ФАЙЛ»: x (L-7).
pub const BUTTON_REMOVE_X: f32 = 80.0;
/// Кнопка «ВСЕ»: x (L-7).
pub const BUTTON_ALL_X: f32 = 148.0;
/// Кнопка «+ ФАЙЛ»: ширина (L-7).
pub const BUTTON_ADD_W: f32 = 62.0;
/// Кнопка «− ФАЙЛ»: ширина (L-7).
pub const BUTTON_REMOVE_W: f32 = 62.0;
/// Кнопка «ВСЕ»: ширина (L-7).
pub const BUTTON_ALL_W: f32 = 44.0;
/// Таймкод подвала: отступ от правого края окна (L-8).
pub const TIME_RIGHT_OFFSET: f32 = 40.0;
/// Кнопка play: отступ от правого края окна (L-9).
pub const PLAY_RIGHT_OFFSET: f32 = 20.0;
/// Кнопка play: радиус (L-9).
pub const PLAY_RADIUS: f32 = 10.0;

/// Толщина линии в 1 px: разделители шапки и подвала.
const HAIRLINE: f32 = 1.0;
/// Отступ разделителей от краёв окна, px.
const DIVIDER_INSET: f32 = theme::space::MEDIUM;

/// Данные окна плейлиста.
#[derive(Clone, Debug)]
pub struct PlaylistView<'a> {
    /// Текст в поле поиска.
    pub query: &'a str,
    /// Счётчик: «128 треков · 8:42:19» — данные, а не переводимая строка
    /// (INV-9): это число треков и суммарное время, они не переводятся.
    pub counter: &'a str,
    /// Строки списка.
    pub rows: &'a [PlaylistRow],
    /// Список пуст.
    pub empty: bool,
    /// Плотность строк.
    pub density: Density,
    /// Таймкод подвала: позиция и длительность трека.
    pub footer_time: &'a str,
}

/// Нарисовать окно плейлиста.
pub fn draw(ui: &egui::Ui, palette: &Palette, view: &PlaylistView) {
    // Содержимое рисуется ниже титульной полосы: начало области содержимого —
    // `окно.min.y + 29`, а координаты таблицы переводятся как
    // `y_содержимого = y_окна − 29` (C22, дизайн-спека, §6).
    let window = ui.max_rect();
    let origin = Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H);
    let width = window.width();
    let height = window.height();

    draw_search(ui, palette, view, origin, width);
    draw_header(ui, palette, origin, width);
    // Строки рисует модуль строк: там виртуализация (INV-10) и пустое
    // состояние (§4.2) — здесь они не дублируются.
    playlist_rows::draw_rows(
        ui,
        palette,
        view.rows,
        view.empty,
        view.density,
        origin,
        width,
        height,
    );
    draw_footer(ui, palette, view.footer_time, origin, width, height);
}

/// Поле поиска и счётчик (L-1, L-2).
fn draw_search(ui: &egui::Ui, palette: &Palette, view: &PlaylistView, origin: Pos2, width: f32) {
    let painter = ui.painter();
    let field = Rect::from_min_max(
        origin + Vec2::new(SEARCH_LEFT, SEARCH_TOP - theme::TITLE_BAR_H),
        origin + Vec2::new(SEARCH_RIGHT, SEARCH_BOTTOM - theme::TITLE_BAR_H),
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
    // Пустое поле показывает плейсхолдер из i18n (INV-9).
    let placeholder = i18n::t("window.playlist.search");
    let text = if view.query.is_empty() {
        placeholder.as_str()
    } else {
        view.query
    };
    painter.text(
        Pos2::new(origin.x + SEARCH_TEXT_X, center.y),
        Align2::LEFT_CENTER,
        text,
        body_font(TypeScale::footnote()),
        theme::to_color32(palette.text_muted),
    );
    // Счётчик привязан к правому краю окна: окно ресайзится (C1).
    painter.text(
        Pos2::new(
            origin.x + width - COUNTER_RIGHT_OFFSET,
            origin.y + COUNTER_Y - theme::TITLE_BAR_H,
        ),
        Align2::RIGHT_CENTER,
        view.counter,
        mono_font(TypeScale::mono_caption()),
        theme::to_color32(palette.text_muted),
    );
}

/// Шапка колонок и разделитель (L-3, L-4).
fn draw_header(ui: &egui::Ui, palette: &Palette, origin: Pos2, width: f32) {
    let painter = ui.painter();
    let y = origin.y + HEADER_Y - theme::TITLE_BAR_H;
    let font = bold_font(TypeScale::caption());
    // Правая колонка привязана к правому краю окна: окно ресайзится (C1).
    let duration_x = origin.x + width - HEADER_DURATION_RIGHT_OFFSET;
    for (x, key, anchor) in [
        (
            origin.x + HEADER_NUMBER_X,
            "window.playlist.column.number",
            Align2::LEFT_CENTER,
        ),
        (
            origin.x + HEADER_TITLE_X,
            "window.playlist.column.title",
            Align2::LEFT_CENTER,
        ),
        (
            duration_x,
            "window.playlist.column.duration",
            Align2::RIGHT_CENTER,
        ),
    ] {
        // Шапка колонок — `captionUpper`: верхний регистр, трекинг 0,6 px,
        // полужирное начертание (C8).
        draw_tracked(
            ui,
            Pos2::new(x, y),
            anchor,
            &i18n::t(key),
            font.clone(),
            theme::to_color32(palette.text_muted),
            theme::CAPTION_TRACKING,
        );
    }
    let divider_y = origin.y + HEADER_DIVIDER_Y - theme::TITLE_BAR_H;
    painter.hline(
        egui::emath::Rangef::new(origin.x + DIVIDER_INSET, origin.x + width - DIVIDER_INSET),
        divider_y,
        egui::Stroke::new(HAIRLINE, theme::to_color32(palette.divider)),
    );
}

/// Подвал: разделитель, кнопки, таймкод, кнопка play (L-6…L-9).
fn draw_footer(
    ui: &egui::Ui,
    palette: &Palette,
    footer_time: &str,
    origin: Pos2,
    width: f32,
    height: f32,
) {
    let painter = ui.painter();
    let divider_y = origin.y + height - FOOTER_DIVIDER_OFFSET - theme::TITLE_BAR_H;
    painter.hline(
        egui::emath::Rangef::new(origin.x + DIVIDER_INSET, origin.x + width - DIVIDER_INSET),
        divider_y,
        egui::Stroke::new(HAIRLINE, theme::to_color32(palette.divider)),
    );

    let top = origin.y + height - FOOTER_TOP_OFFSET - theme::TITLE_BAR_H;
    let bottom = origin.y + height - FOOTER_BOTTOM_OFFSET - theme::TITLE_BAR_H;
    for (x, w, key) in [
        (BUTTON_ADD_X, BUTTON_ADD_W, "window.playlist.add"),
        (BUTTON_REMOVE_X, BUTTON_REMOVE_W, "window.playlist.remove"),
        (BUTTON_ALL_X, BUTTON_ALL_W, "window.playlist.all"),
    ] {
        let button = Rect::from_min_max(
            Pos2::new(origin.x + x, top),
            Pos2::new(origin.x + x + w, bottom),
        );
        painter.rect_stroke(
            button,
            CornerRadius::same(theme::radius::CONTROL as u8),
            egui::Stroke::new(HAIRLINE, theme::to_color32(palette.border)),
            egui::StrokeKind::Inside,
        );
        // Надписи кнопок — `captionUpper`: верхний регистр, трекинг 0,6 px,
        // полужирное начертание (C8).
        draw_tracked(
            ui,
            button.center(),
            Align2::CENTER_CENTER,
            &i18n::t(key),
            bold_font(TypeScale::caption()),
            theme::to_color32(palette.text_secondary),
            theme::CAPTION_TRACKING,
        );
    }

    let center_y = (top + bottom) / 2.0;
    // Таймкод — данные (`footer_time`), а не переводимая строка (C4, INV-9).
    painter.text(
        Pos2::new(origin.x + width - TIME_RIGHT_OFFSET, center_y),
        Align2::RIGHT_CENTER,
        footer_time,
        mono_font(TypeScale::mono_caption()),
        theme::to_color32(palette.text_muted),
    );

    let play_center = Pos2::new(origin.x + width - PLAY_RIGHT_OFFSET, center_y);
    painter.circle_filled(play_center, PLAY_RADIUS, theme::to_color32(palette.accent));
    crate::widgets::icons::draw(
        ui,
        Icon::Play,
        play_center,
        theme::icon::SMALL,
        theme::to_color32(palette.on_accent),
    );
}
