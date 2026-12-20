//! Поднятие группы прилипших окон на передний план.
//!
//! Прилипшие окна ведут себя как одно окно (`docs/02-ui-spec.md` §5): стоит
//! нажать любое из них — вся группа уходит выше остальных окон, а фокус
//! остаётся на нажатом. egui умеет только `ViewportCommand::Focus`, который
//! забирает фокус и не поднимает соседей, поэтому на Windows группа
//! поднимается через Win32 `SetWindowPos` с `SWP_NOACTIVATE`
//! (ADR-0029, INV-6).

use gladplayer_ui::i18n;

use crate::brand;
use crate::layout::WindowKind;
use crate::windows::{EQUALIZER, PLAYLIST};

/// Заголовок окна в ОС — по нему окно находится среди окон процесса.
fn window_title(kind: WindowKind) -> String {
    match kind {
        WindowKind::Player => brand::APP_NAME.to_owned(),
        WindowKind::Equalizer => i18n::t(EQUALIZER.title_key),
        WindowKind::Playlist => i18n::t(PLAYLIST.title_key),
    }
}

/// Порядок поднятия: нажатое окно — последним, поверх группы.
fn raise_order(group: &[WindowKind], clicked: WindowKind) -> Vec<WindowKind> {
    let mut order: Vec<WindowKind> = group
        .iter()
        .copied()
        .filter(|kind| *kind != clicked)
        .collect();
    if group.contains(&clicked) {
        order.push(clicked);
    }
    order
}

/// Поднять окна группы на передний план, не забирая фокус у нажатого.
pub fn raise_group(group: &[WindowKind], clicked: WindowKind) {
    let order = raise_order(group, clicked);
    if order.is_empty() {
        return;
    }
    let titles: Vec<String> = order.into_iter().map(window_title).collect();
    platform::raise(&titles);
}

#[cfg(target_os = "windows")]
mod platform {
    #![allow(unsafe_code)]

    use std::process;

    use ::windows::Win32::Foundation::{HWND, LPARAM};
    use ::windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, HWND_TOP,
        IsWindowVisible, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SetWindowPos,
    };
    use ::windows::core::BOOL;

    /// Что собирает обход окон процесса.
    struct Collect {
        /// Идентификатор процесса: чужие окна не наши.
        pid: u32,
        /// Найденные окна процесса: дескриптор и заголовок.
        windows: Vec<(HWND, String)>,
    }

    /// Колбэк `EnumWindows`: запомнить видимое окно текущего процесса.
    unsafe extern "system" fn collect_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` — указатель на `Collect`, переданный из
        // `process_windows`; `EnumWindows` вызывает колбэк синхронно, пока
        // указатель жив, и не вызывает его после возврата.
        let collect = unsafe { &mut *(lparam.0 as *mut Collect) };
        // SAFETY: `hwnd` — действительный дескриптор окна от `EnumWindows`.
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return BOOL(1);
        }
        let mut pid = 0u32;
        // SAFETY: `hwnd` действителен, `pid` — указатель на живой локальный
        // `u32`; в `GetWindowThreadProcessId` передаётся `Some`.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid != collect.pid {
            return BOOL(1);
        }
        // SAFETY: `hwnd` действителен; API только читает длину заголовка.
        let length = unsafe { GetWindowTextLengthW(hwnd) };
        if length <= 0 {
            return BOOL(1);
        }
        let mut buffer = vec![0u16; length as usize + 1];
        // SAFETY: `hwnd` действителен, буфер достаточен по длине, переданной
        // `GetWindowTextLengthW`, и жив до конца вызова.
        let written = unsafe { GetWindowTextW(hwnd, &mut buffer) };
        if written > 0 {
            let title = String::from_utf16_lossy(&buffer[..written as usize]);
            collect.windows.push((hwnd, title));
        }
        BOOL(1)
    }

    /// Видимые окна верхнего уровня текущего процесса.
    fn process_windows() -> Vec<(HWND, String)> {
        let mut collect = Collect {
            pid: process::id(),
            windows: Vec::new(),
        };
        let pointer = &mut collect as *mut Collect;
        // SAFETY: `pointer` указывает на живой `collect` на время синхронного
        // вызова `EnumWindows`; колбэк получает его же в `lparam`.
        let _ = unsafe { EnumWindows(Some(collect_window), LPARAM(pointer as isize)) };
        collect.windows
    }

    /// Поднять окна с заданными заголовками, не активируя их.
    pub fn raise(titles: &[String]) {
        let windows = process_windows();
        for title in titles {
            let Some((hwnd, _)) = windows
                .iter()
                .find(|(_, window_title)| window_title == title)
            else {
                continue;
            };
            // SAFETY: `hwnd` — живой дескриптор окна, полученный от
            // `EnumWindows`; `SetWindowPos` с `SWP_NOACTIVATE` меняет только
            // z-порядок, размер и позиция не трогаются.
            let _ = unsafe {
                SetWindowPos(
                    *hwnd,
                    Some(HWND_TOP),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                )
            };
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    /// На остальных ОС поднятие группы оставлено системе: egui не умеет
    /// поднимать окно без захвата фокуса.
    pub fn raise(_titles: &[String]) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Нажатое окно поднимается последним — оно остаётся поверх группы.
    #[test]
    fn the_clicked_window_is_raised_last() {
        let group = [WindowKind::Player, WindowKind::Playlist];

        assert_eq!(
            raise_order(&group, WindowKind::Playlist),
            vec![WindowKind::Player, WindowKind::Playlist]
        );
        assert_eq!(
            raise_order(&group, WindowKind::Player),
            vec![WindowKind::Playlist, WindowKind::Player]
        );
    }
}
