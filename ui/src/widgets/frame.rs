//! Рамка окна: корпус, титульная полоса, грип перетаскивания, кнопки окна.
//!
//! Геометрия — по `docs/02-ui-spec.md`, §1. Окна без системного декора
//! (ADR-0005), поэтому титул рисуется здесь и одновременно служит зоной
//! перетаскивания окна.
//!
//! Корпус и рамка рисует сам виджет: и приложение, и golden-снимки зовут
//! один и тот же код, поэтому снимок совпадает с тем, что видно в окне.

use egui::{Align2, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::theme::{self, Palette, TypeScale};
use crate::widgets::text;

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

/// Кнопка окна в рамке: цель хит-зоны кнопки и её подсказки.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameButton {
    /// Свернуть.
    Minimize,
    /// Развернуть.
    Maximize,
    /// Закрыть.
    Close,
}

/// Горизонтальная ширина хит-зоны кнопок окна: равна минимальному шагу между
/// центрами «Развернуть» (`w - 31.5`) и «Закрыть» (`w - 14.5`), поэтому
/// хит-зоны остаются строго по центру глифов и не перекрываются.
const BUTTON_HIT_W: f32 = 17.0;

/// Центр глифа кнопки окна.
fn glyph_center(window: Rect, button: FrameButton) -> Pos2 {
    let (right_offset, width) = match button {
        FrameButton::Minimize => (MINIMIZE_RIGHT, MINIMIZE_WIDTH),
        FrameButton::Maximize => (MAXIMIZE_RIGHT, MAXIMIZE_WIDTH),
        FrameButton::Close => (CLOSE_RIGHT, CLOSE_WIDTH),
    };
    Pos2::new(
        window.right() - right_offset - width / 2.0,
        window.min.y + TITLE_HEIGHT / 2.0,
    )
}

/// Прямоугольник хит-зоны кнопки окна: симметрично вокруг центра глифа
/// (`BUTTON_HIT_W × BUTTON_HIT`), без перекрытия между соседними кнопками.
///
/// Координаты — от правого края окна (`docs/02-ui-spec.md`, §1): закрыть —
/// `w-19 … w-10`, свернуть — `w-56 … w-46`, развернуть — `w-36 … w-27`.
pub fn button_rect(window: Rect, button: FrameButton) -> Rect {
    Rect::from_center_size(
        glyph_center(window, button),
        Vec2::new(BUTTON_HIT_W, BUTTON_HIT),
    )
}

/// Глиф кнопки: прямоугольник `size` вокруг центра глифа.
fn glyph_rect(window: Rect, button: FrameButton, size: Vec2) -> Rect {
    Rect::from_center_size(glyph_center(window, button), size)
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
    show_minimize: bool,
    show_maximize: bool,
    native_drag: bool,
}

impl WindowFrame {
    /// Рамка с заголовком окна.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            show_minimize: true,
            show_maximize: false,
            native_drag: true,
        }
    }

    /// Показывать ли кнопку «свернуть» (только у главного окна).
    pub fn with_minimize(mut self, show: bool) -> Self {
        self.show_minimize = show;
        self
    }

    /// Показывать ли кнопку «развернуть».
    pub fn with_maximize(mut self, show: bool) -> Self {
        self.show_maximize = show;
        self
    }

    /// Перетаскивает ли окно сама ОС (`ViewportCommand::StartDrag`).
    ///
    /// Для трёх окон приложения выключено: перетаскиванием и прилипанием
    /// управляет `app` через `OuterPosition`.
    pub fn with_native_drag(mut self, native: bool) -> Self {
        self.native_drag = native;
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

        // Корпус окна — весь прямоугольник, без скругления: клиентская
        // область frameless-окна непрозрачна, и скруглённые углы остались бы
        // неокрашенными — видны как чёрные точки
        // (`docs/adr/0018-window-frame-rectangle.md`).
        painter.rect_filled(full, CornerRadius::ZERO, theme::to_color32(palette.surface));

        // Титульная полоса — без скругления: корпус окна прямой, и
        // скруглённая полоса оставила бы неокрашенные углы — чёрные точки
        // (`docs/adr/0018-window-frame-rectangle.md`).
        painter.rect_filled(
            title_rect,
            CornerRadius::ZERO,
            theme::to_color32(palette.panel_header),
        );

        painter.hline(
            egui::emath::Rangef::new(title_rect.left(), title_rect.right()),
            title_rect.max.y,
            Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.divider)),
        );

        self.draw_grip(ui, palette, title_rect);
        self.draw_title(ui, palette, title_rect);
        let action = self.draw_buttons(ui, palette, title_rect);

        // Перетаскивание окна за титульную полосу: зона видимых кнопок исключена
        // целиком, иначе перетаскивание перехватывает нажатия (зона
        // перетаскивания регистрируется позже и забирает нажатие).
        let leftmost_button = if self.show_minimize {
            FrameButton::Minimize
        } else if self.show_maximize {
            FrameButton::Maximize
        } else {
            FrameButton::Close
        };
        let buttons_left = button_rect(ui.max_rect(), leftmost_button).left();
        let drag_rect =
            Rect::from_min_max(title_rect.min, Pos2::new(buttons_left, title_rect.max.y));
        let drag = ui.interact(
            drag_rect,
            ui.id().with("title_bar"),
            Sense::click_and_drag(),
        );
        if self.native_drag && drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        FrameOutcome { drag, action }
    }

    /// Грип перетаскивания: шесть точек 2×2.
    fn draw_grip(&self, ui: &egui::Ui, palette: &Palette, title_rect: Rect) {
        let color = theme::to_color32(palette.text_muted);
        for row in 0..2 {
            for col in 0..3 {
                let x = title_rect.min.x + GRIP_LEFT + col as f32 * 3.0;
                let y = title_rect.min.y + GRIP_TOP + row as f32 * 3.0;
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
        text::draw_tracked(
            ui,
            Pos2::new(title_rect.min.x + TITLE_LEFT, title_rect.center().y),
            Align2::LEFT_CENTER,
            &self.title.to_uppercase(),
            theme::body_font(TypeScale::caption()),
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
    fn draw_buttons(&self, ui: &mut egui::Ui, palette: &Palette, _title_rect: Rect) -> FrameAction {
        let window = ui.max_rect();
        let idle = theme::to_color32(palette.text_muted);
        let hover = theme::to_color32(palette.text_primary);

        let close = glyph_rect(window, FrameButton::Close, Vec2::new(CLOSE_WIDTH, 9.0));

        let mut minimize_response = None;
        if self.show_minimize {
            let minimize = glyph_rect(
                window,
                FrameButton::Minimize,
                Vec2::new(MINIMIZE_WIDTH, theme::stroke::HAIRLINE),
            );
            let response = self.button(
                ui,
                button_rect(window, FrameButton::Minimize),
                id_salt(ui, "minimize"),
            );
            ui.painter().rect_filled(
                minimize,
                CornerRadius::ZERO,
                if response.hovered() { hover } else { idle },
            );
            minimize_response = Some(response);
        }

        let mut maximize_response = None;
        if self.show_maximize {
            let maximize = glyph_rect(
                window,
                FrameButton::Maximize,
                Vec2::new(MAXIMIZE_WIDTH, 9.0),
            );
            let response = self.button(
                ui,
                button_rect(window, FrameButton::Maximize),
                id_salt(ui, "maximize"),
            );
            let color = if response.hovered() { hover } else { idle };
            ui.painter().rect_stroke(
                maximize,
                CornerRadius::ZERO,
                Stroke::new(theme::stroke::HAIRLINE, color),
                StrokeKind::Inside,
            );
            maximize_response = Some(response);
        }

        let close_response = self.button(
            ui,
            button_rect(window, FrameButton::Close),
            id_salt(ui, "close"),
        );
        let color = if close_response.hovered() {
            hover
        } else {
            idle
        };
        ui.painter().line_segment(
            [close.left_top(), close.right_bottom()],
            Stroke::new(theme::stroke::HAIRLINE, color),
        );
        ui.painter().line_segment(
            [close.right_top(), close.left_bottom()],
            Stroke::new(theme::stroke::HAIRLINE, color),
        );

        if close_response.clicked() {
            FrameAction::Close
        } else if maximize_response.is_some_and(|response| response.clicked()) {
            FrameAction::Maximize
        } else if minimize_response.is_some_and(|response| response.clicked()) {
            FrameAction::Minimize
        } else {
            FrameAction::None
        }
    }

    /// Хит-зона кнопки окна.
    fn button(&self, ui: &egui::Ui, hit: Rect, id: egui::Id) -> egui::Response {
        ui.interact(hit, id, Sense::click())
    }
}

/// Рамка окна: 1 px `border` внутри окна.
///
/// Отдельная функция, а не часть `WindowFrame::show`, потому что рисовать её
/// нужно последней: содержимое окна иначе её закрывает — и окно снова
/// сливается с фоном рабочего стола (`docs/02-ui-spec.md`, §1).
pub fn draw_border(ui: &egui::Ui, palette: &Palette) {
    ui.painter().rect_stroke(
        ui.max_rect(),
        CornerRadius::ZERO,
        Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.border)),
        StrokeKind::Inside,
    );
}

/// Уникальный идентификатор виджета внутри окна.
fn id_salt(ui: &egui::Ui, name: &str) -> egui::Id {
    ui.id().with(name)
}
