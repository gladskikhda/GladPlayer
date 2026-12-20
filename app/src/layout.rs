//! Раскладка окон и ресайз: чистые функции без GUI (docs/02-ui-spec.md, §5).
//!
//! Все размеры — из токенов `ui::theme` (INV-2), координаты — логические
//! пункты (ui points), как в `ViewportInfo::outer_rect`. На дробном
//! масштабе (125/150/200 %) логические координаты приводятся к физической
//! пиксельной сетке, иначе края окон и текст размываются.

use egui::{Pos2, Rect, Vec2};
use gladplayer_store::Config;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::frame::TITLE_HEIGHT;
use raw_window_handle::RawDisplayHandle;

/// Размер экрана, если система не сообщила размер монитора.
///
/// Технический запасной вариант, а не токен дизайн-системы: под него
/// подбирается только дефолтная раскладка окон.
pub const FALLBACK_SCREEN: Vec2 = Vec2::new(1920.0, 1080.0);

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

/// Привести координату к физической пиксельной сетке: ближайший пиксель.
///
/// При `pixels_per_point <= 0` значение не меняется.
pub fn snap_pixels(value: f32, pixels_per_point: f32) -> f32 {
    if pixels_per_point <= 0.0 {
        return value;
    }
    (value * pixels_per_point).round() / pixels_per_point
}

/// Привести размер к физической пиксельной сетке вверх: целое число пикселей.
///
/// При `pixels_per_point <= 0` значение не меняется.
pub fn round_up_pixels(value: f32, pixels_per_point: f32) -> f32 {
    if pixels_per_point <= 0.0 {
        return value;
    }
    (value * pixels_per_point).ceil() / pixels_per_point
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

impl WindowGeometry {
    /// Геометрия из конфигурации: позиции окон и размер плейлиста.
    ///
    /// Размер плейлиста не меньше минимума из токенов: иначе окно
    /// открылось бы уже, чем позволяет ресайз.
    pub fn from_config(config: &Config) -> Self {
        let playlist = config.windows.playlist;
        let size = match (playlist.w, playlist.h) {
            (Some(width), Some(height)) => Some(Vec2::new(
                width.max(theme::size::PLAYLIST_MIN_W),
                height.max(theme::size::PLAYLIST_MIN_H),
            )),
            _ => None,
        };
        Self {
            player: position(config.windows.player.x, config.windows.player.y),
            equalizer: position(config.windows.equalizer.x, config.windows.equalizer.y),
            playlist: position(playlist.x, playlist.y),
            playlist_size: size,
        }
    }
}

/// Позиция из пары координат.
fn position(x: Option<f32>, y: Option<f32>) -> Option<Pos2> {
    match (x, y) {
        (Some(x), Some(y)) => Some(Pos2::new(x, y)),
        _ => None,
    }
}

/// Поддерживает ли платформа позиционирование окон.
///
/// Wayland не даёт программе задать позицию окна: на нём позиции не
/// применяются и не сохраняются (`docs/07-platform.md`, §6).
pub fn display_supports_positions(display: Option<RawDisplayHandle>) -> bool {
    !matches!(display, Some(RawDisplayHandle::Wayland(_)))
}

/// Позиция для `ViewportBuilder::with_position` с учётом платформы.
///
/// `saved` — сохранённая позиция окна (передаётся для решения на уровне
/// вызывающего); на платформе с позиционированием возвращается вычисленная
/// `position`, на Wayland — `None`.
pub fn apply_window_position(
    _saved: Option<Pos2>,
    position: Pos2,
    supported: bool,
) -> Option<Pos2> {
    supported.then_some(position)
}

/// Позиция для сохранения в геометрии с учётом платформы.
///
/// На Wayland позиция не сохраняется; на остальных платформах она
/// привязывается к физической пиксельной сетке.
pub fn saved_window_position(
    position: Pos2,
    supported: bool,
    pixels_per_point: f32,
) -> Option<Pos2> {
    supported.then(|| {
        Pos2::new(
            snap_pixels(position.x, pixels_per_point),
            snap_pixels(position.y, pixels_per_point),
        )
    })
}

/// Размер окна: у плейлиста — сохранённый, у остальных — из токенов.
///
/// Размеры округляются вверх до целого физического пикселя, чтобы окно
/// не стало меньше токена; размер плейлиста не ниже минимума.
pub fn window_size(kind: WindowKind, geometry: &WindowGeometry, pixels_per_point: f32) -> Vec2 {
    let size = match kind {
        WindowKind::Playlist => geometry.playlist_size.unwrap_or_else(|| kind.size()),
        _ => kind.size(),
    };
    let minimum = match kind {
        WindowKind::Playlist => Vec2::new(theme::size::PLAYLIST_MIN_W, theme::size::PLAYLIST_MIN_H),
        _ => size,
    };
    Vec2::new(
        round_up_pixels(size.x.max(minimum.x), pixels_per_point),
        round_up_pixels(size.y.max(minimum.y), pixels_per_point),
    )
}

/// Позиции окон дефолтного стека: колонка в правом нижнем углу области.
///
/// Зазор между окнами — `WINDOW_GAP`, отступ от края — `SNAP_DISTANCE`.
/// Все координаты и шаги — на физической пиксельной сетке.
pub fn stack_layout(area: Rect, pixels_per_point: f32) -> Vec<(WindowKind, Pos2)> {
    let gap = snap_pixels(theme::size::WINDOW_GAP, pixels_per_point);
    let margin = snap_pixels(theme::size::SNAP_DISTANCE, pixels_per_point);
    let height: f32 = WindowKind::STACK
        .iter()
        .map(|kind| round_up_pixels(kind.size().y, pixels_per_point))
        .sum::<f32>()
        + gap * (WindowKind::STACK.len() as f32 - 1.0);
    let width = round_up_pixels(theme::size::PLAYER_W, pixels_per_point);

    let x = snap_pixels(area.right() - width - margin, pixels_per_point);
    let mut y = snap_pixels(area.bottom() - height - margin, pixels_per_point);

    let mut layout = Vec::with_capacity(WindowKind::STACK.len());
    for kind in WindowKind::STACK {
        layout.push((kind, Pos2::new(x, y)));
        let step = round_up_pixels(kind.size().y, pixels_per_point) + gap;
        y = snap_pixels(y + step, pixels_per_point);
    }
    layout
}

/// Позиции окон: сохранённые, если помещаются на экране, иначе — стек.
pub fn positions(
    geometry: &WindowGeometry,
    area: Rect,
    pixels_per_point: f32,
) -> Vec<(WindowKind, Pos2)> {
    stack_layout(area, pixels_per_point)
        .into_iter()
        .map(|(kind, fallback)| {
            let saved = match kind {
                WindowKind::Player => geometry.player,
                WindowKind::Equalizer => geometry.equalizer,
                WindowKind::Playlist => geometry.playlist,
            };
            let size = window_size(kind, geometry, pixels_per_point);
            let position = match saved {
                Some(position) => {
                    let snapped = Pos2::new(
                        snap_pixels(position.x, pixels_per_point),
                        snap_pixels(position.y, pixels_per_point),
                    );
                    if area.contains_rect(Rect::from_min_size(snapped, size)) {
                        snapped
                    } else {
                        fallback
                    }
                }
                None => fallback,
            };
            (kind, position)
        })
        .collect()
}

/// Прилипание окна к другим окнам и краям экрана.
///
/// Проверяются ближайшие совпадения краёв: левого/правого и
/// верхнего/нижнего. Если окно ближе `threshold` к какой-либо линии, оно
/// притягивается к ней; иначе позиция не меняется. Результат — на
/// физической пиксельной сетке (`docs/02-ui-spec.md` §5).
pub fn snap_position(
    position: Pos2,
    size: Vec2,
    others: &[Rect],
    area: Rect,
    threshold: f32,
    pixels_per_point: f32,
) -> Pos2 {
    let snap_axis = |value: f32, extent: f32, targets: &[f32]| -> f32 {
        let mut best: Option<(f32, f32)> = None;
        for edge in targets {
            for candidate in [*edge, *edge - extent] {
                let distance = (candidate - value).abs();
                if distance <= threshold
                    && best.is_none_or(|(best_distance, _)| distance < best_distance)
                {
                    best = Some((distance, candidate));
                }
            }
        }
        best.map_or(value, |(_, candidate)| {
            snap_pixels(candidate, pixels_per_point)
        })
    };

    let mut x_targets = vec![area.left(), area.right()];
    let mut y_targets = vec![area.top(), area.bottom()];
    for other in others {
        x_targets.extend([other.left(), other.right()]);
        y_targets.extend([other.top(), other.bottom()]);
    }
    Pos2::new(
        snap_axis(position.x, size.x, &x_targets),
        snap_axis(position.y, size.y, &y_targets),
    )
}

/// Край окна, за который тянут.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

/// Полосы краёв окна, за которые тянут: лево, право, низ.
///
/// Верхний край не участвует: там титульная полоса — зона перетаскивания
/// окна (docs/02-ui-spec.md, §4). Полосы не перекрываются с титулом,
/// поэтому захват края не отнимает перетаскивание окна.
pub fn edge_strips(window: Rect, thickness: f32) -> [(ResizeEdge, Rect); 3] {
    let top = window.top() + TITLE_HEIGHT;
    [
        (
            ResizeEdge::Left,
            Rect::from_min_max(
                Pos2::new(window.left(), top),
                Pos2::new(window.left() + thickness, window.bottom()),
            ),
        ),
        (
            ResizeEdge::Right,
            Rect::from_min_max(
                Pos2::new(window.right() - thickness, top),
                Pos2::new(window.right(), window.bottom()),
            ),
        ),
        (
            ResizeEdge::Bottom,
            Rect::from_min_max(
                Pos2::new(window.left(), window.bottom() - thickness),
                Pos2::new(window.right(), window.bottom()),
            ),
        ),
    ]
}

/// Новый размер и позиция окна после перетаскивания края.
///
/// Координаты — в той же системе, что и прямоугольник окна: если окно
/// задано в координатах вьюпорта, позиция на выходе тоже локальная.
/// Размер и позиция привязываются к физической пиксельной сетке.
pub fn resize(
    window: Rect,
    edge: ResizeEdge,
    pointer: Pos2,
    minimum: Vec2,
    pixels_per_point: f32,
) -> ResizeResult {
    match edge {
        ResizeEdge::Right => ResizeResult {
            size: Vec2::new(
                snap_pixels((pointer.x - window.left()).max(minimum.x), pixels_per_point),
                window.height(),
            ),
            position: None,
        },
        ResizeEdge::Bottom => ResizeResult {
            size: Vec2::new(
                window.width(),
                snap_pixels((pointer.y - window.top()).max(minimum.y), pixels_per_point),
            ),
            position: None,
        },
        ResizeEdge::Left => {
            let width = snap_pixels(
                (window.right() - pointer.x).max(minimum.x),
                pixels_per_point,
            );
            ResizeResult {
                size: Vec2::new(width, window.height()),
                position: Some(Pos2::new(window.right() - width, window.top())),
            }
        }
    }
}
