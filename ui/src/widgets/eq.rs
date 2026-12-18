//! Окно эквалайзера: 420×190, статичная раскладка (docs/02-ui-spec.md, §3).
//! Значения полос приходят извне: виджет только рисует их.

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Vec2};

use crate::i18n;
use crate::theme::{self, Palette, TypeScale, body_font, bold_font, mono_font};
use crate::widgets::slider::{self, Band};
use crate::widgets::text::draw_tracked;

/// Ширина окна, px.
pub const WIDTH: f32 = theme::size::EQ_W;
/// Высота окна, px.
pub const HEIGHT: f32 = theme::size::EQ_H;
/// Тумблер ON: левая граница.
pub const ON_LEFT: f32 = 12.0;
/// Тумблер ON: правая граница.
pub const ON_RIGHT: f32 = 52.0;
/// Тумблер AUTO: левая граница.
pub const AUTO_LEFT: f32 = 58.0;
/// Тумблер AUTO: правая граница.
pub const AUTO_RIGHT: f32 = 110.0;
/// Тумблеры: верхняя граница.
pub const TOGGLE_TOP: f32 = 31.0;
/// Тумблеры: нижняя граница.
pub const TOGGLE_BOTTOM: f32 = 51.0;
/// Селектор пресета: левая граница.
pub const PRESET_LEFT: f32 = 118.0;
/// Селектор пресета: правая граница.
pub const PRESET_RIGHT: f32 = 238.0;
/// Селектор пресета: высота.
pub const PRESET_HEIGHT: f32 = 20.0;
/// «СБРОС»: правый край.
pub const RESET_X: f32 = 408.0;
/// «СБРОС»: центр по вертикали.
pub const RESET_Y: f32 = 41.0;
/// Селектор пресета: верхняя граница (на линии тумблеров, E-3).
pub const PRESET_TOP: f32 = RESET_Y - PRESET_HEIGHT / 2.0;
/// Шкала дБ: x.
pub const SCALE_X: f32 = 12.0;
/// Дорожка полос: верх.
pub const GRID_TOP: f32 = 70.0;
/// Дорожка полос: низ.
pub const GRID_BOTTOM: f32 = 142.0;
/// Preamp: центр по горизонтали.
pub const PREAMP_X: f32 = 46.0;
/// Первая полоса: центр по горизонтали.
pub const BAND_FIRST_X: f32 = 74.0;
/// Шаг между полосами.
pub const BAND_STEP: f32 = 36.0;
/// Число полос.
pub const BAND_COUNT: usize = 10;
/// Разделитель preamp: x.
pub const DIVIDER_X: f32 = 60.0;
/// Подписи частот: центр по вертикали.
pub const FREQUENCY_Y: f32 = 152.0;
/// Подпись PRE: центр по вертикали.
pub const PREAMP_LABEL_Y: f32 = 152.0;
/// Подпись футера: x.
pub const FOOTER_X: f32 = 12.0;
/// Подпись футера: центр по вертикали.
pub const FOOTER_Y: f32 = 174.0;

/// Отступ шеврона от правого края селектора, px.
const CHEVRON_RIGHT_OFFSET: f32 = 14.0;
/// Шаг между точками шеврона по горизонтали, px.
const CHEVRON_STEP: f32 = 4.0;
/// Половина высоты шеврона, px.
const CHEVRON_HALF_H: f32 = 2.0;
/// Внутренний отступ текста пресета от левого края селектора, px.
const PRESET_TEXT_PAD: f32 = 10.0;
/// Радиус точки сетки, px (диаметр 1.4 px — спецификация E-6).
const GRID_DOT_R: f32 = 0.7;
/// Отступ разделителя от краёв дорожек, px (E-9: `y 66..146`).
const DIVIDER_PAD: f32 = theme::space::SMALL;
/// Полный размах шкалы дБ, дБ (сетка: от −20 до +20).
const DB_RANGE: f32 = 20.0;
/// Непрозрачность полос при выключенном эквалайзере (E-1 OFF, 45 %).
const DISABLED_OPACITY: f32 = 0.45;
/// Якорь подписи по центру.
const CENTER: Align2 = Align2::CENTER_CENTER;
/// Якорь подписи по правому краю.
const RIGHT: Align2 = Align2::RIGHT_CENTER;

/// Ключи подписей частот эквалайзера — по порядку полос.
///
/// Подписи — пользовательские строки (INV-9), поэтому берутся из i18n.
const FREQ_KEYS: [&str; BAND_COUNT] = [
    "window.eq.freq.1",
    "window.eq.freq.2",
    "window.eq.freq.3",
    "window.eq.freq.4",
    "window.eq.freq.5",
    "window.eq.freq.6",
    "window.eq.freq.7",
    "window.eq.freq.8",
    "window.eq.freq.9",
    "window.eq.freq.10",
];

/// Ключи подписей шкалы дБ — сверху вниз.
const SCALE_KEYS: [&str; 3] = [
    "window.eq.scale.plus",
    "window.eq.scale.zero",
    "window.eq.scale.minus",
];

/// Данные окна эквалайзера.
#[derive(Clone, Debug)]
pub struct EqView<'a> {
    /// Включён ли эквалайзер.
    pub enabled: bool,
    /// Работает ли автоматический режим.
    pub auto: bool,
    /// Название пресета.
    pub preset: &'a str,
    /// Preamp: −1.0..=1.0.
    pub preamp: f32,
    /// Полосы: десять значений −1.0..=1.0.
    pub bands: [f32; BAND_COUNT],
}

/// Число управляемых полос: preamp и десять полос.
pub const CONTROL_COUNT: usize = BAND_COUNT + 1;

/// Ширина зоны клика «СБРОС», px.
const RESET_HIT_WIDTH: f32 = 56.0;
/// Горизонтальный отступ тултипа, px (`docs/02-ui-spec.md`, §8: 6×4).
const TOOLTIP_PAD_X: f32 = 6.0;
/// Вертикальный отступ тултипа, px.
const TOOLTIP_PAD_Y: f32 = theme::space::SMALL;
/// Смещение тултипа от курсора, px.
const TOOLTIP_OFFSET: f32 = theme::space::BASE;

/// Центр полосы по горизонтали: 0 — preamp, 1..=BAND_COUNT — полосы.
pub fn control_x(index: usize) -> f32 {
    if index == 0 {
        PREAMP_X
    } else {
        BAND_FIRST_X + (index - 1) as f32 * BAND_STEP
    }
}

/// Прямоугольник зоны захвата полосы: 0 — preamp, 1..=BAND_COUNT — полосы.
///
/// Зоны соседних полос не перекрываются: первая начинается от разделителя,
/// последняя заканчивается на правом поле окна (`x 408`).
pub fn control_rect(origin: Pos2, index: usize) -> Rect {
    let (left, right) = if index == 0 {
        (PREAMP_X - BAND_STEP / 2.0, DIVIDER_X)
    } else {
        let center = control_x(index);
        let left = if index == 1 {
            DIVIDER_X
        } else {
            center - BAND_STEP / 2.0
        };
        let right = if index == BAND_COUNT {
            WIDTH - FOOTER_X
        } else {
            center + BAND_STEP / 2.0
        };
        (left, right)
    };
    Rect::from_min_max(
        origin + Vec2::new(left, GRID_TOP - theme::TITLE_BAR_H),
        origin + Vec2::new(right, GRID_BOTTOM - theme::TITLE_BAR_H),
    )
}

/// Полоса под указателем: 0 — preamp, 1..=BAND_COUNT — полосы.
pub fn control_at(origin: Pos2, pointer: Pos2) -> Option<usize> {
    (0..CONTROL_COUNT).find(|&index| control_rect(origin, index).contains(pointer))
}

/// Вертикальная координата значения полосы: +1 — верх, −1 — низ.
fn grid_y(origin: Pos2, value: f32) -> f32 {
    let top = origin.y + GRID_TOP - theme::TITLE_BAR_H;
    let bottom = origin.y + GRID_BOTTOM - theme::TITLE_BAR_H;
    let middle = (top + bottom) / 2.0;
    let half = (bottom - top) / 2.0;
    middle - value.clamp(-1.0, 1.0) * half
}

/// Значение полосы по вертикальной координате указателя: −1.0..=1.0.
pub fn value_from_y(origin: Pos2, y: f32) -> f32 {
    let top = origin.y + GRID_TOP - theme::TITLE_BAR_H;
    let bottom = origin.y + GRID_BOTTOM - theme::TITLE_BAR_H;
    let middle = (top + bottom) / 2.0;
    let half = (bottom - top) / 2.0;
    ((middle - y) / half).clamp(-1.0, 1.0)
}

/// Прямоугольник ползунка полосы при значении `value` (−1.0..=1.0).
///
/// По нему ловится двойной клик-сброс (`docs/02-ui-spec.md`, §3).
pub fn knob_rect(origin: Pos2, index: usize, value: f32) -> Rect {
    Rect::from_center_size(
        Pos2::new(origin.x + control_x(index), grid_y(origin, value)),
        Vec2::new(slider::BAND_KNOB_W, slider::BAND_KNOB_H),
    )
}

/// Прямоугольник кнопки «СБРОС» (`E-4`).
pub fn reset_rect(origin: Pos2) -> Rect {
    let center_y = origin.y + RESET_Y - theme::TITLE_BAR_H;
    Rect::from_min_max(
        Pos2::new(
            origin.x + RESET_X - RESET_HIT_WIDTH,
            center_y - PRESET_HEIGHT / 2.0,
        ),
        Pos2::new(origin.x + RESET_X, center_y + PRESET_HEIGHT / 2.0),
    )
}

/// Тултип над полосой: `1 кГц · +3.5 дБ` (`docs/02-ui-spec.md`, §3 и §8).
///
/// Не выходит за пределы окна: смещается внутрь, если курсор у края.
pub fn draw_tooltip(ui: &egui::Ui, palette: &Palette, window: Rect, anchor: Pos2, text: &str) {
    let font = body_font(TypeScale::footnote());
    let color = theme::to_color32(palette.text_primary);
    let text_size = ui.ctx().fonts(|fonts| {
        fonts
            .layout_no_wrap(text.to_owned(), font.clone(), color)
            .size()
    });
    let pad = Vec2::new(TOOLTIP_PAD_X, TOOLTIP_PAD_Y);
    let size = text_size + pad * 2.0;
    let mut pos = anchor + Vec2::new(TOOLTIP_OFFSET, -TOOLTIP_OFFSET - size.y);
    pos.x = pos
        .x
        .clamp(window.left(), (window.right() - size.x).max(window.left()));
    pos.y = pos
        .y
        .clamp(window.top(), (window.bottom() - size.y).max(window.top()));
    let rect = Rect::from_min_size(pos, size);
    let radius = CornerRadius::same(theme::radius::CONTROL as u8);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, theme::to_color32(palette.surface_alt));
    painter.rect_stroke(
        rect,
        radius,
        egui::Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.border)),
        egui::StrokeKind::Inside,
    );
    painter.text(rect.center(), CENTER, text, font, color);
}

/// Нарисовать окно эквалайзера.
pub fn draw(ui: &egui::Ui, palette: &Palette, view: &EqView) {
    // Содержимое рисуется ниже титульной полосы: начало области содержимого —
    // `окно.min.y + 29`, а координаты таблицы переводятся как
    // `y_содержимого = y_окна − 29` (дизайн-спека, §6).
    let window = ui.max_rect();
    let origin = Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H);
    draw_toggles(ui, palette, view, origin);
    draw_preset(ui, palette, view, origin);
    draw_scale(ui, palette, origin);
    draw_grid(ui, palette, origin);
    draw_bands(ui, palette, view, origin);
    draw_labels(ui, palette, origin);
}

/// Тумблеры ON и AUTO.
fn draw_toggles(ui: &egui::Ui, palette: &Palette, view: &EqView, origin: Pos2) {
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::radius::CONTROL as u8);
    let top = TOGGLE_TOP - theme::TITLE_BAR_H;
    let bottom = TOGGLE_BOTTOM - theme::TITLE_BAR_H;

    // E-1: включён — заливка `accent` и текст `on_accent`; выключен —
    // рамка `border` и текст `textMuted`.
    let on = Rect::from_min_max(
        origin + Vec2::new(ON_LEFT, top),
        origin + Vec2::new(ON_RIGHT, bottom),
    );
    if view.enabled {
        painter.rect_filled(on, radius, theme::to_color32(palette.accent));
    } else {
        painter.rect_stroke(
            on,
            radius,
            egui::Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.border)),
            egui::StrokeKind::Inside,
        );
    }
    let on_color = if view.enabled {
        theme::to_color32(palette.on_accent)
    } else {
        theme::to_color32(palette.text_muted)
    };
    draw_caption(ui, on.center(), CENTER, "window.eq.on", on_color);

    // E-2: как E-1, но активное состояние — рамка `accent` и текст `accent`.
    let auto = Rect::from_min_max(
        origin + Vec2::new(AUTO_LEFT, top),
        origin + Vec2::new(AUTO_RIGHT, bottom),
    );
    let auto_border = if view.auto {
        theme::to_color32(palette.accent)
    } else {
        theme::to_color32(palette.border)
    };
    let auto_color = if view.auto {
        theme::to_color32(palette.accent)
    } else {
        theme::to_color32(palette.text_muted)
    };
    painter.rect_stroke(
        auto,
        radius,
        egui::Stroke::new(theme::stroke::HAIRLINE, auto_border),
        egui::StrokeKind::Inside,
    );
    draw_caption(ui, auto.center(), CENTER, "window.eq.auto", auto_color);
}

/// Селектор пресета и «СБРОС».
fn draw_preset(ui: &egui::Ui, palette: &Palette, view: &EqView, origin: Pos2) {
    let painter = ui.painter();
    let top = PRESET_TOP - theme::TITLE_BAR_H;
    let preset = Rect::from_min_max(
        origin + Vec2::new(PRESET_LEFT, top),
        origin + Vec2::new(PRESET_RIGHT, top + PRESET_HEIGHT),
    );
    painter.rect_filled(
        preset,
        CornerRadius::same(theme::radius::CONTROL as u8),
        theme::to_color32(palette.surface_sunken),
    );
    painter.text(
        preset.left_top() + Vec2::new(PRESET_TEXT_PAD, PRESET_HEIGHT / 2.0),
        Align2::LEFT_CENTER,
        view.preset.to_owned(),
        body_font(TypeScale::footnote()),
        theme::to_color32(palette.text_primary),
    );
    let muted = theme::to_color32(palette.text_muted);
    // Шеврон: ломаная из двух отрезков, как в эталоне
    // `cv.line([(x+220, oy-2), (x+224, oy+2), (x+228, oy-2)], ..., 1.2)`.
    let tip = Pos2::new(preset.right() - CHEVRON_RIGHT_OFFSET, preset.center().y);
    let chevron = [
        tip + Vec2::new(-CHEVRON_STEP, -CHEVRON_HALF_H),
        tip + Vec2::new(0.0, CHEVRON_HALF_H),
        tip + Vec2::new(CHEVRON_STEP, -CHEVRON_HALF_H),
    ];
    for pair in chevron.windows(2) {
        painter.line_segment(
            [pair[0], pair[1]],
            egui::Stroke::new(theme::stroke::GLYPH, muted),
        );
    }

    let reset = origin + Vec2::new(RESET_X, RESET_Y - theme::TITLE_BAR_H);
    let reset_color = if ui.rect_contains_pointer(reset_rect(origin)) {
        theme::to_color32(palette.text_primary)
    } else {
        muted
    };
    draw_caption(ui, reset, RIGHT, "window.eq.reset", reset_color);
}

/// Шкала дБ: +20, 0, −20.
fn draw_scale(ui: &egui::Ui, palette: &Palette, origin: Pos2) {
    let painter = ui.painter();
    let middle = (GRID_TOP + GRID_BOTTOM) / 2.0;
    let positions = [GRID_TOP, middle, GRID_BOTTOM];
    for (key, y) in SCALE_KEYS.iter().zip(positions) {
        painter.text(
            origin + Vec2::new(SCALE_X, y - theme::TITLE_BAR_H),
            Align2::LEFT_CENTER,
            i18n::t(key),
            mono_font(TypeScale::mono_caption()),
            theme::to_color32(palette.text_muted),
        );
    }
}

/// Сетка: точки на горизонталях +20, +10, 0, −10, −20, по одной на полосу.
fn draw_grid(ui: &egui::Ui, palette: &Palette, origin: Pos2) {
    let painter = ui.painter();
    let middle = (GRID_TOP + GRID_BOTTOM) / 2.0;
    let half = (GRID_BOTTOM - GRID_TOP) / 2.0;
    // Спецификация E-6: «`divider` смешанный с `surface` (35 %)» — то есть
    // 65 % `divider` и 35 % `surface`. Эталон это `blend(divider, surface, 0.35)`,
    // а `blend(a, b, t) = (1 − t)·a + t·b`. `to_color32_alpha` трактует долю
    // как долю САМОГО цвета, поэтому здесь 0.65, а не 0.35.
    let color = theme::to_color32_alpha(palette.divider, 0.65);
    for value in [DB_RANGE, DB_RANGE / 2.0, 0.0, -DB_RANGE / 2.0, -DB_RANGE] {
        let y = origin.y + middle - value / DB_RANGE * half - theme::TITLE_BAR_H;
        for step in 0..BAND_COUNT {
            let x = origin.x + BAND_FIRST_X + step as f32 * BAND_STEP;
            painter.circle_filled(Pos2::new(x, y), GRID_DOT_R, color);
        }
    }
}

/// Preamp и десять полос.
fn draw_bands(ui: &egui::Ui, palette: &Palette, view: &EqView, origin: Pos2) {
    let painter = ui.painter();
    let top = GRID_TOP - theme::TITLE_BAR_H;
    let bottom = GRID_BOTTOM - theme::TITLE_BAR_H;
    // E-1 OFF гасит E-7/E-8 до 45 % непрозрачности; ввод блокирует
    // `eq_input` (docs/02-ui-spec.md, §3).
    let opacity = if view.enabled { 1.0 } else { DISABLED_OPACITY };

    let divider = Rect::from_min_max(
        origin + Vec2::new(DIVIDER_X, top - DIVIDER_PAD),
        origin + Vec2::new(DIVIDER_X + theme::stroke::HAIRLINE, bottom + DIVIDER_PAD),
    );
    painter.rect_filled(
        divider,
        CornerRadius::ZERO,
        theme::to_color32(palette.divider),
    );

    let preamp = Rect::from_min_max(
        origin + Vec2::new(PREAMP_X - slider::BAND_WIDTH / 2.0, top),
        origin + Vec2::new(PREAMP_X + slider::BAND_WIDTH / 2.0, bottom),
    );
    let preamp_band = Band {
        track: preamp,
        value: view.preamp,
    };
    slider::draw_band_with_opacity(ui, palette, &preamp_band, opacity);

    for (index, value) in view.bands.iter().enumerate() {
        let center = origin.x + BAND_FIRST_X + index as f32 * BAND_STEP;
        let track = Rect::from_min_max(
            origin + Vec2::new(center - slider::BAND_WIDTH / 2.0, top),
            origin + Vec2::new(center + slider::BAND_WIDTH / 2.0, bottom),
        );
        let band = Band {
            track,
            value: *value,
        };
        slider::draw_band_with_opacity(ui, palette, &band, opacity);
    }
}

/// Подписи частот, PRE и футера.
fn draw_labels(ui: &egui::Ui, palette: &Palette, origin: Pos2) {
    let painter = ui.painter();
    let font = mono_font(TypeScale::mono_caption());

    for (index, key) in FREQ_KEYS.iter().enumerate() {
        let center = origin.x + BAND_FIRST_X + index as f32 * BAND_STEP;
        painter.text(
            Pos2::new(center, origin.y + FREQUENCY_Y - theme::TITLE_BAR_H),
            Align2::CENTER_CENTER,
            i18n::t(key),
            font.clone(),
            theme::to_color32(palette.text_muted),
        );
    }

    painter.text(
        Pos2::new(
            origin.x + PREAMP_X,
            origin.y + PREAMP_LABEL_Y - theme::TITLE_BAR_H,
        ),
        Align2::CENTER_CENTER,
        i18n::t("window.eq.preamp"),
        font,
        theme::to_color32(palette.text_muted),
    );

    painter.text(
        origin + Vec2::new(FOOTER_X, FOOTER_Y - theme::TITLE_BAR_H),
        Align2::LEFT_CENTER,
        i18n::t("window.eq.footer"),
        body_font(TypeScale::caption()),
        theme::to_color32(palette.text_muted),
    );
}

/// Подпись `captionUpper`: трекинг 0.6 px, полужирное начертание.
///
/// Единственное место, где рисуется трекинг (C8).
fn draw_caption(ui: &egui::Ui, pos: Pos2, anchor: Align2, key: &str, color: Color32) {
    draw_tracked(
        ui,
        pos,
        anchor,
        &i18n::t(key),
        bold_font(TypeScale::caption()),
        color,
        theme::CAPTION_TRACKING,
    );
}
