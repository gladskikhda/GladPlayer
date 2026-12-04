//! Окно проигрывателя: frameless-окно 420×170.
//!
//! Окна без системного декора (ADR-0005), титульная полоса рисуется
//! виджетом `ui::widgets::frame::WindowFrame` (docs/02-ui-spec.md, §1–2).

use eframe::egui::{self, ViewportBuilder};
use eframe::{App, CreationContext, NativeOptions};

use gladplayer_ui::i18n;
use gladplayer_ui::theme::{self, Theme};
use gladplayer_ui::widgets::frame::{FrameAction, WindowFrame};

use crate::brand;
use crate::fonts;
use crate::state::AppState;

/// Приложение плеера: одно окно проигрывателя.
#[derive(Debug)]
pub struct PlayerApp {
    state: AppState,
}

impl PlayerApp {
    /// Создаёт приложение, применяет тему и системный шрифт.
    pub fn new(cc: &CreationContext<'_>) -> Self {
        let state = AppState::from_environment();
        let theme = Theme::resolve(state.theme, cc.egui_ctx.style().visuals.dark_mode);
        theme::apply(&cc.egui_ctx, &theme);
        cc.egui_ctx.set_fonts(fonts::system_fonts());
        Self { state }
    }
}

impl App for PlayerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let theme = Theme::resolve(self.state.theme, ctx.style().visuals.dark_mode);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                ui.painter().rect_filled(
                    ui.max_rect(),
                    egui::CornerRadius::same(theme::radius::PANEL as u8),
                    theme::to_color32(theme.palette.surface),
                );
                let outcome =
                    WindowFrame::new(i18n::t("window.player.title")).show(ui, theme.palette);
                match outcome.action {
                    FrameAction::Minimize => {
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                    FrameAction::Close => {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    FrameAction::Maximize | FrameAction::None => {}
                }
            });
    }
}

/// Параметры нативного окна: без декора, фиксированный размер.
pub fn native_options() -> NativeOptions {
    NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(brand::APP_NAME)
            .with_inner_size([theme::size::PLAYER_W, theme::size::PLAYER_H])
            .with_decorations(false)
            .with_resizable(false),
        ..Default::default()
    }
}
