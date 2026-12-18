//! Тултип: карточка с подсказкой (`docs/02-ui-spec.md`, §8).
//!
//! Фон `surfaceAlt`, рамка 1 px `border`, радиус 3, отступ 6×4,
//! текст `footnoteSize` `textPrimary`. Появление через 400 мс, исчезновение
//! через 120 мс, смещение 8 px от курсора, не выходит за пределы окна.

use std::time::Duration;

use egui::{Align2, CornerRadius, Pos2, Rect, Vec2};

use crate::theme::{self, Palette, TypeScale, body_font};

/// Задержка появления тултипа.
pub const DELAY: Duration = Duration::from_millis(400);
/// Задержка исчезновения после ухода курсора.
pub const HIDE: Duration = Duration::from_millis(120);
/// Смещение от курсора, px.
pub const OFFSET: f32 = theme::space::BASE;
/// Горизонтальный отступ текста, px (§8: 6×4).
const PAD_X: f32 = 6.0;
/// Вертикальный отступ текста, px.
const PAD_Y: f32 = theme::space::SMALL;

/// Прямоугольник тултипа: справа-снизу от курсора; если выходит за окно —
/// переворачивается и прижимается к окну.
pub fn place(window: Rect, anchor: Pos2, size: Vec2) -> Rect {
    let mut x = anchor.x + OFFSET;
    let mut y = anchor.y + OFFSET;
    if x + size.x > window.right() {
        x = anchor.x - OFFSET - size.x;
    }
    if y + size.y > window.bottom() {
        y = anchor.y - OFFSET - size.y;
    }
    x = x.clamp(window.left(), (window.right() - size.x).max(window.left()));
    y = y.clamp(window.top(), (window.bottom() - size.y).max(window.top()));
    Rect::from_min_size(Pos2::new(x, y), size)
}

/// Нарисовать тултип у точки `anchor`.
pub fn draw(ui: &egui::Ui, palette: &Palette, window: Rect, anchor: Pos2, text: &str) {
    let font = body_font(TypeScale::footnote());
    let color = theme::to_color32(palette.text_primary);
    let text_size = ui.ctx().fonts(|fonts| {
        fonts
            .layout_no_wrap(text.to_owned(), font.clone(), color)
            .size()
    });
    let size = text_size + Vec2::new(PAD_X, PAD_Y) * 2.0;
    let rect = place(window, anchor, size);
    let radius = CornerRadius::same(theme::radius::CONTROL as u8);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, theme::to_color32(palette.surface_alt));
    painter.rect_stroke(
        rect,
        radius,
        egui::Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.border)),
        egui::StrokeKind::Inside,
    );
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h))
    }

    #[test]
    fn place_offsets_from_the_cursor() {
        let window = rect(0.0, 0.0, 420.0, 170.0);
        let placed = place(window, Pos2::new(100.0, 50.0), Vec2::new(40.0, 20.0));
        assert_eq!(placed.min, Pos2::new(108.0, 58.0));
    }

    #[test]
    fn place_stays_inside_the_window_at_every_edge() {
        let window = rect(0.0, 0.0, 420.0, 170.0);
        for anchor in [
            Pos2::new(419.0, 169.0),
            Pos2::new(0.0, 0.0),
            Pos2::new(415.0, 5.0),
            Pos2::new(5.0, 165.0),
        ] {
            let placed = place(window, anchor, Vec2::new(100.0, 30.0));
            assert!(placed.left() >= window.left(), "{placed:?}");
            assert!(placed.top() >= window.top(), "{placed:?}");
            assert!(placed.right() <= window.right(), "{placed:?}");
            assert!(placed.bottom() <= window.bottom(), "{placed:?}");
        }
    }

    #[test]
    fn place_flips_left_and_up_near_the_far_edges() {
        let window = rect(0.0, 0.0, 420.0, 170.0);
        let placed = place(window, Pos2::new(410.0, 160.0), Vec2::new(40.0, 20.0));
        assert!(placed.right() < 410.0, "должен уйти влево: {placed:?}");
        assert!(placed.bottom() < 160.0, "должен уйти вверх: {placed:?}");
    }
}
