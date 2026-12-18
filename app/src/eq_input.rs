//! Ввод в окне эквалайзера: тумблер `ON`, полосы, preamp и «СБРОС».
//!
//! Правила — `docs/02-ui-spec.md` §3: тумблер `ON` включает эквалайзер,
//! клик и перетаскивание задают значение, колесо — ±0.5 дБ, двойной клик
//! по ползунку сбрасывает полосу, «СБРОС» — все значения (INV-5).

use eframe::egui::{self, Pos2, Rect, Vec2};
use gladplayer_audio::{BAND_COUNT, BAND_RANGE_DB, EqBands, PREAMP_RANGE_DB};
use gladplayer_ui::theme;
use gladplayer_ui::widgets::eq;

use crate::audio_client::{self, AudioClient};
use crate::state::AppState;

/// Шаг изменения значения при перетаскивании, дБ (`docs/02-ui-spec.md`, §3).
pub const DRAG_STEP_DB: f32 = 0.1;
/// Шаг колеса над полосой, дБ.
pub const WHEEL_STEP_DB: f32 = 0.5;
/// Порог щелчка колеса: прокрутка меньше него — не шаг.
const SCROLL_CLICK: f32 = 1.0;

/// Начало координат содержимого окна эквалайзера.
fn content_origin(window: Rect) -> Pos2 {
    Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H)
}

fn range(index: usize) -> f32 {
    if index == 0 {
        PREAMP_RANGE_DB
    } else {
        BAND_RANGE_DB
    }
}

fn control_db(state: &AppState, index: usize) -> f32 {
    if index == 0 {
        state.eq.preamp_db
    } else {
        state.eq.bands[index - 1]
    }
}

fn control_norm(state: &AppState, index: usize) -> f32 {
    control_db(state, index) / range(index)
}

fn snap_db(value: f32, range: f32) -> f32 {
    let snapped = (value / DRAG_STEP_DB).round() * DRAG_STEP_DB;
    let clamped = snapped.clamp(-range, range);
    if clamped == 0.0 { 0.0 } else { clamped }
}

fn set_control_db(state: &mut AppState, client: &mut AudioClient, index: usize, db: f32) {
    let snapped = snap_db(db, range(index));
    if snapped == control_db(state, index) {
        return;
    }
    if index == 0 {
        state.eq.preamp_db = snapped;
    } else {
        state.eq.bands[index - 1] = snapped;
    }
    audio_client::apply_eq(client, state);
}

/// Обработать ввод окна эквалайзера: тумблер, сброс и полосы.
pub fn handle(ui: &egui::Ui, state: &mut AppState, client: &mut AudioClient) {
    let origin = content_origin(ui.max_rect());
    handle_toggle(ui, state, client, origin);
    handle_reset(ui, state, client, origin);
    if !state.eq.enabled {
        return;
    }
    let scroll = ui.input(|input| input.raw_scroll_delta.y);
    for index in 0..eq::CONTROL_COUNT {
        handle_control(ui, state, client, origin, index, scroll);
    }
}

fn handle_toggle(ui: &egui::Ui, state: &mut AppState, client: &mut AudioClient, origin: Pos2) {
    let on = Rect::from_min_max(
        origin + Vec2::new(eq::ON_LEFT, eq::TOGGLE_TOP - theme::TITLE_BAR_H),
        origin + Vec2::new(eq::ON_RIGHT, eq::TOGGLE_BOTTOM - theme::TITLE_BAR_H),
    );
    if ui
        .interact(on, ui.id().with("eq.on"), egui::Sense::click())
        .clicked()
    {
        toggle_eq(state, client);
    }
}

fn handle_reset(ui: &egui::Ui, state: &mut AppState, client: &mut AudioClient, origin: Pos2) {
    if ui
        .interact(
            eq::reset_rect(origin),
            ui.id().with("eq.reset"),
            egui::Sense::click(),
        )
        .clicked()
    {
        let flat = EqBands {
            enabled: state.eq.enabled,
            preamp_db: 0.0,
            bands: [0.0; BAND_COUNT],
        };
        if flat != state.eq {
            state.eq = flat;
            audio_client::apply_eq(client, state);
        }
    }
}

fn handle_control(
    ui: &egui::Ui,
    state: &mut AppState,
    client: &mut AudioClient,
    origin: Pos2,
    index: usize,
    scroll: f32,
) {
    let rect = eq::control_rect(origin, index);
    let response = ui.interact(
        rect,
        ui.id().with(("eq.control", index)),
        egui::Sense::click_and_drag(),
    );
    let current = control_norm(state, index);
    if let Some(pointer) = response.interact_pointer_pos {
        if response.double_clicked() && eq::knob_rect(origin, index, current).contains(pointer) {
            set_control_db(state, client, index, 0.0);
        } else if response.clicked() || response.dragged() {
            let db = eq::value_from_y(origin, pointer.y) * range(index);
            set_control_db(state, client, index, db);
        }
    }
    if response.hovered() && scroll.abs() >= SCROLL_CLICK {
        let delta = if scroll > 0.0 {
            WHEEL_STEP_DB
        } else {
            -WHEEL_STEP_DB
        };
        let next = control_db(state, index) + delta;
        set_control_db(state, client, index, next);
    }
}

/// Переключить эквалайзер и отправить параметры движку.
pub fn toggle_eq(state: &mut AppState, client: &mut AudioClient) {
    state.eq.enabled = !state.eq.enabled;
    audio_client::apply_eq(client, state);
}
