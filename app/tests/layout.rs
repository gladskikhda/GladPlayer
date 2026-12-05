//! Раскладка окон: дефолтный стек, восстановление позиций, ресайз.
//!
//! Функции чистые — GUI не нужен, тест работает в CI на всех трёх ОС.

use egui::{Rect, Vec2, pos2};
use gladplayer_app::layout::{
    ResizeEdge, WindowGeometry, WindowKind, edge_at, edge_strips, positions, resize, stack_layout,
    window_size,
};
use gladplayer_store::Config;

/// Прямоугольник экрана 1920×1080.
fn screen() -> Rect {
    Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(1920.0, 1080.0))
}

#[test]
fn stack_order_is_player_eq_playlist() {
    let layout = stack_layout(screen());
    let kinds: Vec<WindowKind> = layout.iter().map(|(kind, _)| *kind).collect();

    assert_eq!(
        kinds,
        vec![
            WindowKind::Player,
            WindowKind::Equalizer,
            WindowKind::Playlist
        ]
    );
}

#[test]
fn stack_gap_is_eight() {
    let layout = stack_layout(screen());
    let player = layout[0].1;
    let equalizer = layout[1].1;
    let playlist = layout[2].1;

    assert_eq!(equalizer.y - (player.y + WindowKind::Player.size().y), 8.0);
    assert_eq!(
        playlist.y - (equalizer.y + WindowKind::Equalizer.size().y),
        8.0
    );
}

#[test]
fn stack_is_anchored_to_bottom_right() {
    let layout = stack_layout(screen());
    let x = layout[0].1.x;
    let playlist_bottom = layout[2].1.y + WindowKind::Playlist.size().y;

    assert_eq!(x, layout[1].1.x, "окна выравниваются по левому краю");
    assert_eq!(x, layout[2].1.x);
    assert_eq!(x + WindowKind::Player.size().x + 8.0, 1920.0);
    assert_eq!(playlist_bottom + 8.0, 1080.0);
}

#[test]
fn saved_position_is_kept_when_visible() {
    let geometry = WindowGeometry {
        player: Some(pos2(100.0, 200.0)),
        ..WindowGeometry::default()
    };

    let layout = positions(&geometry, screen());

    assert_eq!(layout[0].1, pos2(100.0, 200.0));
}

#[test]
fn saved_position_off_screen_falls_back_to_stack() {
    let geometry = WindowGeometry {
        player: Some(pos2(5000.0, 5000.0)),
        ..WindowGeometry::default()
    };

    let layout = positions(&geometry, screen());
    let stack = stack_layout(screen());

    assert_eq!(layout[0].1, stack[0].1);
}

#[test]
fn edge_detection_excludes_title_bar() {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(420.0, 292.0));

    assert_eq!(
        edge_at(rect, pos2(1.0, 1.0), 4.0),
        None,
        "титульная полоса — зона перетаскивания окна"
    );
    assert_eq!(edge_at(rect, pos2(1.0, 100.0), 4.0), Some(ResizeEdge::Left));
    assert_eq!(
        edge_at(rect, pos2(418.0, 100.0), 4.0),
        Some(ResizeEdge::Right)
    );
    assert_eq!(
        edge_at(rect, pos2(200.0, 290.0), 4.0),
        Some(ResizeEdge::Bottom)
    );
    assert_eq!(edge_at(rect, pos2(200.0, 150.0), 4.0), None);
}

#[test]
fn resize_keeps_minimum_size() {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(420.0, 292.0));

    let result = resize(
        rect,
        ResizeEdge::Right,
        pos2(10.0, 100.0),
        Vec2::new(320.0, 200.0),
    );

    assert_eq!(result.size.x, 320.0);
    assert_eq!(result.position, None);
}

#[test]
fn resize_right_grows_window() {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(420.0, 292.0));

    let result = resize(
        rect,
        ResizeEdge::Right,
        pos2(500.0, 100.0),
        Vec2::new(320.0, 200.0),
    );

    assert_eq!(result.size.x, 500.0);
    assert_eq!(result.size.y, 292.0);
    assert_eq!(result.position, None);
}

#[test]
fn resize_left_moves_window_origin() {
    let rect = Rect::from_min_size(pos2(100.0, 100.0), Vec2::new(420.0, 292.0));

    let result = resize(
        rect,
        ResizeEdge::Left,
        pos2(0.0, 150.0),
        Vec2::new(320.0, 200.0),
    );

    assert_eq!(result.size.x, 520.0, "левый край уехал к указателю");
    assert_eq!(result.position, Some(pos2(0.0, 100.0)));
}

#[test]
fn resize_bottom_grows_height() {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(420.0, 292.0));

    let result = resize(
        rect,
        ResizeEdge::Bottom,
        pos2(100.0, 400.0),
        Vec2::new(320.0, 200.0),
    );

    assert_eq!(result.size.y, 400.0);
    assert_eq!(result.position, None);
}

#[test]
fn geometry_is_read_from_config() {
    let mut config = Config::default();
    config.windows.player.x = Some(100.0);
    config.windows.player.y = Some(200.0);
    config.windows.equalizer.x = Some(300.0);
    config.windows.equalizer.y = Some(400.0);
    config.windows.playlist.x = Some(500.0);
    config.windows.playlist.y = Some(600.0);
    config.windows.playlist.w = Some(500.0);
    config.windows.playlist.h = Some(400.0);

    let geometry = WindowGeometry::from_config(&config);

    assert_eq!(geometry.player, Some(pos2(100.0, 200.0)));
    assert_eq!(geometry.equalizer, Some(pos2(300.0, 400.0)));
    assert_eq!(geometry.playlist, Some(pos2(500.0, 600.0)));
    assert_eq!(geometry.playlist_size, Some(Vec2::new(500.0, 400.0)));
}

#[test]
fn partial_position_is_ignored() {
    let mut config = Config::default();
    config.windows.player.x = Some(100.0);

    let geometry = WindowGeometry::from_config(&config);

    assert_eq!(geometry.player, None, "нужны обе координаты");
}

#[test]
fn saved_playlist_size_is_not_below_minimum() {
    let mut config = Config::default();
    config.windows.playlist.w = Some(100.0);
    config.windows.playlist.h = Some(50.0);

    let geometry = WindowGeometry::from_config(&config);

    let size = geometry.playlist_size.expect("размер прочитан");
    assert!(size.x >= 320.0, "ширина не меньше минимума");
    assert!(size.y >= 200.0, "высота не меньше минимума");
}

#[test]
fn window_size_uses_saved_playlist_size() {
    let geometry = WindowGeometry {
        playlist_size: Some(Vec2::new(500.0, 400.0)),
        ..WindowGeometry::default()
    };

    assert_eq!(
        window_size(WindowKind::Playlist, &geometry),
        Vec2::new(500.0, 400.0)
    );
    assert_eq!(
        window_size(WindowKind::Player, &geometry),
        WindowKind::Player.size()
    );
}

#[test]
fn edge_strips_do_not_cover_title_bar() {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(420.0, 292.0));

    for (_, strip) in edge_strips(rect, 4.0) {
        assert!(
            strip.top() >= rect.top() + 29.0,
            "полоса края не должна залезать в титульную полосу"
        );
    }
}

#[test]
fn edge_strips_cover_all_three_edges() {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(420.0, 292.0));

    let strips = edge_strips(rect, 4.0);

    let edges: Vec<ResizeEdge> = strips.iter().map(|(edge, _)| *edge).collect();
    assert_eq!(
        edges,
        vec![ResizeEdge::Left, ResizeEdge::Right, ResizeEdge::Bottom]
    );
}
