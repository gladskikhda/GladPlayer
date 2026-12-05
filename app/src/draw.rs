//! Отрисовка окна: рамка, заголовок, горячие клавиши, ресайз.
//!
//! Здесь живёт всё, что общее у трёх окон. Политика закрытия решается
//! в крейте `app` (INV-5): рамка сообщает действие, `windows::outcome_for`
//! превращает его в решение, `app` его выполняет.

use eframe::egui::{self, Pos2, Rect, Vec2, ViewportId};
use gladplayer_ui::i18n;
use gladplayer_ui::theme::{self, Theme};
use gladplayer_ui::widgets::frame::{FrameAction, WindowFrame};
use gladplayer_ui::widgets::{eq, player, playlist};

use crate::demo;
use crate::layout::{self, WindowKind};
use crate::state::{SharedState, WindowBox, lock};
use crate::windows::{self, WindowOutcome, WindowSpec};

/// Толщина зоны ресайза, px.
const RESIZE_THICKNESS: f32 = 4.0;

/// Отрисовать окно: рамка, заголовок, горячие клавиши.
pub fn draw_window(ctx: &egui::Context, spec: WindowSpec, state: &SharedState) {
    let theme = {
        let guard = lock(state);
        Theme::resolve(guard.theme, guard.system_dark)
    };

    handle_shortcuts(ctx, state);
    handle_close_request(ctx, spec, state);

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let palette = theme.palette;
            ui.painter().rect_filled(
                ui.max_rect(),
                egui::CornerRadius::same(theme::radius::PANEL as u8),
                theme::to_color32(palette.surface),
            );
            let outcome = WindowFrame::new(i18n::t(spec.title_key))
                .with_maximize(spec.kind == WindowKind::Playlist)
                .show(ui, palette);
            apply_outcome(ctx, spec, outcome.action, state);
            draw_content(ui, palette, spec);
            if spec.resizable {
                resize_handles(ui, ctx, spec);
            }
        });
}

/// Содержимое окна: в M0-5 это фиктивные данные (`crate::demo`).
///
/// Что показывать, решает вызывающий (INV-5): виджет содержимого только
/// рисует переданные данные.
fn draw_content(ui: &mut egui::Ui, palette: &theme::Palette, spec: WindowSpec) {
    match spec.kind {
        WindowKind::Player => player::draw(ui, palette, &demo::player()),
        WindowKind::Equalizer => eq::draw(ui, palette, &demo::equalizer()),
        WindowKind::Playlist => {
            // Счётчик собирается здесь: слово «треков» переводимо (INV-9).
            let counter = demo::playlist_counter();
            playlist::draw(ui, palette, &demo::playlist(&counter));
        }
    }
}

/// Применить действие кнопок окна: политику решает крейт `app` (INV-5).
fn apply_outcome(ctx: &egui::Context, spec: WindowSpec, action: FrameAction, state: &SharedState) {
    match windows::outcome_for(spec.kind, action) {
        WindowOutcome::None => {}
        WindowOutcome::Minimize => {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        WindowOutcome::Maximize => {
            toggle_maximize(ctx, state);
        }
        WindowOutcome::Exit => {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, egui::ViewportCommand::Close);
        }
        WindowOutcome::Hide(kind) => {
            windows::hide(state, kind);
            ctx.request_repaint_of(ViewportId::ROOT);
        }
    }
}

/// Развернуть плейлист на весь экран или вернуть прежний размер.
fn toggle_maximize(ctx: &egui::Context, state: &SharedState) {
    let area = monitor_area(ctx);
    let margin = theme::size::SNAP_DISTANCE;
    let minimum = windows::PLAYLIST.minimum.unwrap_or(Vec2::ZERO);
    let maximized = Vec2::new(
        (area.width() - margin * 2.0).max(minimum.x),
        (area.height() - margin * 2.0).max(minimum.y),
    );

    let (position, size) = {
        let mut state = lock(state);
        match state.playlist_restore.take() {
            Some(saved) => (saved.position, saved.size),
            None => {
                let current = ctx.input(|input| {
                    (
                        input.viewport().outer_rect.map(|rect| rect.min),
                        input.viewport().inner_rect.map(|rect| rect.size()),
                    )
                });
                let (Some(position), Some(size)) = current else {
                    return;
                };
                state.playlist_restore = Some(WindowBox { position, size });
                (area.min + Vec2::splat(margin), maximized)
            }
        }
    };
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(position));
}

/// Закрытие окна средствами ОС (Alt+F4) — то же, что крестик.
fn handle_close_request(ctx: &egui::Context, spec: WindowSpec, state: &SharedState) {
    if spec.kind == WindowKind::Player {
        return;
    }
    if !ctx.input(|input| input.viewport().close_requested()) {
        return;
    }
    windows::hide(state, spec.kind);
    ctx.request_repaint_of(ViewportId::ROOT);
}

/// Горячие клавиши: `E` — эквалайзер, `L` — плейлист.
///
/// egui доставляет клавиши только в сфокусированный вьюпорт, поэтому
/// обработчик один и для всех трёх окон.
fn handle_shortcuts(ctx: &egui::Context, state: &SharedState) {
    if ctx.wants_keyboard_input() {
        return;
    }
    let mut changed = None;
    ctx.input(|input| {
        if input.key_pressed(egui::Key::E) {
            changed = Some(WindowKind::Equalizer);
        } else if input.key_pressed(egui::Key::L) {
            changed = Some(WindowKind::Playlist);
        }
    });
    if let Some(kind) = changed {
        windows::toggle(state, kind);
        ctx.request_repaint_of(ViewportId::ROOT);
    }
}

/// Зоны ресайза у краёв окна: лево, право, низ.
///
/// Полосы краёв не перекрываются с титульной полосой, поэтому захват края
/// не отнимает перетаскивание окна.
fn resize_handles(ui: &mut egui::Ui, ctx: &egui::Context, spec: WindowSpec) {
    let Some(minimum) = spec.minimum else {
        return;
    };
    let window = ui.max_rect();
    let pointer = ctx.input(|input| input.pointer.hover_pos());
    for (edge, strip) in layout::edge_strips(window, RESIZE_THICKNESS) {
        let response = ui.interact(strip, ui.id().with(("resize", edge)), egui::Sense::drag());
        if response.hovered() {
            ui.ctx().set_cursor_icon(cursor_for(edge));
        }
        if !response.dragged() {
            continue;
        }
        let Some(pointer) = pointer else {
            continue;
        };
        let result = layout::resize(window, edge, pointer, minimum);
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(result.size));
        if let Some(position) = result.position {
            // `resize` считает в координатах окна — экранные добавляем сами.
            let origin = ctx.input(|input| input.viewport().outer_rect.map(|rect| rect.min));
            if let Some(origin) = origin {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(
                    origin + position.to_vec2(),
                ));
            }
        }
    }
}

/// Курсор изменения размера для края окна.
fn cursor_for(edge: layout::ResizeEdge) -> egui::CursorIcon {
    match edge {
        layout::ResizeEdge::Left | layout::ResizeEdge::Right => egui::CursorIcon::ResizeHorizontal,
        layout::ResizeEdge::Bottom => egui::CursorIcon::ResizeVertical,
    }
}

/// Прямоугольник монитора: egui отдаёт только полный размер экрана.
///
/// Рабочей области (без панели задач) API не даёт, а FFI запрещён
/// (INV-6) — поэтому окна привязываются к полному размеру экрана.
pub fn monitor_area(ctx: &egui::Context) -> Rect {
    let size = ctx.input(|input| input.viewport().monitor_size);
    match size {
        Some(size) => Rect::from_min_size(Pos2::ZERO, size),
        None => Rect::from_min_size(Pos2::ZERO, layout::FALLBACK_SCREEN),
    }
}

/// Тёмная ли системная тема.
pub fn system_dark(ctx: &egui::Context) -> bool {
    ctx.system_theme()
        .is_some_and(|theme| theme == egui::Theme::Dark)
}

/// Применить тему к контексту: egui разделяет стили по светлой и тёмной.
pub fn apply_theme(ctx: &egui::Context, theme: &Theme) {
    ctx.set_theme(if theme.dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    theme::apply(ctx, theme);
}
