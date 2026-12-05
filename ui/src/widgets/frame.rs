//! Рамка окна: титульная полоса, грип перетаскивания, кнопки окна.
//!
//! Геометрия — по `docs/02-ui-spec.md`, §1. Окна без системного декора
//! (ADR-0005), поэтому титул рисуется здесь и одновременно служит зоной
//! перетаскивания окна.

use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

use crate::theme::{self, Palette, TypeScale};

/// Высота титульной полосы окна.
pub const TITLE_HEIGHT: f32 = 29.0;
/// Левая граница зоны грипа перетаскивания.
pub const GRIP_LEFT: f32 = 12.0;
/// Правая граница зоны грипа перетаскивания.
pub const GRIP_RIGHT: f32 = 20.0;
/// Верхняя граница зоны грипа перетаскивания.
pub const GRIP_TOP: f32 = 12.0;
/// Нижняя граница зоны грипа перетаскивания.
pub const GRIP_BOTTOM: f32 = 17.0;
/// Отступ заголовка от левого края окна.
pub const TITLE_LEFT: f32 = 30.0;
/// Отступ кнопки «свернуть» от правого края окна.
pub const MINIMIZE_RIGHT: f32 = 46.0;
/// Ширина зоны кнопки «свернуть».
pub const MINIMIZE_WIDTH: f32 = 10.0;
/// Отступ кнопки «развернуть» от правого края окна.
pub const MAXIMIZE_RIGHT: f32 = 27.0;
/// Ширина зоны кнопки «развернуть».
pub const MAXIMIZE_WIDTH: f32 = 9.0;
/// Отступ кнопки «закрыть» от правого края окна.
pub const CLOSE_RIGHT: f32 = 10.0;
/// Ширина зоны кнопки «закрыть».
pub const CLOSE_WIDTH: f32 = 9.0;
/// Размер хит-зоны кнопок окна (больше глифа).
pub const BUTTON_HIT: f32 = 22.0;

/// Действие, запрошенное кнопками окна.
///
/// Рамка только сообщает о нажатии: политику (выход из приложения или
/// скрытие окна) решает крейт `app` — правило INV-5.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameAction {
    /// Ничего не нажато.
    #[default]
    None,
    /// Свернуть окно.
    Minimize,
    /// Развернуть окно.
    Maximize,
    /// Закрыть окно.
    Close,
}

/// Результат отрисовки рамки: ответ зоны перетаскивания и действие кнопки.
#[derive(Clone, Debug)]
pub struct FrameOutcome {
    /// Ответ зоны титульной полосы — она же отвечает за перетаскивание окна.
    pub drag: egui::Response,
    /// Что запросили кнопки окна.
    pub action: FrameAction,
}

/// Рамка окна: титульная полоса и кнопки окна.
#[derive(Clone, Debug)]
pub struct WindowFrame {
    title: String,
    show_maximize: bool,
}

impl WindowFrame {
    /// Рамка с заголовком окна.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            show_maximize: false,
        }
    }

    /// Показывать ли кнопку «развернуть» (только у плейлиста).
    pub fn with_maximize(mut self, show: bool) -> Self {
        self.show_maximize = show;
        self
    }

    /// Отрисовать рамку в текущем `Ui`.
    ///
    /// Возвращает ответ зоны титульной полосы (он же отвечает за
    /// перетаскивание окна) и действие, запрошенное кнопками окна.
    pub fn show(&self, ui: &mut egui::Ui, palette: &Palette) -> FrameOutcome {
        let full = ui.max_rect();
        let title_rect =
            Rect::from_min_max(full.min, Pos2::new(full.max.x, full.min.y + TITLE_HEIGHT));
        let painter = ui.painter();

        painter.rect_filled(
            title_rect,
            CornerRadius {
                nw: theme::radius::PANEL as u8,
                ne: theme::radius::PANEL as u8,
                sw: 0,
                se: 0,
            },
            theme::to_color32(palette.panel_header),
        );

        painter.hline(
            egui::emath::Rangef::new(title_rect.left(), title_rect.right()),
            title_rect.max.y,
            Stroke::new(1.0_f32, theme::to_color32(palette.divider)),
        );

        self.draw_grip(ui, palette, title_rect);
        self.draw_title(ui, palette, title_rect);
        let action = self.draw_buttons(ui, palette, title_rect);

        // Перетаскивание окна за титульную полосу: зона кнопок исключена
        // целиком, иначе перетаскивание перехватывает нажатия (зона
        // перетаскивания регистрируется позже и забирает нажатие).
        let buttons_left = title_rect.right() - MINIMIZE_RIGHT - MINIMIZE_WIDTH / 2.0 - BUTTON_HIT;
        let drag_rect =
            Rect::from_min_max(title_rect.min, Pos2::new(buttons_left, title_rect.max.y));
        let drag = ui.interact(
            drag_rect,
            ui.id().with("title_bar"),
            Sense::click_and_drag(),
        );
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        FrameOutcome { drag, action }
    }

    /// Грип перетаскивания: шесть точек 2×2.
    fn draw_grip(&self, ui: &egui::Ui, palette: &Palette, _title_rect: Rect) {
        let color = theme::to_color32(palette.text_muted);
        for row in 0..2 {
            for col in 0..3 {
                let x = GRIP_LEFT + col as f32 * 3.0;
                let y = GRIP_TOP + row as f32 * 3.0;
                ui.painter().rect_filled(
                    Rect::from_min_size(Pos2::new(x, y), Vec2::splat(2.0)),
                    CornerRadius::ZERO,
                    color,
                );
            }
        }
    }

    /// Заголовок окна: `captionUpper`, трекинг 0,6 px.
    fn draw_title(&self, ui: &egui::Ui, palette: &Palette, title_rect: Rect) {
        text_tracked(
            ui,
            TITLE_LEFT,
            title_rect.center().y,
            &self.title.to_uppercase(),
            TypeScale::caption(),
            theme::to_color32(palette.text_muted),
            theme::CAPTION_TRACKING,
        );
    }

    /// Кнопки окна: свернуть, развернуть, закрыть.
    ///
    /// Координаты — от правого края окна (`docs/02-ui-spec.md`, §1):
    /// закрыть — `w-19 … w-10`, свернуть — `w-56 … w-46`.
    ///
    /// Возвращает запрошенное действие: команды вьюпорта отправляет
    /// вызывающий — политика закрытия живёт в крейте `app`.
    fn draw_buttons(&self, ui: &mut egui::Ui, palette: &Palette, title_rect: Rect) -> FrameAction {
        let right = title_rect.right();
        let center_y = title_rect.center().y;
        let idle = theme::to_color32(palette.text_muted);
        let hover = theme::to_color32(palette.text_primary);

        let minimize = Rect::from_min_max(
            Pos2::new(right - MINIMIZE_RIGHT - MINIMIZE_WIDTH, center_y - 0.5),
            Pos2::new(right - MINIMIZE_RIGHT, center_y + 0.5),
        );
        let close = Rect::from_min_max(
            Pos2::new(right - CLOSE_RIGHT - CLOSE_WIDTH, center_y - 4.5),
            Pos2::new(right - CLOSE_RIGHT, center_y + 4.5),
        );

        let minimize_response = self.button(ui, minimize, id_salt(ui, "minimize"));
        ui.painter().rect_filled(
            minimize,
            CornerRadius::ZERO,
            if minimize_response.hovered() {
                hover
            } else {
                idle
            },
        );

        let mut maximize_response = None;
        if self.show_maximize {
            let maximize = Rect::from_min_max(
                Pos2::new(right - MAXIMIZE_RIGHT - MAXIMIZE_WIDTH, center_y - 4.5),
                Pos2::new(right - MAXIMIZE_RIGHT, center_y + 4.5),
            );
            let response = self.button(ui, maximize, id_salt(ui, "maximize"));
            let color = if response.hovered() { hover } else { idle };
            ui.painter().rect_stroke(
                maximize,
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, color),
                StrokeKind::Inside,
            );
            maximize_response = Some(response);
        }

        let close_response = self.button(ui, close, id_salt(ui, "close"));
        let color = if close_response.hovered() {
            hover
        } else {
            idle
        };
        ui.painter().line_segment(
            [close.left_top(), close.right_bottom()],
            Stroke::new(1.0_f32, color),
        );
        ui.painter().line_segment(
            [close.right_top(), close.left_bottom()],
            Stroke::new(1.0_f32, color),
        );

        if close_response.clicked() {
            FrameAction::Close
        } else if maximize_response.is_some_and(|response| response.clicked()) {
            FrameAction::Maximize
        } else if minimize_response.clicked() {
            FrameAction::Minimize
        } else {
            FrameAction::None
        }
    }

    /// Хит-зона кнопки: 22×22, больше глифа.
    fn button(&self, ui: &egui::Ui, glyph: Rect, id: egui::Id) -> egui::Response {
        let hit = Rect::from_center_size(glyph.center(), Vec2::splat(BUTTON_HIT));
        ui.interact(hit, id, Sense::click())
    }
}

/// Уникальный идентификатор виджета внутри окна.
fn id_salt(ui: &egui::Ui, name: &str) -> egui::Id {
    ui.id().with(name)
}

/// Текст с дополнительным трекингом: egui не умеет межбуквенный интервал,
/// поэтому глифы ставятся вручную.
fn text_tracked(
    ui: &egui::Ui,
    x: f32,
    center_y: f32,
    text: &str,
    size: f32,
    color: Color32,
    tracking: f32,
) {
    let font = FontId::new(size, FontFamily::Proportional);
    let mut widths = Vec::with_capacity(text.chars().count());
    ui.ctx().fonts(|fonts| {
        for ch in text.chars() {
            widths.push(fonts.glyph_width(&font, ch));
        }
    });

    let mut cursor = x;
    for (ch, width) in text.chars().zip(widths) {
        ui.painter().text(
            Pos2::new(cursor, center_y),
            Align2::LEFT_CENTER,
            ch.to_string(),
            font.clone(),
            color,
        );
        cursor += width + tracking;
    }
}
