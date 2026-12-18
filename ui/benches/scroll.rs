//! Бюджет кадра при прокрутке (docs/08-quality.md, §3): `scroll_50k` ≤ 1.2 мс.
//!
//! Меряется кадр окна плейлиста на списке из 50 000 треков после прокрутки
//! на 1000 px: то же, что делает приложение, когда пользователь прокрутил
//! список колесом, — виджет рисует видимый срез при новом смещении.
//!
//! Контекст egui настоящий: тот же `CentralPanel` с рамкой `NONE`, тот же
//! размер окна (420×292) и та же тема, что и в приложении (`app/src/draw.rs`).
//! Растеризация не измеряется — бюджет про отрисовку, а не про вывод на экран.
//!
//! В кадре участвуют только видимые строки (INV-10): срез считает та же
//! чистая функция `visible_range`, что и в приложении, а виджет по тому же
//! диапазону ограничивает число нарисованных строк.
//!
//! Дополнительно измеряется `scroll_50k_frame` — полный кадр egui
//! (`ctx.run` вместе с отрисовкой). Это служебная величина: она показывает,
//! сколько стоит кармит обвязка egui, и бюджету `scroll_50k` не соответствует.

// Макрос `criterion_group` генерирует функцию без документации —
// `missing_docs` на ней срабатывает, а документацию к ней не приписать.
#![allow(missing_docs)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use criterion::{Criterion, criterion_group, criterion_main};
use gladplayer_library::playlist::Playlist;
use gladplayer_ui::Density;
use gladplayer_ui::i18n;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::playlist::{
    self, EmptyState, PlaylistNav, PlaylistRow, PlaylistScroll, PlaylistView,
};
use gladplayer_ui::widgets::playlist_rows;

/// Треков в списке.
const TRACKS: usize = 50_000;

/// Плотность строк: как в приложении по умолчанию.
const DENSITY: Density = Density::Cozy;

/// Прокрутка списка, px: на столько список прокручен перед кадром.
const SCROLL: f32 = 1000.0;

/// Размер окна плейлиста, px (`docs/02-ui-spec.md`, §4).
fn window() -> egui::Vec2 {
    egui::Vec2::new(playlist::WIDTH, playlist::HEIGHT)
}

/// Тема оформления: тёмная, как в приложении по умолчанию.
fn theme() -> theme::Theme {
    theme::Theme::resolve(theme::ThemeMode::Dark, true)
}

/// Плейлист из 50 000 треков: теги не читаются, слепки поиска не нужны.
fn fixture() -> Playlist {
    let paths: Vec<PathBuf> = (0..TRACKS)
        .map(|index| PathBuf::from(format!("/music/artist/album/track-{index:05}.flac")))
        .collect();
    let mut playlist = Playlist::new();
    playlist.extend(paths.as_slice());
    playlist
}

/// Строки видимого среза при заданной прокрутке — как собирает приложение
/// (`app/src/draw.rs`).
///
/// Возвращает строки и состояние прокрутки: срез считает чистая функция
/// `visible_range`, поэтому в кадр попадают только видимые строки (INV-10).
fn visible_rows(playlist: &Playlist, offset: f32) -> (Vec<PlaylistRow>, PlaylistScroll) {
    let row_height = theme::size::list_row_height(DENSITY);
    let list_height = playlist_rows::list_height(window().y);
    let total_rows = playlist.visible().len();
    let range = playlist_rows::visible_range(total_rows, row_height, list_height, offset);
    let rows = playlist
        .visible()
        .get(range.clone())
        .unwrap_or_default()
        .iter()
        .enumerate()
        .filter_map(|(row, index)| {
            let track = playlist.items().get(*index as usize)?;
            Some(PlaylistRow {
                id: track.id,
                number: range.start as u32 + row as u32 + 1,
                title: track.title.clone(),
                duration: Some("3:21".to_owned()),
                state: gladplayer_library::TrackState::Ok,
                playing: row == 0,
                selected: row == 0,
            })
        })
        .collect();
    (
        rows,
        PlaylistScroll {
            offset,
            total_rows,
            first_row: range.start,
        },
    )
}

/// Счётчик окна: «N треков · время» — как в приложении.
fn counter(playlist: &Playlist) -> String {
    let total = playlist.len().to_string();
    let tracks = i18n::t("window.playlist.tracks");
    i18n::t_with(
        "window.playlist.counter_total",
        &[
            ("total", total.as_str()),
            ("tracks", tracks.as_str()),
            ("time", "0:00"),
        ],
    )
}

/// Контекст egui с темой и таблицей шрифтов.
fn context() -> egui::Context {
    let ctx = egui::Context::default();
    // egui применяет новую таблицу шрифтов со следующего кадра, поэтому
    // первый кадр только регистрирует семейство `system-bold` (на
    // непривязанном семействе egui паникует).
    let mut definitions = egui::FontDefinitions::default();
    definitions.families.insert(
        egui::FontFamily::Name(theme::BOLD_FAMILY.into()),
        vec!["Ubuntu-Light".to_owned()],
    );
    ctx.set_fonts(definitions);
    theme::apply(&ctx, &theme());
    ctx
}

/// Время кадра: отдельно отрисовка окна и кадр целиком.
struct FrameTimes {
    /// Время вызова `playlist::draw`.
    draw: Duration,
    /// Время кадра целиком: `ctx.run` вместе с отрисовкой.
    frame: Duration,
}

/// Прогнать кадр: окно плейлиста в настоящем контексте egui.
fn frame(ctx: &mut egui::Context, palette: &theme::Palette, view: &PlaylistView) -> FrameTimes {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, window())),
        ..Default::default()
    };
    let mut times = FrameTimes {
        draw: Duration::ZERO,
        frame: Duration::ZERO,
    };
    let start = Instant::now();
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let draw_start = Instant::now();
                playlist::draw(ui, palette, view);
                times.draw += draw_start.elapsed();
            });
    });
    times.frame = start.elapsed();
    times
}

/// Проверка, что кадр действительно что-то нарисовал.
///
/// Без неё молча измерялся бы пустой кадр, и число в отчёте ничего бы не
/// значило: виджет нарисовал бы ноль строк, а бюджет — «выполнен».
fn assert_frame_drew(ctx: &mut egui::Context, palette: &theme::Palette, view: &PlaylistView) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, window())),
        ..Default::default()
    };
    let output = ctx.run(input, |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                playlist::draw(ui, palette, view);
            });
    });
    let texts = output
        .shapes
        .iter()
        .filter(|clipped| matches!(&clipped.shape, egui::Shape::Text(_)))
        .count();
    // У каждой строки три подписи: номер, название и длительность.
    assert!(
        texts >= view.rows.len() * 3,
        "кадр должен нарисовать строки: подписей {texts}, строк {}",
        view.rows.len()
    );
}

fn scroll_50k(c: &mut Criterion) {
    let playlist = fixture();
    let (rows, scroll) = visible_rows(&playlist, SCROLL);
    let counter = counter(&playlist);
    let view = PlaylistView {
        query: "",
        counter: &counter,
        rows: &rows,
        empty: EmptyState::None,
        density: DENSITY,
        footer_time: "0:00 / 3:21",
        scroll,
        nav: PlaylistNav::default(),
        scanning: false,
        import_menu: false,
        context_menu: None,
        properties: None,
        clear_confirm: false,
    };
    let palette = theme().palette;
    let mut ctx = context();

    // Прогрев: egui применяет новую таблицу шрифтов со следующего кадра,
    // поэтому первый кадр вне измерения.
    let _ = frame(&mut ctx, palette, &view);
    assert_frame_drew(&mut ctx, palette, &view);

    c.bench_function("scroll_50k", |b| {
        b.iter_custom(|iters| {
            let mut elapsed = Duration::ZERO;
            for _ in 0..iters {
                elapsed += frame(&mut ctx, palette, &view).draw;
            }
            elapsed
        })
    });

    c.bench_function("scroll_50k_frame", |b| {
        b.iter_custom(|iters| {
            let mut elapsed = Duration::ZERO;
            for _ in 0..iters {
                elapsed += frame(&mut ctx, palette, &view).frame;
            }
            elapsed
        })
    });
}

criterion_group!(benches, scroll_50k);
criterion_main!(benches);
