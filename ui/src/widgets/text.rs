//! Текст произвольным шрифтом: обрезка по ширине и межбуквенный интервал.
//!
//! `egui::Label` умеет обрезать, но не умеет выбирать семейство шрифта,
//! а полужирное начертание — отдельное семейство (`theme::bold_family`).
//! Поэтому текст рисуется через `Painter::text`, а обрезка считается вручную.

use egui::{Align2, Color32, FontId, Pos2};

/// Нарисовать текст, обрезав его по ширине; лишнее заменяется многоточием.
///
/// Обрезка считается перебором префиксов — на каждый символ приходится
/// раскладка шрифта. Для названия трека это десятки вызовов за кадр;
/// если станет заметно, префиксы подбираются по бинарному поиску.
pub fn draw_truncated(
    ui: &egui::Ui,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> bool {
    draw_truncated_in(ui.painter(), pos, anchor, text, font, color, max_width)
}

/// То же, что [`draw_truncated`], но в переданном画笔 — сохраняет его clip-rect.
///
/// Нужно списку плейлиста: строки рисуются painter-ом с обрезкой по области
/// списка, иначе запасные строки вылезали бы в подвал окна.
pub fn draw_truncated_in(
    painter: &egui::Painter,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> bool {
    let width = painter.fonts(|f| {
        f.layout_no_wrap(text.to_owned(), font.clone(), color)
            .size()
            .x
    });
    if width <= max_width {
        painter.text(pos, anchor, text.to_owned(), font, color);
        return false;
    }

    // Многоточие — типографский знак, а не переводимая строка: в обоих
    // языках оно одно и то же, поэтому ключ в i18n ему не нужен (INV-9).
    let ellipsis = "…";
    let ellipsis_width = painter.fonts(|f| {
        f.layout_no_wrap(ellipsis.to_owned(), font.clone(), color)
            .size()
            .x
    });

    let mut fitted = String::new();
    for ch in text.chars() {
        let mut candidate = fitted.clone();
        candidate.push(ch);
        let w = painter.fonts(|f| {
            f.layout_no_wrap(candidate.clone(), font.clone(), color)
                .size()
                .x
        });
        if w + ellipsis_width > max_width {
            break;
        }
        fitted = candidate;
    }
    fitted.push_str(ellipsis);
    painter.text(pos, anchor, fitted, font, color);
    true
}

/// Поместится ли текст в `max_width` без обрезки.
pub fn is_truncated(ui: &egui::Ui, text: &str, font: FontId, max_width: f32) -> bool {
    let width = ui.ctx().fonts(|fonts| {
        fonts
            .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
            .size()
            .x
    });
    width > max_width
}

/// Нарисовать текст с межбуквенным интервалом.
///
/// egui не умеет межбуквенный интервал, поэтому глифы ставятся по одному:
/// сначала считается суммарная ширина строки (сумма ширин глифов плюс
/// `tracking` между ними), потом — начало строки по `Align2`, и только затем
/// глифы рисуются один за другим.
///
/// Нужен подписям `captionUpper`: верхний регистр, трекинг 0.6 px и
/// полужирное начертание. `egui::Label` не умеет выбирать семейство шрифта,
/// поэтому такие подписи рисуются вручную — как титул окна в рамке.
pub fn draw_tracked(
    ui: &egui::Ui,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    tracking: f32,
) {
    let chars: Vec<char> = text.chars().collect();
    let mut widths = Vec::with_capacity(chars.len());
    ui.ctx().fonts(|fonts| {
        for ch in &chars {
            widths.push(fonts.glyph_width(&font, *ch));
        }
    });

    // Суммарная ширина строки: сумма ширин глифов и интервалы между ними.
    let gaps = chars.len().saturating_sub(1) as f32;
    let total: f32 = widths.iter().sum::<f32>() + tracking * gaps;

    // Начало строки — по горизонтальной части `Align2`.
    let mut x = match anchor {
        Align2::CENTER_CENTER | Align2::CENTER_TOP | Align2::CENTER_BOTTOM => pos.x - total / 2.0,
        Align2::RIGHT_CENTER | Align2::RIGHT_TOP | Align2::RIGHT_BOTTOM => pos.x - total,
        _ => pos.x,
    };
    // Вертикальная привязка глифа — по вертикальной части `Align2`.
    let vertical = match anchor {
        Align2::LEFT_TOP | Align2::CENTER_TOP | Align2::RIGHT_TOP => Align2::LEFT_TOP,
        Align2::LEFT_BOTTOM | Align2::CENTER_BOTTOM | Align2::RIGHT_BOTTOM => Align2::LEFT_BOTTOM,
        _ => Align2::LEFT_CENTER,
    };

    let painter = ui.painter();
    for (ch, width) in chars.iter().zip(widths.iter()) {
        painter.text(
            Pos2::new(x, pos.y),
            vertical,
            ch.to_string(),
            font.clone(),
            color,
        );
        x += width + tracking;
    }
}
