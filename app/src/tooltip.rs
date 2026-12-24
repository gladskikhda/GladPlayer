//! Тултипы окон: состояние наведения и отрисовка (D1, INV-5).
//!
//! Виджет только рисует переданные данные; задержка появления (400 мс),
//! уход (120 мс), окно-владелец и цель наведения живут в `AppState`.

use std::time::Instant;

use eframe::egui::{self, Pos2};
use gladplayer_library::TrackId;
use gladplayer_ui::theme::Palette;
use gladplayer_ui::widgets::tooltip;

use crate::layout::WindowKind;
use crate::state::AppState;

/// Цель наведения, показывающая тултип.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Полоса или preamp эквалайзера.
    EqBand(usize),
    /// Элемент окна проигрывателя.
    Player(PlayerTip),
    /// Кнопка окна (рамка).
    Frame(FrameTip),
    /// Элемент окна плейлиста.
    Playlist(PlaylistTip),
    /// Обрезанная строка 1 плейлиста.
    RowTitle(TrackId),
    /// Обрезанная строка 2 плейлиста (альбом).
    RowAlbum(TrackId),
}

/// Подсказка элемента проигрывателя.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerTip {
    /// Перемешивание.
    Shuffle,
    /// Повтор.
    Repeat,
    /// Предыдущий трек.
    Prev,
    /// Играть или пауза.
    PlayPause,
    /// Стоп.
    Stop,
    /// Следующий трек.
    Next,
    /// Громкость: выключить звук.
    Volume,
    /// Громкость: включить звук.
    Mute,
    /// Полное название трека.
    Title,
    /// Полный исполнитель.
    Artist,
    /// Полный альбом.
    Album,
    /// Полные параметры файла.
    Params,
    /// Кнопка эквалайзера.
    Eq,
    /// Кнопка плейлиста.
    Playlist,
    /// Кнопка «Справка и настройки».
    About,
    /// Полный текст ошибки.
    Error,
}

/// Кнопка окна в рамке.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameTip {
    /// Свернуть.
    Minimize,
    /// Развернуть.
    Maximize,
    /// Закрыть.
    Close,
}

/// Подсказка элемента плейлиста.
///
/// Значки подвала подписей не имеют — назначение показывается тултипом
/// (`docs/02-ui-spec.md`, §8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaylistTip {
    /// Значок «добавить»; во время обхода каталога — «Отмена».
    Add,
    /// Значок «удалить».
    Remove,
    /// Значок «выделить всё».
    SelectAll,
}

/// Запрос наведения: цель, текст подсказки и точка-якорь.
pub type Hover = (Target, String, Pos2);

/// Состояние показанного тултипа.
#[derive(Clone, Debug)]
pub struct TooltipState {
    /// Окно-владелец.
    pub window: WindowKind,
    /// Цель наведения.
    pub target: Target,
    /// Текст подсказки (обновляется каждый кадр).
    pub text: String,
    /// Точка-якорь (курсор в момент наведения).
    pub anchor: Pos2,
    /// Когда наведение началось.
    pub since: Instant,
    /// Когда курсор ушёл с цели.
    pub left_at: Option<Instant>,
    /// Тултип убран `Esc`: не показывать, пока курсор не уйдёт с цели.
    pub dismissed: bool,
}

/// Обновить состояние тултипа по наведению текущего кадра.
///
/// `None` запускает уход: тултип остаётся 120 мс и скрывается, если не
/// наведён снова. Смена цели сбрасывает задержку; другое окно состояние не
/// трогает. Убранный `Esc` тултип не возвращается на той же цели.
pub fn update(state: &mut AppState, window: WindowKind, hover: Option<Hover>, now: Instant) {
    match hover {
        Some((target, text, anchor)) => match state.tooltip.as_mut() {
            Some(tip) if tip.window == window && tip.target == target => {
                tip.text = text;
                tip.anchor = anchor;
                if !tip.dismissed {
                    tip.left_at = None;
                }
            }
            _ => {
                state.tooltip = Some(TooltipState {
                    window,
                    target,
                    text,
                    anchor,
                    since: now,
                    left_at: None,
                    dismissed: false,
                });
            }
        },
        None => {
            if state
                .tooltip
                .as_ref()
                .is_some_and(|tip| tip.window == window && tip.dismissed)
            {
                state.tooltip = None;
                return;
            }
            let clear = match state.tooltip.as_mut() {
                Some(tip) if tip.window == window => match tip.left_at {
                    Some(left) => now.saturating_duration_since(left) >= tooltip::HIDE,
                    None => {
                        tip.left_at = Some(now);
                        false
                    }
                },
                _ => false,
            };
            if clear {
                state.tooltip = None;
            }
        }
    }
}

/// Виден ли тултип в момент `now`.
pub fn visible(tip: &TooltipState, now: Instant) -> bool {
    if tip.dismissed {
        return false;
    }
    match tip.left_at {
        Some(left) => {
            left.saturating_duration_since(tip.since) >= tooltip::DELAY
                && now.saturating_duration_since(left) < tooltip::HIDE
        }
        None => now.saturating_duration_since(tip.since) >= tooltip::DELAY,
    }
}

/// Нарисовать тултип окна, если он виден; иначе запросить перерисовку к сроку.
pub fn draw(ui: &egui::Ui, palette: &Palette, state: &AppState, window: WindowKind, now: Instant) {
    let Some(tip) = state.tooltip.as_ref().filter(|tip| tip.window == window) else {
        return;
    };
    if visible(tip, now) {
        tooltip::draw(ui, palette, ui.max_rect(), tip.anchor, &tip.text);
        // Если указатель уже ушёл с цели, тултип ещё виден на время `HIDE`:
        // планируем перерисовку на момент скрытия, иначе в простое он зависнет
        // на экране навсегда.
        if let Some(left) = tip.left_at {
            let elapsed = now.saturating_duration_since(left);
            if elapsed < tooltip::HIDE {
                ui.ctx().request_repaint_after(tooltip::HIDE - elapsed);
            }
        }
        return;
    }
    if tip.dismissed {
        return;
    }
    match tip.left_at {
        Some(left) => {
            let elapsed = now.saturating_duration_since(left);
            if elapsed < tooltip::HIDE {
                ui.ctx().request_repaint_after(tooltip::HIDE - elapsed);
            }
        }
        None => {
            let elapsed = now.saturating_duration_since(tip.since);
            if elapsed < tooltip::DELAY {
                ui.ctx().request_repaint_after(tooltip::DELAY - elapsed);
            }
        }
    }
}

/// Убрать тултип окна (по `Esc`, при открытом меню/диалоге).
pub fn clear(state: &mut AppState, window: WindowKind) {
    if state
        .tooltip
        .as_ref()
        .is_some_and(|tip| tip.window == window)
    {
        state.tooltip = None;
    }
}

/// Скрыть тултип по `Esc`: не показывать снова, пока курсор не уйдёт с цели.
pub fn dismiss(state: &mut AppState, now: Instant) {
    if let Some(tip) = state.tooltip.as_mut() {
        tip.dismissed = true;
        tip.left_at = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(base: Instant, ms: u64) -> Instant {
        base + Duration::from_millis(ms)
    }

    fn hover(target: Target, text: &str) -> Option<Hover> {
        Some((target, text.to_owned(), Pos2::new(10.0, 10.0)))
    }

    #[test]
    fn appears_only_after_the_delay() {
        let base = Instant::now();
        let mut state = AppState::default();
        update(
            &mut state,
            WindowKind::Player,
            hover(Target::Player(PlayerTip::Stop), "Стоп"),
            base,
        );
        let tip = state.tooltip.as_ref().unwrap();
        assert!(!visible(tip, at(base, 399)));
        assert!(visible(tip, at(base, 400)));
    }

    #[test]
    fn stays_for_the_hide_delay_after_leaving() {
        let base = Instant::now();
        let mut state = AppState::default();
        update(
            &mut state,
            WindowKind::Player,
            hover(Target::Player(PlayerTip::Stop), "Стоп"),
            base,
        );
        update(&mut state, WindowKind::Player, None, at(base, 500));
        let tip = state.tooltip.as_ref().unwrap();
        assert!(visible(tip, at(base, 619)));
        assert!(!visible(tip, at(base, 620)));
    }

    #[test]
    fn leaving_before_the_delay_never_shows() {
        let base = Instant::now();
        let mut state = AppState::default();
        update(
            &mut state,
            WindowKind::Player,
            hover(Target::Player(PlayerTip::Stop), "Стоп"),
            base,
        );
        update(&mut state, WindowKind::Player, None, at(base, 100));
        let tip = state.tooltip.as_ref().unwrap();
        assert!(!visible(tip, at(base, 600)));
    }

    #[test]
    fn returning_within_the_hide_delay_keeps_the_tooltip() {
        let base = Instant::now();
        let mut state = AppState::default();
        update(
            &mut state,
            WindowKind::Player,
            hover(Target::Player(PlayerTip::Stop), "Стоп"),
            base,
        );
        update(&mut state, WindowKind::Player, None, at(base, 500));
        assert!(visible(state.tooltip.as_ref().unwrap(), at(base, 550)));
        update(
            &mut state,
            WindowKind::Player,
            hover(Target::Player(PlayerTip::Stop), "Стоп"),
            at(base, 550),
        );
        let tip = state.tooltip.as_ref().unwrap();
        assert!(tip.left_at.is_none());
        assert!(visible(tip, at(base, 550)));
    }

    #[test]
    fn a_new_target_restarts_the_timer() {
        let base = Instant::now();
        let mut state = AppState::default();
        update(
            &mut state,
            WindowKind::Player,
            hover(Target::Player(PlayerTip::Stop), "Стоп"),
            base,
        );
        update(
            &mut state,
            WindowKind::Player,
            hover(Target::Player(PlayerTip::Prev), "Назад"),
            at(base, 300),
        );
        let tip = state.tooltip.as_ref().unwrap();
        assert!(!visible(tip, at(base, 650)));
        assert!(visible(tip, at(base, 700)));
    }

    #[test]
    fn another_window_does_not_clear_the_tooltip() {
        let base = Instant::now();
        let mut state = AppState::default();
        update(
            &mut state,
            WindowKind::Equalizer,
            hover(Target::EqBand(0), "PRE"),
            base,
        );
        update(&mut state, WindowKind::Playlist, None, at(base, 10));
        let tip = state.tooltip.as_ref().unwrap();
        assert_eq!(tip.window, WindowKind::Equalizer);
        assert!(visible(tip, at(base, 400)));
    }

    #[test]
    fn the_same_target_updates_the_text() {
        let base = Instant::now();
        let mut state = AppState::default();
        update(
            &mut state,
            WindowKind::Equalizer,
            hover(Target::EqBand(1), "60 Гц · 0.0 дБ"),
            base,
        );
        update(
            &mut state,
            WindowKind::Equalizer,
            hover(Target::EqBand(1), "60 Гц · −3.0 дБ"),
            at(base, 100),
        );
        let tip = state.tooltip.as_ref().unwrap();
        assert_eq!(tip.text, "60 Гц · −3.0 дБ");
        assert!(visible(tip, at(base, 400)));
    }

    #[test]
    fn escape_dismisses_until_the_pointer_leaves() {
        let base = Instant::now();
        let mut state = AppState::default();
        update(
            &mut state,
            WindowKind::Player,
            hover(Target::Player(PlayerTip::Stop), "Стоп"),
            base,
        );
        assert!(visible(state.tooltip.as_ref().unwrap(), at(base, 400)));

        dismiss(&mut state, at(base, 500));
        update(
            &mut state,
            WindowKind::Player,
            hover(Target::Player(PlayerTip::Stop), "Стоп"),
            at(base, 600),
        );
        assert!(!visible(state.tooltip.as_ref().unwrap(), at(base, 700)));

        update(&mut state, WindowKind::Player, None, at(base, 800));
        assert!(state.tooltip.is_none(), "после ухода тултип сбрасывается");

        update(
            &mut state,
            WindowKind::Player,
            hover(Target::Player(PlayerTip::Stop), "Стоп"),
            at(base, 900),
        );
        assert!(visible(state.tooltip.as_ref().unwrap(), at(base, 1300)));
    }
}
