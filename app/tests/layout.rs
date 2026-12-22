//! Раскладка окон: дефолтный стек, восстановление позиций, ресайз.
//!
//! Функции чистые — GUI не нужен, тест работает в CI на всех трёх ОС.

use std::ffi::c_void;
use std::ptr::NonNull;

use egui::{Rect, Vec2, pos2};
use gladplayer_app::layout::{
    ResizeEdge, WindowGeometry, WindowKind, apply_window_position, attached, attached_group,
    display_supports_positions, edge_at, edge_strips, positions, resize, saved_window_position,
    snap_group, stack_layout, window_size,
};
use gladplayer_store::Config;
use gladplayer_ui::theme;
use raw_window_handle::{RawDisplayHandle, WaylandDisplayHandle, XlibDisplayHandle};

/// Прямоугольник экрана 1920×1080.
fn screen() -> Rect {
    Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(1920.0, 1080.0))
}

/// Координата лежит на целой физической пиксельной сетке.
fn assert_on_grid(value: f32, pixels_per_point: f32) {
    let physical = value * pixels_per_point;
    assert!(
        (physical - physical.round()).abs() < 1e-4,
        "{value} не на физической сетке при pp={pixels_per_point}: {physical}"
    );
}

#[test]
fn stack_order_is_player_eq_playlist() {
    let layout = stack_layout(screen(), 1.0);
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
fn stack_windows_touch() {
    let layout = stack_layout(screen(), 1.0);
    let player = layout[0].1;
    let equalizer = layout[1].1;
    let playlist = layout[2].1;

    assert_eq!(
        equalizer.y - (player.y + WindowKind::Player.size().y),
        theme::size::WINDOW_GAP
    );
    assert_eq!(
        playlist.y - (equalizer.y + WindowKind::Equalizer.size().y),
        theme::size::WINDOW_GAP
    );
    assert_eq!(theme::size::WINDOW_GAP, 0.0, "окна встают вплотную");
}

#[test]
fn stack_is_anchored_to_bottom_right() {
    let layout = stack_layout(screen(), 1.0);
    let x = layout[0].1.x;
    let playlist_bottom = layout[2].1.y + WindowKind::Playlist.size().y;

    assert_eq!(x, layout[1].1.x, "окна выравниваются по левому краю");
    assert_eq!(x, layout[2].1.x);
    assert_eq!(x + WindowKind::Player.size().x + 8.0, 1920.0);
    assert_eq!(playlist_bottom + 8.0, 1080.0);
}

#[test]
fn stack_is_on_the_physical_pixel_grid_at_fractional_scales() {
    for pp in [1.25, 1.5, 2.0] {
        for (_, position) in stack_layout(screen(), pp) {
            assert_on_grid(position.x, pp);
            assert_on_grid(position.y, pp);
        }
    }
}

#[test]
fn unit_scale_keeps_existing_numbers() {
    let layout = stack_layout(screen(), 1.0);

    assert_eq!(layout[0].1, pos2(1492.0, 340.0));
    assert_eq!(layout[1].1, pos2(1492.0, 590.0));
    assert_eq!(layout[2].1, pos2(1492.0, 780.0));
}

#[test]
fn saved_position_is_kept_when_visible() {
    let geometry = WindowGeometry {
        player: Some(pos2(100.0, 200.0)),
        ..WindowGeometry::default()
    };

    let layout = positions(&geometry, screen(), 1.0);

    assert_eq!(layout[0].1, pos2(100.0, 200.0));
}

#[test]
fn wayland_does_not_support_positions() {
    let wayland =
        RawDisplayHandle::Wayland(WaylandDisplayHandle::new(NonNull::<c_void>::dangling()));
    assert!(!display_supports_positions(Some(wayland)));
    let xlib = RawDisplayHandle::Xlib(XlibDisplayHandle::new(
        Some(NonNull::<c_void>::dangling()),
        0,
    ));
    assert!(display_supports_positions(Some(xlib)));
    assert!(display_supports_positions(None));
}

#[test]
fn position_is_not_applied_on_wayland() {
    let saved = Some(pos2(100.0, 200.0));
    let position = pos2(10.0, 20.0);

    assert_eq!(apply_window_position(saved, position, false), None);
    assert_eq!(apply_window_position(saved, position, true), Some(position));
}

#[test]
fn position_is_not_saved_on_wayland() {
    let pp = 1.5;
    let position = pos2(100.3, 200.7);

    assert_eq!(saved_window_position(position, false, pp), None);
    let saved = saved_window_position(position, true, pp).expect("позиция сохраняется");
    assert_on_grid(saved.x, pp);
    assert_on_grid(saved.y, pp);
}

#[test]
fn saved_position_kept_when_visible_at_fractional_scale() {
    let pp = 1.5;
    let geometry = WindowGeometry {
        player: Some(pos2(100.0, 200.0)),
        ..WindowGeometry::default()
    };

    let layout = positions(&geometry, screen(), pp);
    let position = layout[0].1;

    assert_eq!(position, pos2(100.0, 200.0));
    assert_on_grid(position.x, pp);
    assert_on_grid(position.y, pp);
}

#[test]
fn saved_position_off_screen_falls_back_to_stack() {
    let geometry = WindowGeometry {
        player: Some(pos2(5000.0, 5000.0)),
        ..WindowGeometry::default()
    };

    let layout = positions(&geometry, screen(), 1.0);
    let stack = stack_layout(screen(), 1.0);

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
        1.0,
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
        1.0,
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
        1.0,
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
        1.0,
    );

    assert_eq!(result.size.y, 400.0);
    assert_eq!(result.position, None);
}

#[test]
fn resize_snaps_to_physical_pixels() {
    let pp = 1.5;
    let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(420.0, 292.0));
    let minimum = Vec2::new(320.0, 200.0);

    let right = resize(rect, ResizeEdge::Right, pos2(505.3, 100.0), minimum, pp);
    assert_on_grid(right.size.x, pp);
    assert!(right.size.x >= minimum.x);
    assert_eq!(right.position, None);

    let left = resize(rect, ResizeEdge::Left, pos2(55.3, 150.0), minimum, pp);
    assert_on_grid(left.size.x, pp);
    assert!(left.size.x >= minimum.x);
    let position = left.position.expect("левый край сдвигает окно");
    assert_on_grid(position.x, pp);

    let bottom = resize(rect, ResizeEdge::Bottom, pos2(100.0, 401.2), minimum, pp);
    assert_on_grid(bottom.size.y, pp);
    assert!(bottom.size.y >= minimum.y);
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
        window_size(WindowKind::Playlist, &geometry, 1.0),
        Vec2::new(500.0, 400.0)
    );
    assert_eq!(
        window_size(WindowKind::Player, &geometry, 1.0),
        WindowKind::Player.size()
    );
}

#[test]
fn window_size_rounds_up_to_whole_physical_pixels() {
    let geometry = WindowGeometry::default();
    let pp = 1.25;

    let player = window_size(WindowKind::Player, &geometry, pp);
    assert_on_grid(player.x, pp);
    assert_on_grid(player.y, pp);
    assert_eq!(player.x, 420.0);
    assert!(player.y >= 250.0);
    let physical_height = player.y * pp;
    assert!(
        physical_height.round() >= 250.0 * pp,
        "размер округляется вверх, а не вниз"
    );
    assert_eq!(physical_height.ceil(), physical_height.round());

    for kind in [WindowKind::Equalizer, WindowKind::Playlist] {
        let size = window_size(kind, &geometry, pp);
        assert_on_grid(size.x, pp);
        assert_on_grid(size.y, pp);
        assert!(size.x >= kind.size().x);
        assert!(size.y >= kind.size().y);
    }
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

/// Окно прилипло: выровнено по краю и стоит вплотную/с зазором не больше 8.
#[test]
fn attached_windows_are_aligned_and_close() {
    let player = Rect::from_min_size(pos2(100.0, 100.0), WindowKind::Player.size());
    let below = Rect::from_min_size(
        pos2(100.0, player.bottom() + theme::size::WINDOW_GAP),
        WindowKind::Equalizer.size(),
    );
    let shifted = below.translate(Vec2::new(5.0, 0.0));
    let far = below.translate(Vec2::new(0.0, 30.0));

    assert!(attached(player, below, theme::size::SNAP_DISTANCE));
    assert!(!attached(player, shifted, theme::size::SNAP_DISTANCE));
    assert!(!attached(player, far, theme::size::SNAP_DISTANCE));
}

/// Группа окон — связная компонента прилипших окон.
#[test]
fn attached_group_joins_only_stuck_windows() {
    let stack = stack_layout(screen(), 1.0);
    let rects: Vec<(WindowKind, Rect)> = stack
        .iter()
        .map(|(kind, position)| (*kind, Rect::from_min_size(*position, kind.size())))
        .collect();

    assert_eq!(
        attached_group(WindowKind::Playlist, &rects, theme::size::SNAP_DISTANCE),
        vec![
            WindowKind::Player,
            WindowKind::Equalizer,
            WindowKind::Playlist
        ]
    );

    // Плейлист отодвинут вниз дальше зазора — он отделяется от стопки.
    let mut detached = rects;
    let playlist = detached
        .iter_mut()
        .find(|(kind, _)| *kind == WindowKind::Playlist)
        .expect("плейлист в раскладке");
    playlist.1 = playlist.1.translate(Vec2::new(0.0, 40.0));
    assert_eq!(
        attached_group(WindowKind::Playlist, &detached, theme::size::SNAP_DISTANCE),
        vec![WindowKind::Playlist]
    );
    assert_eq!(
        attached_group(WindowKind::Player, &detached, theme::size::SNAP_DISTANCE),
        vec![WindowKind::Player, WindowKind::Equalizer]
    );
}

/// Нижнее окно притягивается к верхнему по краю и зазору 8 px.
#[test]
fn snap_group_aligns_the_lower_window_to_the_upper() {
    let player_position = pos2(100.0, 100.0);
    let player_size = WindowKind::Player.size();
    let playlist_size = WindowKind::Playlist.size();
    let player_bottom = 100.0 + player_size.y;
    let desired = pos2(104.0, player_bottom + theme::size::WINDOW_GAP + 4.0);

    let delta = snap_group(
        &[(WindowKind::Playlist, desired, playlist_size)],
        &[(WindowKind::Player, player_position, player_size)],
        screen(),
        theme::size::WINDOW_GAP,
        theme::size::SNAP_DISTANCE,
        theme::size::SNAP_DISTANCE,
        1.0,
    );

    assert_eq!(delta, Vec2::new(-4.0, -4.0));
}

/// Группа окон прилипает к рабочей области с отступом 8 px.
#[test]
fn snap_group_keeps_the_screen_margin() {
    let size = WindowKind::Playlist.size();
    let position = pos2(3.0, screen().bottom() - size.y - 3.0);

    let delta = snap_group(
        &[(WindowKind::Playlist, position, size)],
        &[],
        screen(),
        theme::size::WINDOW_GAP,
        theme::size::SNAP_DISTANCE,
        theme::size::SNAP_DISTANCE,
        1.0,
    );

    assert_eq!(delta, Vec2::new(5.0, -5.0));
    let far = pos2(40.0, screen().bottom() - size.y - 40.0);
    assert_eq!(
        snap_group(
            &[(WindowKind::Playlist, far, size)],
            &[],
            screen(),
            theme::size::WINDOW_GAP,
            theme::size::SNAP_DISTANCE,
            theme::size::SNAP_DISTANCE,
            1.0,
        ),
        Vec2::ZERO
    );
}

/// Прилипание на дробном масштабе остаётся на физической пиксельной сетке.
#[test]
fn snap_group_result_is_on_the_physical_pixel_grid() {
    let pp = 1.25;
    let geometry = WindowGeometry::default();
    let player_position = pos2(800.0, 200.0);
    let player_size = window_size(WindowKind::Player, &geometry, pp);
    let playlist_size = window_size(WindowKind::Playlist, &geometry, pp);
    let target_left = player_position.x;
    let target_top = player_position.y + player_size.y + theme::size::WINDOW_GAP;
    let desired = pos2(target_left + 2.4, target_top + 3.2);

    let delta = snap_group(
        &[(WindowKind::Playlist, desired, playlist_size)],
        &[(WindowKind::Player, player_position, player_size)],
        screen(),
        theme::size::WINDOW_GAP,
        theme::size::SNAP_DISTANCE,
        theme::size::SNAP_DISTANCE,
        pp,
    );
    let snapped = pos2(desired.x + delta.x, desired.y + delta.y);

    assert_on_grid(snapped.x, pp);
    assert_on_grid(snapped.y, pp);
    assert!((snapped.x - target_left).abs() < 1e-3);
    assert!((snapped.y - target_top).abs() < 1e-3);
}
