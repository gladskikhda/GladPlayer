//! Отрисовка окон на дробном масштабе (M5-3, задача 10).
//!
//! Проверяет, что три окна и «О программе» рисуются без паники при
//! 125/150/200 %, текстовые фигуры есть, а метрики текста не меняются
//! от кадра к кадру.

use std::time::Duration;

use egui::epaint::ClippedShape;
use egui::{Context, Pos2, RawInput, Rect, Shape, Vec2, ViewportId, ViewportInfo};
use gladplayer_ui::Density;
use gladplayer_ui::i18n::Language;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::about::{self, AboutTab, AboutView};
use gladplayer_ui::widgets::eq::{self, EqView};
use gladplayer_ui::widgets::player::{self, PlayerView};
use gladplayer_ui::widgets::playlist::{
    self, EmptyState, PlaylistNav, PlaylistScroll, PlaylistView,
};

/// Масштабы, которые нужно покрыть (125/150/200 %).
const SCALES: [f32; 3] = [1.25, 1.5, 2.0];

/// Какое окно рисуем.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Window {
    /// Проигрыватель.
    Player,
    /// Эквалайзер.
    Equalizer,
    /// Плейлист.
    Playlist,
    /// «О программе».
    About,
}

impl Window {
    /// Все окна приложения.
    const ALL: [Window; 4] = [Self::Player, Self::Equalizer, Self::Playlist, Self::About];

    /// Размер окна в логических точках.
    fn size(self) -> Vec2 {
        match self {
            Self::Player => Vec2::new(player::WIDTH, player::HEIGHT),
            Self::Equalizer => Vec2::new(eq::WIDTH, eq::HEIGHT),
            Self::Playlist => Vec2::new(playlist::WIDTH, playlist::HEIGHT),
            Self::About => Vec2::new(about::WIDTH, about::HEIGHT),
        }
    }
}

/// Входной кадр egui заданного размера и масштаба.
fn input(size: Vec2, pixels_per_point: f32) -> RawInput {
    let viewport = ViewportInfo {
        native_pixels_per_point: Some(pixels_per_point),
        ..ViewportInfo::default()
    };
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        viewports: [(ViewportId::ROOT, viewport)].into_iter().collect(),
        ..RawInput::default()
    }
}

/// Контекст с зарегистрированным семейством полужирного шрифта.
fn context() -> Context {
    let ctx = Context::default();
    let mut definitions = egui::FontDefinitions::default();
    definitions
        .families
        .insert(theme::bold_family(), vec!["Ubuntu-Light".to_owned()]);
    ctx.set_fonts(definitions);
    ctx
}

/// Отрисовать окно в текущем контексте и вернуть шейпы кадра.
fn draw_window(
    ctx: &Context,
    window: Window,
    size: Vec2,
    pixels_per_point: f32,
) -> Vec<ClippedShape> {
    let output = ctx.run(input(size, pixels_per_point), |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| match window {
                Window::Player => player::draw(ui, &theme::DARK, &player_view()),
                Window::Equalizer => {
                    let _ = eq::draw(ui, &theme::DARK, &eq_view());
                }
                Window::Playlist => {
                    let _ = playlist::draw(ui, &theme::DARK, &playlist_view());
                }
                Window::About => {
                    let _ = about::draw(ui, &theme::DARK, &about_view());
                }
            });
    });
    output.shapes
}

/// Данные проигрывателя для отрисовки.
fn player_view() -> PlayerView<'static> {
    PlayerView {
        title: "Название трека",
        artist: "Исполнитель",
        album: "Альбом",
        params: "FLAC, 44.1 kHz, 320 kbps, Stereo",
        cover: None,
        position: Duration::from_secs(30),
        duration: Duration::from_secs(180),
        playing: true,
        loading: false,
        volume: 0.5,
        muted: false,
        spectrum: [0.5; player::SPECTRUM_BARS],
        energy_saving: false,
        shuffle: false,
        repeat: gladplayer_library::RepeatMode::Sequential,
        eq_open: true,
        playlist_open: true,
        about_open: false,
    }
}

/// Данные эквалайзера для отрисовки.
fn eq_view() -> EqView<'static> {
    EqView {
        enabled: true,
        auto: false,
        preset: "Rock",
        preamp: 0.0,
        bands: [0.0; eq::BAND_COUNT],
        presets: &[],
        preset_menu: false,
        delete_enabled: false,
        save_dialog: None,
    }
}

/// Данные плейлиста для отрисовки.
fn playlist_view() -> PlaylistView<'static> {
    PlaylistView {
        query: "",
        counter: "128 треков · 8:42:19",
        rows: &[],
        empty: EmptyState::Empty,
        density: Density::Cozy,
        scroll: PlaylistScroll {
            offset: 0.0,
            total_rows: 0,
            first_row: 0,
        },
        nav: PlaylistNav::default(),
        scanning: false,
        import_menu: false,
        context_menu: None,
        properties: None,
        clear_confirm: false,
    }
}

/// Данные окна «О программе» для отрисовки.
fn about_view() -> AboutView<'static> {
    AboutView {
        name: "GladPlayer",
        version: "0.1.0",
        tab: AboutTab::Hotkeys,
        language: Language::Ru,
        theme: theme::ThemeMode::System,
        energy_saving: false,
    }
}

/// Прямоугольники галлеев всех текстовых фигур кадра.
fn text_rects(shapes: &[ClippedShape]) -> Vec<Rect> {
    let mut rects = Vec::new();
    for clipped in shapes {
        collect_rects(&clipped.shape, &mut rects);
    }
    rects
}

/// Рекурсивно собрать `galley.rect` текстовых фигур.
fn collect_rects(shape: &Shape, out: &mut Vec<Rect>) {
    match shape {
        Shape::Text(text) => out.push(text.galley.rect),
        Shape::Vec(children) => {
            for child in children {
                collect_rects(child, out);
            }
        }
        _ => {}
    }
}

#[test]
fn windows_render_at_fractional_scales() {
    for pp in SCALES {
        for window in Window::ALL {
            let ctx = context();
            let size = window.size();
            // Первый кадр применяет таблицу шрифтов, второй — рисует.
            let _ = draw_window(&ctx, window, size, pp);
            let shapes = draw_window(&ctx, window, size, pp);

            assert!(
                !shapes.is_empty(),
                "{window:?} при pp={pp}: нет нарисованных фигур"
            );
            let texts = text_rects(&shapes);
            assert!(
                !texts.is_empty(),
                "{window:?} при pp={pp}: нет текстовых фигур"
            );
            let actual = ctx.pixels_per_point();
            assert!(
                (actual - pp).abs() < 1e-3,
                "{window:?}: pixels_per_point {actual} != {pp}"
            );
        }
    }
}

#[test]
fn text_layout_is_stable_across_frames() {
    for pp in SCALES {
        for window in Window::ALL {
            let ctx = context();
            let size = window.size();
            // Кадр настройки шрифтов, затем два кадра отрисовки.
            let _ = draw_window(&ctx, window, size, pp);
            let first = draw_window(&ctx, window, size, pp);
            let second = draw_window(&ctx, window, size, pp);

            let first_rects = text_rects(&first);
            let second_rects = text_rects(&second);
            assert_eq!(
                first_rects.len(),
                second_rects.len(),
                "{window:?} при pp={pp}: число текстовых фигур изменилось между кадрами"
            );
            assert_eq!(
                first_rects, second_rects,
                "{window:?} при pp={pp}: метрики текста изменились между кадрами"
            );
        }
    }
}
