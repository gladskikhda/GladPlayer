//! Слайдеры: горизонтальный (seek, громкость) и вертикальный (полосы EQ).
//!
//! Геометрия — по `docs/02-ui-spec.md`: P-5 (дорожка 3 px, ползунок r 4.2)
//! и E-8 (дорожка 3 px, ползунок 12×5).

use egui::{CornerRadius, Pos2, Rect, Vec2};

use crate::theme::{self, Palette};

/// Высота дорожки, px.
pub const TRACK_HEIGHT: f32 = 3.0;
/// Радиус ползунка горизонтального слайдера, px.
pub const KNOB_RADIUS: f32 = 4.2;
/// Радиус точки внутри ползунка, px.
pub const KNOB_DOT: f32 = 1.6;
/// Ширина дорожки вертикальной полосы, px.
pub const BAND_WIDTH: f32 = 3.0;
/// Размер ползунка вертикальной полосы, px.
pub const BAND_KNOB_W: f32 = 12.0;
/// Высота ползунка вертикальной полосы, px.
pub const BAND_KNOB_H: f32 = 5.0;
/// Радиус углов ручки полосы EQ, px.
pub const BAND_KNOB_CORNER_RADIUS: u8 = theme::radius::SMALL as u8;

/// Горизонтальный слайдер.
#[derive(Clone, Copy, Debug)]
pub struct Slider {
    /// Прямоугольник дорожки.
    pub track: Rect,
    /// Доля заполнения: 0.0..=1.0.
    pub value: f32,
}

/// Вертикальная полоса эквалайзера.
#[derive(Clone, Copy, Debug)]
pub struct Band {
    /// Прямоугольник дорожки.
    pub track: Rect,
    /// Значение: −1.0..=1.0, ноль — середина дорожки.
    pub value: f32,
}

/// Зажать значение в `min..=max`, заменяя `NaN`/`±Inf` на `0.0`.
fn safe_clamp(value: f32, min: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        0.0_f32.clamp(min, max)
    }
}

/// Прямоугольник заполненной части горизонтальной дорожки.
///
/// Заливка занимает всю высоту дорожки: от её левого верхнего угла до
/// позиции значения.
pub fn filled_track(track: Rect, value: f32) -> Rect {
    let value = safe_clamp(value, 0.0, 1.0);
    let width = track.width() * value;
    Rect::from_min_max(
        track.left_top(),
        Pos2::new(track.left() + width, track.bottom()),
    )
}

/// Центр ползунка горизонтального слайдера.
pub fn knob_center(track: Rect, value: f32) -> egui::Pos2 {
    let value = safe_clamp(value, 0.0, 1.0);
    egui::Pos2::new(track.left() + track.width() * value, track.center().y)
}

/// Прямоугольник заполненной части вертикальной полосы: от значения до низа.
///
/// Значение — −1.0..=1.0, ноль — середина дорожки. Позиция значения:
/// `middle - value * (track.height() / 2.0)`. Заливка идёт от этой позиции
/// до низа дорожки, поэтому при отрицательном значении она оказывается
/// ниже середины, а не схлопывается в ноль.
pub fn band_fill(track: Rect, value: f32) -> Rect {
    let value = safe_clamp(value, -1.0, 1.0);
    let middle = track.center().y;
    let height = track.height() / 2.0;
    let top = middle - value * height;
    Rect::from_min_max(
        Pos2::new(track.left(), top),
        Pos2::new(track.right(), track.bottom()),
    )
}

/// Нарисовать горизонтальный слайдер.
pub fn draw(ui: &egui::Ui, palette: &Palette, slider: &Slider) {
    let painter = ui.painter();
    let radius = CornerRadius::same(TRACK_HEIGHT as u8 / 2);
    painter.rect_filled(slider.track, radius, theme::to_color32(palette.divider));

    let filled = filled_track(slider.track, slider.value);
    if filled.width() > 0.0 {
        painter.rect_filled(filled, radius, theme::to_color32(palette.accent));
    }

    let knob = knob_center(slider.track, slider.value);
    painter.circle_filled(knob, KNOB_RADIUS, theme::to_color32(palette.accent));
    painter.circle_filled(knob, KNOB_DOT, theme::to_color32(palette.surface));
}

/// Нарисовать вертикальную полосу эквалайзера.
pub fn draw_band(ui: &egui::Ui, palette: &Palette, band: &Band) {
    draw_band_with_opacity(ui, palette, band, 1.0);
}

/// Нарисовать вертикальную полосу с заданной непрозрачностью.
///
/// `opacity` — доля самого элемента: 1.0 — обычная полоса, 0.45 —
/// приглушённая при выключенном эквалайзере (`docs/02-ui-spec.md`, §3).
pub(crate) fn draw_band_with_opacity(ui: &egui::Ui, palette: &Palette, band: &Band, opacity: f32) {
    let painter = ui.painter();
    let radius = CornerRadius::same(BAND_WIDTH as u8 / 2);
    let opacity = safe_clamp(opacity, 0.0, 1.0);
    painter.rect_filled(
        band.track,
        radius,
        theme::to_color32_alpha(palette.divider, opacity),
    );

    let fill = band_fill(band.track, band.value);
    painter.rect_filled(
        fill,
        radius,
        theme::to_color32_alpha(palette.accent, 0.55 * opacity),
    );

    // Ползунок стоит на позиции значения — без ограничения по центру,
    // иначе отрицательные значения EQ не видно: ползунок всегда был бы
    // на середине дорожки.
    let knob_y = fill.top();
    let knob = Rect::from_center_size(
        egui::Pos2::new(band.track.center().x, knob_y),
        Vec2::new(BAND_KNOB_W, BAND_KNOB_H),
    );
    painter.rect_filled(
        knob,
        CornerRadius::same(BAND_KNOB_CORNER_RADIUS),
        theme::to_color32_alpha(palette.accent, opacity),
    );
}
