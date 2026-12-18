//! Ввод в окне эквалайзера: тумблер `ON`, полосы, preamp и «СБРОС».
//!
//! Правила — `docs/02-ui-spec.md` §3: тумблер `ON` включает эквалайзер,
//! клик и перетаскивание задают значение, колесо — ±0.5 дБ, двойной клик
//! по ползунку сбрасывает полосу, «СБРОС» — все значения (INV-5).

use std::time::{Duration, Instant};

use eframe::egui::{self, Pos2, Rect, Vec2};
use gladplayer_audio::eq::BAND_FREQUENCIES;
use gladplayer_audio::{BAND_COUNT, BAND_RANGE_DB, EqBands, PREAMP_RANGE_DB};
use gladplayer_ui::i18n;
use gladplayer_ui::theme::{self, Palette};
use gladplayer_ui::widgets::eq;

use crate::audio_client::{self, AudioClient};
use crate::eq_presets::FLAT_PRESET;
use crate::state::AppState;

/// Шаг изменения значения при перетаскивании, дБ (`docs/02-ui-spec.md`, §3).
pub const DRAG_STEP_DB: f32 = 0.1;
/// Шаг колеса над полосой, дБ.
pub const WHEEL_STEP_DB: f32 = 0.5;
/// Шаг стрелок клавиатуры, дБ.
pub const KEY_STEP_DB: f32 = 0.5;
/// Задержка появления тултипа (`docs/02-ui-spec.md`, §8).
pub const TOOLTIP_DELAY: Duration = Duration::from_millis(400);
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

pub(crate) fn set_control_db(
    state: &mut AppState,
    client: &mut AudioClient,
    index: usize,
    db: f32,
) {
    let snapped = snap_db(db, range(index));
    if snapped == control_db(state, index) {
        return;
    }
    if index == 0 {
        state.eq.preamp_db = snapped;
    } else {
        state.eq.bands[index - 1] = snapped;
    }
    // Ручная правка полосы или preamp — это уже «Свой» (D2).
    state.eq_preset = None;
    audio_client::apply_eq(client, state);
}

/// Обработать ввод окна эквалайзера: тумблер, сброс, полосы и клавиатуру.
pub fn handle(ui: &egui::Ui, palette: &Palette, state: &mut AppState, client: &mut AudioClient) {
    // Диалог «Сохранить как…» модальный: ввод внутри него обрабатывает
    // виджет, полосы и клавиатура заблокированы (D5).
    if state.eq_preset_dialog.is_some() {
        state.eq_hover = None;
        return;
    }
    let origin = content_origin(ui.max_rect());
    handle_toggle(ui, state, client, origin);
    handle_reset(ui, state, client, origin);
    // Открытое меню пресетов блокирует полосы, колесо, клавиши и тултип;
    // ON и «СБРОС» уже обработаны выше и закрыли меню (D4).
    if state.eq_preset_menu {
        state.eq_hover = None;
        return;
    }
    if !state.eq.enabled {
        state.eq_hover = None;
        return;
    }
    let scroll = ui.input(|input| input.raw_scroll_delta.y);
    for index in 0..eq::CONTROL_COUNT {
        handle_control(ui, state, client, origin, index, scroll);
    }
    handle_keys(ui, state, client);
    draw_tooltip(ui, palette, state);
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
        state.eq_preset_menu = false;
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
        state.eq_preset_menu = false;
        reset_all(state, client);
    }
}

/// Вернуть preamp и все полосы в 0 дБ, сохранив включение.
///
/// «СБРОС» выбирает `Flat` даже при уже плоских значениях (D2).
pub(crate) fn reset_all(state: &mut AppState, client: &mut AudioClient) {
    state.eq_preset = Some(FLAT_PRESET.to_owned());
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
    if response.clicked() || response.drag_started() {
        state.eq_focus = Some(index);
    }
    if response.hovered() {
        if !matches!(state.eq_hover, Some((old, _)) if old == index) {
            state.eq_hover = Some((index, Instant::now()));
        }
    } else if matches!(state.eq_hover, Some((old, _)) if old == index) {
        state.eq_hover = None;
    }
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

/// Клавиатура (`docs/02-ui-spec.md`, §3): `Tab` — между полосами,
/// `↑/↓` — ±0.5 дБ, `0` — сброс полосы, `Shift+0` — всех полос.
fn handle_keys(ui: &egui::Ui, state: &mut AppState, client: &mut AudioClient) {
    let (tab, shift, up, down, zero) = ui.input(|input| {
        (
            input.key_pressed(egui::Key::Tab),
            input.modifiers.shift,
            input.key_pressed(egui::Key::ArrowUp),
            input.key_pressed(egui::Key::ArrowDown),
            input.key_pressed(egui::Key::Num0),
        )
    });
    if tab {
        let step = if shift { eq::CONTROL_COUNT - 1 } else { 1 };
        state.eq_focus = Some(match state.eq_focus {
            Some(index) => (index + step) % eq::CONTROL_COUNT,
            None if shift => eq::CONTROL_COUNT - 1,
            None => 0,
        });
    }
    if let Some(index) = state.eq_focus {
        let delta = if up {
            KEY_STEP_DB
        } else if down {
            -KEY_STEP_DB
        } else {
            0.0
        };
        if delta != 0.0 {
            let next = control_db(state, index) + delta;
            set_control_db(state, client, index, next);
        }
        if zero {
            if shift {
                reset_all(state, client);
            } else {
                set_control_db(state, client, index, 0.0);
            }
        }
    }
}

/// Текст тултипа над полосой: частота и значение в дБ.
fn tooltip_text(state: &AppState, index: usize) -> String {
    let freq = if index == 0 {
        i18n::t("window.eq.preamp")
    } else {
        let hz = BAND_FREQUENCIES[index - 1];
        if hz >= 1000.0 {
            i18n::t_with(
                "window.eq.unit.khz",
                &[("value", &format!("{:.0}", hz / 1000.0))],
            )
        } else {
            i18n::t_with("window.eq.unit.hz", &[("value", &format!("{hz:.0}"))])
        }
    };
    let db = control_db(state, index);
    let text = if db == 0.0 {
        "0.0".to_owned()
    } else {
        format!("{db:+.1}").replace('-', "−")
    };
    let gain = i18n::t_with("window.eq.unit.db", &[("value", &text)]);
    i18n::t_with("window.eq.tooltip", &[("freq", &freq), ("gain", &gain)])
}

/// Показать тултип над полосой после 400 мс наведения.
fn draw_tooltip(ui: &egui::Ui, palette: &Palette, state: &AppState) {
    let Some((index, since)) = state.eq_hover else {
        return;
    };
    let elapsed = since.elapsed();
    if elapsed < TOOLTIP_DELAY {
        ui.ctx().request_repaint_after(TOOLTIP_DELAY - elapsed);
        return;
    }
    let Some(pointer) = ui.input(|input| input.pointer.hover_pos()) else {
        return;
    };
    let text = tooltip_text(state, index);
    eq::draw_tooltip(ui, palette, ui.max_rect(), pointer, &text);
}

/// Переключить эквалайзер и отправить параметры движку.
pub fn toggle_eq(state: &mut AppState, client: &mut AudioClient) {
    state.eq.enabled = !state.eq.enabled;
    audio_client::apply_eq(client, state);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_text_has_frequency_and_signed_db() {
        let mut state = AppState::default();
        state.eq.bands[4] = 3.5;
        assert_eq!(tooltip_text(&state, 5), "1 кГц · +3.5 дБ");
        state.eq.bands[0] = -3.0;
        assert_eq!(tooltip_text(&state, 1), "60 Гц · −3.0 дБ");
        assert_eq!(tooltip_text(&state, 0), "PRE · 0.0 дБ");
    }
}
