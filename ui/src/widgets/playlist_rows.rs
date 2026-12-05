//! Строки плейлиста: модель строки, виртуализация и отрисовка.
//!
//! Виджет рисует только видимые строки (INV-10): диапазон считает чистая
//! функция `visible_range`, лишнее обрезается по клип-ректу области списка.

use std::ops::Range;

use egui::{Align2, CornerRadius, Pos2, Rect, Vec2};

use crate::theme::{self, Palette, TypeScale, body_font, mono_font};
use crate::{Density, i18n};

/// Строки списка: верх первой строки (L-5).
pub const ROWS_TOP: f32 = 88.0;
/// Метка играющего трека: левая граница (§4.1).
pub const ROW_MARKER_LEFT: f32 = 6.0;
/// Метка играющего трека: правая граница (§4.1).
pub const ROW_MARKER_RIGHT: f32 = 8.0;
/// Радиус метки играющего трека, px.
pub const ROW_MARKER_RADIUS: u8 = theme::radius::TINY as u8;
/// Номер строки: правый край (§4.1).
pub const ROW_NUMBER_X: f32 = 30.0;
/// Название строки: x (§4.1).
pub const ROW_TITLE_X: f32 = 48.0;
/// Длительность строки: отступ от правого края окна (§4.1).
pub const ROW_DURATION_RIGHT_OFFSET: f32 = 14.0;
/// Нижний резерв области списка: разделитель подвала на `y = h - 36` (L-6).
pub const FOOTER_RESERVE: f32 = 36.0;

/// Число строк запаса сверху и снизу.
///
/// `docs/02-ui-spec.md`, §4.2: «в кадре только видимые + 2 строки запаса».
pub const ROW_OVERSCAN: usize = 2;

/// Внутренний отступ фона выделенной строки, px.
const ROW_INSET: f32 = theme::space::TINY;
/// Половина высоты метки играющего трека, px (высота 14, §4.1).
const MARKER_HALF_H: f32 = 7.0;
/// Смещение подсказки пустого состояния от центра области, px.
const EMPTY_HINT_OFFSET: f32 = 18.0;

/// Диапазон строк, которые рисуются: видимые плюс запас.
///
/// Чистая функция — её проверяет тест на большом списке. INV-10 запрещает
/// цикл «по всем трекам» в отрисовке, поэтому виджет рисует только строки,
/// попадающие в область списка, а остальное обрезается по клип-ректу.
/// Смещения прокрутки нет: в M0-5 рисуется фиксированный набор (дизайн-спека,
/// §10.7); виртуализация по прокрутке — задача M1.
pub fn visible_range(rows: usize, row_height: f32, list_height: f32) -> Range<usize> {
    if rows == 0 || row_height <= 0.0 || list_height <= 0.0 {
        return 0..0;
    }
    let visible = (list_height / row_height).ceil() as usize;
    let last = visible.saturating_add(ROW_OVERSCAN).min(rows);
    0..last
}

/// Строка плейлиста.
#[derive(Clone, Debug)]
pub struct PlaylistRow {
    /// Порядковый номер.
    pub number: u32,
    /// Название трека.
    pub title: String,
    /// Длительность; `None` — файл недоступен.
    pub duration: Option<String>,
    /// Играет ли трек.
    pub playing: bool,
    /// Выделена ли строка.
    pub selected: bool,
}

/// Нарисовать строки списка.
///
/// Начало координат — верх области содержимого (ниже титульной полосы);
/// координаты таблицы переводятся как `y - theme::TITLE_BAR_H` (C22).
/// Ширина и высота — размеры окна: правые колонки считаются от правого края,
/// потому что окно ресайзится.
// Линт отключён намеренно: модуль не зависит от модели окна (модель появится
// в задаче 8b), поэтому данные приходят отдельными аргументами.
#[allow(clippy::too_many_arguments)]
pub fn draw_rows(
    ui: &egui::Ui,
    palette: &Palette,
    rows: &[PlaylistRow],
    empty: bool,
    density: Density,
    origin: Pos2,
    width: f32,
    height: f32,
) {
    let painter = ui.painter();
    let list_top = origin.y + ROWS_TOP - theme::TITLE_BAR_H;
    let list_bottom = origin.y + height - FOOTER_RESERVE - theme::TITLE_BAR_H;

    if empty {
        // Пустое состояние — по центру области списка (`docs/02-ui-spec.md`,
        // §4.2: «по центру `surface` область»): `captionSize` 11 обычным
        // начертанием, трекинга нет.
        let center = Pos2::new(origin.x + width / 2.0, (list_top + list_bottom) / 2.0);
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
        return;
    }

    let row_height = theme::size::list_row_height(density);

    // INV-10: рисуются только видимые строки (плюс запас). Диапазон считает
    // чистая функция `visible_range`, лишнее обрезается по клип-ректу.
    let range = visible_range(rows.len(), row_height, list_bottom - list_top);
    let clip = Rect::from_min_max(
        Pos2::new(origin.x, list_top),
        Pos2::new(origin.x + width, list_bottom),
    );
    let painter = painter.with_clip_rect(clip);

    // Колонка длительности привязана к правому краю окна: ширина меняется
    // при ресайзе, поэтому координата считается от ширины.
    let duration_x = origin.x + width - ROW_DURATION_RIGHT_OFFSET;

    for index in range {
        let row = &rows[index];
        let top = list_top + index as f32 * row_height;
        let center = Pos2::new(origin.x, top + row_height / 2.0);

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
        painter.text(
            Pos2::new(origin.x + ROW_NUMBER_X, center.y),
            Align2::RIGHT_CENTER,
            format!("{:02}", row.number),
            mono_font(TypeScale::mono_caption()),
            number_color,
        );

        // §4.1: у недоступного файла название приглушено.
        let title_color = if row.playing {
            theme::to_color32(palette.text_primary)
        } else if row.duration.is_none() {
            theme::to_color32(palette.text_muted)
        } else {
            theme::to_color32(palette.text_secondary)
        };
        painter.text(
            Pos2::new(origin.x + ROW_TITLE_X, center.y),
            Align2::LEFT_CENTER,
            row.title.clone(),
            body_font(TypeScale::body_small()),
            title_color,
        );

        // Недоступный файл: вместо длительности — подпись `accentAttention`.
        let (duration_text, duration_font, duration_color) = match &row.duration {
            Some(duration) => (
                duration.clone(),
                mono_font(TypeScale::mono_caption()),
                theme::to_color32(palette.text_muted),
            ),
            None => (
                i18n::t("window.playlist.missing"),
                body_font(TypeScale::caption()),
                theme::to_color32(palette.accent_attention),
            ),
        };
        painter.text(
            Pos2::new(duration_x, center.y),
            Align2::RIGHT_CENTER,
            duration_text,
            duration_font,
            duration_color,
        );
    }
}
