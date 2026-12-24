//! Golden-снимки трёх окон (docs/08-quality.md, §2).
//!
//! Рендер детерминирован: шрифты вендоренные (DejaVu), а не системные —
//! иначе снимок на Windows не совпал бы с тем же снимком на macOS.
//!
//! Тест помечен `#[ignore]`: локально его запускают вручную, в CI — задача
//! `snapshots`. Допуск — 0 пикселей (docs/08-quality.md, §2): эталон снят в том
//! же окружении (`ubuntu-latest`), в котором его сравнивает CI, поэтому
//! растеризация совпадает. На машине разработчика снимок может отличаться —
//! поэтому вне Linux он складывается в отдельный каталог (`snapshot_dir`) и
//! эталон CI не затирает. Точную гарантию геометрии дают тесты координат.

use std::sync::{Arc, LazyLock, OnceLock};
use std::time::Duration;

use egui::{FontData, Vec2};
use egui_kittest::{Harness, OsThreshold, SnapshotOptions};
use gladplayer_library::{Playlist, TrackId};
use gladplayer_ui::Density;
use gladplayer_ui::i18n;
use gladplayer_ui::theme::{self, Theme, ThemeMode};
use gladplayer_ui::widgets::eq::EqView;
use gladplayer_ui::widgets::frame::{self, WindowFrame};
use gladplayer_ui::widgets::player::PlayerView;
use gladplayer_ui::widgets::playlist::{
    EmptyState, PlaylistNav, PlaylistRow, PlaylistScroll, PlaylistView,
};
use gladplayer_ui::widgets::{eq, player, playlist};

/// Шрифты снимка: вендоренный DejaVu.
fn fonts() -> egui::FontDefinitions {
    let mut definitions = egui::FontDefinitions::default();
    definitions.font_data.insert(
        "dejavu".to_owned(),
        Arc::new(FontData::from_owned(
            include_bytes!("../../design/fonts/DejaVuSans.ttf").to_vec(),
        )),
    );
    definitions.font_data.insert(
        "dejavu-bold".to_owned(),
        Arc::new(FontData::from_owned(
            include_bytes!("../../design/fonts/DejaVuSans-Bold.ttf").to_vec(),
        )),
    );
    definitions.font_data.insert(
        "dejavu-mono".to_owned(),
        Arc::new(FontData::from_owned(
            include_bytes!("../../design/fonts/DejaVuSansMono.ttf").to_vec(),
        )),
    );
    definitions
        .families
        .insert(egui::FontFamily::Proportional, vec!["dejavu".into()]);
    definitions
        .families
        .insert(egui::FontFamily::Monospace, vec!["dejavu-mono".into()]);
    definitions.families.insert(
        egui::FontFamily::Name(theme::BOLD_FAMILY.into()),
        vec!["dejavu-bold".into()],
    );
    definitions
}

/// Данные окна проигрывателя.
fn player_view(playing: bool) -> PlayerView<'static> {
    let mut spectrum = [0.0_f32; 48];
    for (index, value) in spectrum.iter_mut().enumerate() {
        let a = (index as f32 * 0.55).sin().abs();
        let b = (index as f32 * 0.19 + 1.2).sin().abs();
        *value = (a * 0.55 + b * 0.45).min(1.0) * 0.92;
    }
    PlayerView {
        title: "Sultans of Swing",
        artist: "Dire Straits",
        album: "Alchemy Live",
        params: "FLAC, 44.1 kHz, 320 kbps, Stereo",
        cover: None,
        position: Duration::from_secs(102),
        duration: Duration::from_secs(247),
        playing,
        loading: false,
        volume: 0.68,
        muted: false,
        spectrum,
        energy_saving: false,
        shuffle: false,
        repeat: gladplayer_library::RepeatMode::Sequential,
        eq_open: true,
        playlist_open: true,
        about_open: false,
    }
}

/// Данные пустого окна проигрывателя: ничего не открыто.
fn player_view_empty() -> PlayerView<'static> {
    PlayerView {
        title: "",
        artist: "",
        album: "",
        params: "",
        cover: None,
        position: Duration::ZERO,
        duration: Duration::ZERO,
        playing: false,
        loading: false,
        volume: 0.68,
        muted: false,
        spectrum: [0.0_f32; 48],
        energy_saving: false,
        shuffle: false,
        repeat: gladplayer_library::RepeatMode::Sequential,
        eq_open: false,
        playlist_open: false,
        about_open: false,
    }
}

/// Данные окна эквалайзера.
fn eq_view(enabled: bool) -> EqView<'static> {
    EqView {
        enabled,
        auto: false,
        preset: "Flat",
        preamp: 0.0,
        bands: [
            -0.05, 0.15, 0.275, 0.2, 0.05, -0.075, 0.075, 0.225, 0.3, 0.125,
        ],
        presets: &[],
        preset_menu: false,
        delete_enabled: false,
        save_dialog: None,
    }
}

/// Строки плейлиста — из эталонного макета (`design/make_mockup.py`).
///
/// Семь видимых строк, у седьмой нет файла. Восьмая строка — за нижней
/// границей списка (восемь строк — это состояние плейлиста из
/// `docs/08-quality.md`, §2), в кадр она не попадает: виджет рисует только
/// видимые строки (INV-10). Тогда снимок сравним с макетом, а не с
/// абстрактным набором.
static ROWS: LazyLock<Vec<PlaylistRow>> = LazyLock::new(|| {
    let mut playlist = Playlist::new();
    let ids: Vec<TrackId> = (0..8)
        .map(|index| playlist.push(std::path::Path::new(&format!("/demo/track{index}.mp3"))))
        .collect();
    // Строка 1 — «Исполнитель — Название», строка 2 — альбом: как соберёт
    // приложение (`docs/02-ui-spec.md` §4.1), чтобы снимок сравним с макетом.
    [
        (
            1,
            "Dire Straits — Private Investigations",
            "Alchemy Live",
            Some("6:46"),
        ),
        (
            2,
            "Dire Straits — Sultans of Swing",
            "Communiqué",
            Some("5:47"),
        ),
        (
            3,
            "Dire Straits — Down to the Waterline",
            "Dire Straits",
            Some("4:10"),
        ),
        (
            4,
            "Dire Straits — Romeo and Juliet",
            "Alchemy Live",
            Some("6:00"),
        ),
        (
            5,
            "Dire Straits — Tunnel of Love",
            "Alchemy Live",
            Some("8:11"),
        ),
        (
            6,
            "Dire Straits — Telegraph Road",
            "Alchemy Live",
            Some("14:20"),
        ),
        (
            7,
            "Dire Straits — Brothers in Arms",
            "Brothers in Arms",
            None,
        ),
        (
            8,
            "Dire Straits — Money for Nothing",
            "Dire Straits",
            Some("4:26"),
        ),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (number, title, album, duration))| PlaylistRow {
        id: ids[index],
        number,
        title: title.to_owned(),
        album: Some(album.to_owned()),
        duration: duration.map(str::to_owned),
        state: if duration.is_some() {
            gladplayer_library::TrackState::Ok
        } else {
            gladplayer_library::TrackState::Missing
        },
        playing: index == 1,
        selected: index == 1,
    })
    .collect()
});

/// Счётчик плейлиста — как в приложении: числа и слово «треков» из i18n
/// (INV-9: слово переводимо, числа — данные).
fn counter() -> &'static str {
    static COUNTER: OnceLock<String> = OnceLock::new();
    COUNTER
        .get_or_init(|| format!("128 {} · 8:42:19", i18n::t("window.playlist.tracks")))
        .as_str()
}

/// Данные окна плейлиста.
fn playlist_view(empty: bool) -> PlaylistView<'static> {
    PlaylistView {
        query: "",
        counter: counter(),
        rows: if empty { &[] } else { &ROWS[..] },
        empty: if empty {
            EmptyState::Empty
        } else {
            EmptyState::None
        },
        density: Density::Dense,
        scroll: PlaylistScroll {
            offset: 0.0,
            total_rows: ROWS.len(),
            first_row: 0,
        },
        nav: PlaylistNav::default(),
        // Обход каталога не идёт: на месте кнопки «+ ФАЙЛ/ПАПКА» стоит
        // «Отмена» (`docs/02-ui-spec.md`, §4.2), но в снимке обхода нет.
        scanning: false,
        // Меню импорта закрыто: карточка в снимке не нужна.
        import_menu: false,
        context_menu: None,
        properties: None,
        clear_confirm: false,
    }
}

/// Каталог снимков.
///
/// Эталон CI лежит в `ui/tests/snapshots/` и снят на `ubuntu-latest` — в том
/// же окружении, где CI его сравнивает. На других ОС снимки кладутся в
/// подкаталог `local`, чтобы локальный прогон не затирал эталон.
fn snapshot_dir() -> std::path::PathBuf {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    if cfg!(target_os = "linux") {
        base
    } else {
        base.join("local")
    }
}

/// Снимок одного окна.
///
/// Замыкание получает `&mut Ui`: `WindowFrame::show` требует изменяемую
/// ссылку, а виджеты (`player::draw` и другие) принимают `&Ui` — компилятор
/// делает реборр сам.
fn snapshot<F>(name: &str, dark: bool, size: Vec2, draw: F)
where
    F: Fn(&mut egui::Ui, &theme::Palette),
{
    let theme = Theme::resolve(
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        dark,
    );
    let mut frame = 0_u32;
    let mut harness = Harness::builder()
        .with_size(size)
        .with_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        })
        // Без `.wgpu()` харнесс остаётся на `LazyRenderer`, и `render()`
        // возвращает «No default renderer available» — снимок не получится.
        .wgpu()
        .build(move |ctx| {
            frame += 1;
            if frame == 1 {
                // egui применяет новую таблицу шрифтов и визуальный стиль
                // со СЛЕДУЮЩЕГО кадра: в первом кадре только регистрируем
                // их, содержимое рисуется во втором.
                ctx.set_fonts(fonts());
                theme::apply(ctx, &theme);
                return;
            }
            // `CentralPanel` без отступов: `ui.max_rect()` — ровно окно.
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    // Корпус и рамку окна рисует виджет `WindowFrame` — так
                    // же, как `app/src/draw.rs`: один код на приложение и
                    // снимок, поэтому снимок совпадает с тем, что видно в
                    // окне.
                    draw(ui, theme.palette);
                    frame::draw_border(ui, theme.palette);
                });
        });
    harness.run();
    harness.snapshot_options(
        name,
        &SnapshotOptions::new()
            // Цветовой допуск на пиксель — по умолчанию egui_kittest (0.6):
            // сглаживание шрифта между бэкендами может отличаться.
            .threshold(0.6_f32)
            // Допуск по числу пикселей — ноль: полное совпадение
            // (docs/08-quality.md, §2). Значение задано явно, чтобы расхождение
            // с эталоном нельзя было спрятать за молчаливым дефолтом.
            .failed_pixel_count_threshold(OsThreshold::new(0))
            .output_path(snapshot_dir()),
    );
}

#[test]
#[ignore = "требует wgpu-рендерера; запускается в CI-задаче snapshots"]
fn windows_match_golden_snapshots() {
    for dark in [true, false] {
        let suffix = if dark { "dark" } else { "light" };

        snapshot(
            &format!("player_empty_{suffix}"),
            dark,
            Vec2::new(420.0, 250.0),
            |ui, palette| {
                WindowFrame::new(i18n::t("window.player.title")).show(ui, palette);
                player::draw(ui, palette, &player_view_empty());
            },
        );
        snapshot(
            &format!("player_playing_{suffix}"),
            dark,
            Vec2::new(420.0, 250.0),
            |ui, palette| {
                WindowFrame::new(i18n::t("window.player.title")).show(ui, palette);
                player::draw(ui, palette, &player_view(true));
            },
        );
        snapshot(
            &format!("eq_on_{suffix}"),
            dark,
            Vec2::new(420.0, 190.0),
            |ui, palette| {
                WindowFrame::new(i18n::t("window.eq.title"))
                    .with_minimize(false)
                    .show(ui, palette);
                let _ = eq::draw(ui, palette, &eq_view(true));
            },
        );
        snapshot(
            &format!("eq_off_{suffix}"),
            dark,
            Vec2::new(420.0, 190.0),
            |ui, palette| {
                WindowFrame::new(i18n::t("window.eq.title"))
                    .with_minimize(false)
                    .show(ui, palette);
                let _ = eq::draw(ui, palette, &eq_view(false));
            },
        );
        snapshot(
            &format!("playlist_rows_{suffix}"),
            dark,
            Vec2::new(420.0, 292.0),
            |ui, palette| {
                WindowFrame::new(i18n::t("window.playlist.title"))
                    .with_minimize(false)
                    .show(ui, palette);
                playlist::draw(ui, palette, &playlist_view(false));
            },
        );
        snapshot(
            &format!("playlist_empty_{suffix}"),
            dark,
            Vec2::new(420.0, 292.0),
            |ui, palette| {
                WindowFrame::new(i18n::t("window.playlist.title"))
                    .with_minimize(false)
                    .show(ui, palette);
                playlist::draw(ui, palette, &playlist_view(true));
            },
        );
    }
}
