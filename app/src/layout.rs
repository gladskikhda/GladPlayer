//! Раскладка окон и ресайз: чистые функции без GUI (docs/02-ui-spec.md, §5).
//!
//! Все размеры — из токенов `ui::theme` (INV-2), координаты — логические
//! пункты (ui points), как в `ViewportInfo::outer_rect`.

use egui::{Pos2, Rect, Vec2};
use gladplayer_ui::theme;
use gladplayer_ui::widgets::frame::TITLE_HEIGHT;

/// Какое это окно.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WindowKind {
    /// Проигрыватель — корневое окно приложения.
    Player,
    /// Эквалайзер.
    Equalizer,
    /// Плейлист.
    Playlist,
}

impl WindowKind {
    /// Порядок окон в стеке сверху вниз (docs/02-ui-spec.md, §5).
    pub const STACK: [WindowKind; 3] = [Self::Player, Self::Equalizer, Self::Playlist];

    /// Размер окна по умолчанию — из токенов.
    pub fn size(self) -> Vec2 {
        match self {
            Self::Player => Vec2::new(theme::size::PLAYER_W, theme::size::PLAYER_H),
            Self::Equalizer => Vec2::new(theme::size::EQ_W, theme::size::EQ_H),
            Self::Playlist => Vec2::new(theme::size::PLAYLIST_W, theme::size::PLAYLIST_H),
        }
    }
}

/// Сохранённая геометрия окон.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowGeometry {
    /// Позиция проигрывателя.
    pub player: Option<Pos2>,
    /// Позиция эквалайзера.
    pub equalizer: Option<Pos2>,
    /// Позиция плейлиста.
    pub playlist: Option<Pos2>,
    /// Размер плейлиста.
    pub playlist_size: Option<Vec2>,
}

/// Позиции окон дефолтного стека: колонка в правом нижнем углу области.
///
/// Зазор между окнами — `WINDOW_GAP`, отступ от края — `SNAP_DISTANCE`.
pub fn stack_layout(area: Rect) -> Vec<(WindowKind, Pos2)> {
    let gap = theme::size::WINDOW_GAP;
    let margin = theme::size::SNAP_DISTANCE;
    let height: f32 = WindowKind::STACK
        .iter()
        .map(|kind| kind.size().y)
        .sum::<f32>()
        + gap * (WindowKind::STACK.len() as f32 - 1.0);
    let width = theme::size::PLAYER_W;

    let x = theme::snap(area.right() - width - margin);
    let mut y = theme::snap(area.bottom() - height - margin);

    let mut layout = Vec::with_capacity(WindowKind::STACK.len());
    for kind in WindowKind::STACK {
        layout.push((kind, Pos2::new(x, y)));
        y = theme::snap(y + kind.size().y + gap);
    }
    layout
}

/// Позиции окон: сохранённые, если помещаются на экране, иначе — стек.
pub fn positions(geometry: &WindowGeometry, area: Rect) -> Vec<(WindowKind, Pos2)> {
    stack_layout(area)
        .into_iter()
        .map(|(kind, fallback)| {
            let saved = match kind {
                WindowKind::Player => geometry.player,
                WindowKind::Equalizer => geometry.equalizer,
                WindowKind::Playlist => geometry.playlist,
            };
            let position = match saved {
                Some(position)
                    if area.contains_rect(Rect::from_min_size(position, kind.size())) =>
                {
                    position
                }
                _ => fallback,
            };
            (kind, position)
        })
        .collect()
}

/// Край окна, за который тянут.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeEdge {
    /// Левый край — окно растёт влево.
    Left,
    /// Правый край.
    Right,
    /// Нижний край.
    Bottom,
}

/// Результат перетаскивания края окна.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResizeResult {
    /// Новый размер окна.
    pub size: Vec2,
    /// Новая позиция окна, если она изменилась.
    pub position: Option<Pos2>,
}

/// Край под указателем.
///
/// Титульная полоса исключена: там зона перетаскивания окна, ресайз запрещён
/// (docs/02-ui-spec.md, §4). Верхний край не участвует никогда.
pub fn edge_at(window: Rect, pointer: Pos2, thickness: f32) -> Option<ResizeEdge> {
    if !window.contains(pointer) {
        return None;
    }
    if pointer.y <= window.top() + TITLE_HEIGHT {
        return None;
    }
    if pointer.x <= window.left() + thickness {
        return Some(ResizeEdge::Left);
    }
    if pointer.x >= window.right() - thickness {
        return Some(ResizeEdge::Right);
    }
    if pointer.y >= window.bottom() - thickness {
        return Some(ResizeEdge::Bottom);
    }
    None
}

/// Новый размер и позиция окна после перетаскивания края.
pub fn resize(window: Rect, edge: ResizeEdge, pointer: Pos2, minimum: Vec2) -> ResizeResult {
    match edge {
        ResizeEdge::Right => ResizeResult {
            size: Vec2::new(
                theme::snap((pointer.x - window.left()).max(minimum.x)),
                window.height(),
            ),
            position: None,
        },
        ResizeEdge::Bottom => ResizeResult {
            size: Vec2::new(
                window.width(),
                theme::snap((pointer.y - window.top()).max(minimum.y)),
            ),
            position: None,
        },
        ResizeEdge::Left => {
            let width = theme::snap((window.right() - pointer.x).max(minimum.x));
            ResizeResult {
                size: Vec2::new(width, window.height()),
                position: Some(Pos2::new(window.right() - width, window.top())),
            }
        }
    }
}
