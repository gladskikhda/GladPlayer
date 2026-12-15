//! Импорт не ждёт ввода пользователя (M2-R8).
//!
//! Результаты io-пула приходят **между** кадрами, а egui без запроса
//! перерисовки окно не рисует. Без запроса перерисовки список ждал бы
//! следующего движения мыши: обход папки заканчивался бы, а треки появлялись
//! бы только потом (`docs/05-playlist.md`, §2).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;
use gladplayer_app::draw::draw_window;
use gladplayer_app::fonts;
use gladplayer_app::library_client::LibraryClient;
use gladplayer_app::state::AppState;
use gladplayer_app::window::pump_library;
use gladplayer_app::windows;
use gladplayer_library::tags::{TagError, TagInfo, TagReader};
use gladplayer_ui::theme;

/// Контекст egui с системными шрифтами приложения.
fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::system_fonts());
    ctx
}

/// Экран окна плейлиста: 420×292 (`docs/02-ui-spec.md`, §4).
fn screen() -> egui::Rect {
    egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(theme::size::PLAYLIST_W, theme::size::PLAYLIST_H),
    )
}

/// Читатель-подделка: отвечает не сразу — как настоящий пул, который читает
/// файл и только потом отдаёт теги.
struct SlowReader {
    /// Задержка чтения.
    delay: Duration,
}

impl TagReader for SlowReader {
    fn read(&self, _path: &Path) -> Result<TagInfo, TagError> {
        std::thread::sleep(self.delay);
        Ok(TagInfo {
            title: Some("Название".to_owned()),
            duration: Some(Duration::from_secs(90)),
            ..TagInfo::default()
        })
    }
}

/// Каталог с одним аудиофайлом: имя уникально на каждый тест.
struct Fixture {
    /// Путь к каталогу фикстуры.
    path: PathBuf,
}

impl Fixture {
    /// Создать каталог с одним аудиофайлом.
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |value| value.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "gladplayer-app-wake-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("каталог фикстуры создан");
        std::fs::write(path.join("one.mp3"), b"fixture").expect("файл фикстуры записан");
        Self { path }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Уборка не должна ронять тест: каталог могли убрать заранее.
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Запросы перерисовки, записанные обратным вызовом egui.
type Repaints = Arc<Mutex<Vec<(egui::ViewportId, Duration)>>>;

/// Записывать запросы перерисовки: обратный вызов — единственный способ
/// отличить запрос приложения от внутренних запросов egui.
fn record_repaints(ctx: &egui::Context) -> Repaints {
    let seen: Repaints = Arc::new(Mutex::new(Vec::new()));
    let recorder = Arc::clone(&seen);
    ctx.set_request_repaint_callback(move |info: egui::RequestRepaintInfo| {
        recorder
            .lock()
            .expect("замок не отравлен")
            .push((info.viewport_id, info.delay));
    });
    seen
}

/// Был ли запрос перерисовки корневого вьюпорта с задержкой.
///
/// egui уменьшает задержку на предсказанное время кадра, поэтому сравнение
/// идёт по диапазону: запрос с нулевой задержкой — это «перерисовать сейчас»,
/// а отложенный — наш просыпающий запрос.
fn has_wake_up(seen: &Repaints) -> bool {
    seen.lock()
        .expect("замок не отравлен")
        .iter()
        .any(|(viewport, delay)| {
            *viewport == egui::ViewportId::ROOT
                && *delay > Duration::ZERO
                && *delay <= gladplayer_app::window::LIBRARY_POLL_INTERVAL
        })
}

/// Пока идёт обход, клиент занят: приложение должно проснуться и забрать
/// результат — иначе список ждал бы ввода пользователя.
#[test]
fn the_app_wakes_up_while_the_pool_works() {
    let ctx = context();
    let seen = record_repaints(&ctx);
    let fixture = Fixture::new("busy");
    let mut state = AppState::default();
    let mut client = LibraryClient::with_reader(Arc::new(SlowReader {
        delay: Duration::from_millis(50),
    }))
    .expect("пул собран");

    client.submit_scan(vec![fixture.path.clone()], None);
    assert!(client.is_busy(), "обход идёт — клиент занят");

    // Прогреть контекст: шрифтовой атлас просит перерисовку сам, и egui
    // сообщает о запросах только когда задержка уменьшается.
    for _ in 0..3 {
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen()),
                ..Default::default()
            },
            |ctx| {
                pump_library(ctx, &mut state, &mut client);
            },
        );
    }

    // Кадр приложения: насос пула и запрос перерисовки.
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(screen()),
            ..Default::default()
        },
        |ctx| {
            pump_library(ctx, &mut state, &mut client);
        },
    );

    assert!(
        has_wake_up(&seen),
        "пока пул работает, приложение должно проснуться"
    );
}

/// Пока читаются теги, клиент тоже занят: пачка придёт не сразу.
#[test]
fn the_client_is_busy_while_the_tags_are_read() {
    let mut state = AppState::default();
    let mut client = LibraryClient::with_reader(Arc::new(SlowReader {
        delay: Duration::from_millis(50),
    }))
    .expect("пул собран");

    client.submit_tags(vec![(
        state.playlist.push(Path::new("/music/one.mp3")),
        PathBuf::from("/music/one.mp3"),
    )]);

    assert!(client.is_busy(), "теги читаются — клиент занят");
}

/// Пул свободен — клиент считается свободным: приложению просыпаться незачем.
#[test]
fn the_client_is_idle_when_nothing_is_going_on() {
    let client = LibraryClient::with_reader(Arc::new(SlowReader {
        delay: Duration::from_millis(1),
    }))
    .expect("пул собран");

    assert!(!client.is_busy(), "пул свободен");
}

/// Пул свободен — перерисовка не запрошена: приложение спит.
#[test]
fn the_app_sleeps_when_the_pool_is_idle() {
    let ctx = context();
    let seen = record_repaints(&ctx);
    let mut state = AppState::default();
    let mut client = LibraryClient::with_reader(Arc::new(SlowReader {
        delay: Duration::from_millis(1),
    }))
    .expect("пул собран");

    // Прогреть контекст: шрифтовой атлас просит перерисовку сам и маскирует
    // поведение приложения.
    for _ in 0..3 {
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen()),
                ..Default::default()
            },
            |ctx| {
                pump_library(ctx, &mut state, &mut client);
            },
        );
    }

    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(screen()),
            ..Default::default()
        },
        |ctx| {
            pump_library(ctx, &mut state, &mut client);
        },
    );

    assert!(!has_wake_up(&seen), "пул свободен — перерисовка не нужна");
}

/// Окно плейлиста рисуется по состоянию: пустой список — состояние `Empty`.
#[test]
fn the_playlist_window_draws_from_the_state() {
    let ctx = context();
    let state = Arc::new(Mutex::new(AppState::default()));
    let client = Arc::new(Mutex::new(
        gladplayer_app::audio_client::AudioClient::new_null(),
    ));
    let library = Arc::new(Mutex::new(
        LibraryClient::with_reader(Arc::new(SlowReader {
            delay: Duration::from_millis(1),
        }))
        .expect("пул собран"),
    ));

    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(screen()),
            ..Default::default()
        },
        |ctx| draw_window(ctx, windows::PLAYLIST, &state, &client, &library),
    );

    let guard = state.lock().expect("замок не отравлен");
    assert!(guard.playlist.is_empty(), "список пуст");
}

/// Сценарий владельца: папка брошена в окно — треки появляются в списке сами.
///
/// Путь уходит в io-пул в кадре дропа, а результат обхода приходит следующими
/// кадрами. Ввода пользователя между ними нет — список наполняется сам
/// (`docs/05-playlist.md`, §2).
#[test]
fn a_dropped_folder_lands_in_the_list() {
    let ctx = context();
    let state = Arc::new(Mutex::new(AppState::default()));
    let client = Arc::new(Mutex::new(
        gladplayer_app::audio_client::AudioClient::new_null(),
    ));
    let library = Arc::new(Mutex::new(
        LibraryClient::with_reader(Arc::new(SlowReader {
            delay: Duration::from_millis(1),
        }))
        .expect("пул собран"),
    ));
    let fixture = Fixture::new("drop");

    // Кадр с дропом: путь каталога уходит в пул.
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(screen()),
            dropped_files: vec![egui::DroppedFile {
                path: Some(fixture.path.clone()),
                name: "каталог".to_owned(),
                mime: String::new(),
                last_modified: None,
                bytes: None,
            }],
            ..Default::default()
        },
        |ctx| draw_window(ctx, windows::PLAYLIST, &state, &client, &library),
    );

    // Кадры без ввода: насос забирает результат обхода.
    let mut filled = false;
    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(5));
        let mut guard = state.lock().expect("замок не отравлен");
        let mut lib = library.lock().expect("замок не отравлен");
        pump_library(&ctx, &mut guard, &mut lib);
        if !guard.playlist.is_empty() {
            filled = true;
            break;
        }
    }

    assert!(
        filled,
        "треки из брошенной папки должны появиться в списке без ввода"
    );
}

/// Окно плейлиста — отдельное окно ОС: egui рисует его по запросу
/// перерисовки **своего** вьюпорта, а запрос корневого вьюпорта дочернее окно
/// не касается. Поэтому изменившийся список должен просить перерисовку окна
/// плейлиста: иначе список полон, а окно показывает старую картинку — до
/// первого события мыши в нём (`docs/05-playlist.md` §2).
#[test]
fn the_playlist_window_asks_for_a_repaint_when_the_list_changes() {
    let ctx = context();
    let seen = record_repaints(&ctx);
    let fixture = Fixture::new("window-repaint");
    let mut state = AppState::default();
    let mut client = LibraryClient::with_reader(Arc::new(SlowReader {
        delay: Duration::from_millis(1),
    }))
    .expect("пул собран");

    client.submit_scan(vec![fixture.path.clone()], None);

    // Кадры без ввода: насос забирает результат обхода.
    let mut filled = false;
    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(5));
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen()),
                ..Default::default()
            },
            |ctx| {
                pump_library(ctx, &mut state, &mut client);
            },
        );
        if !state.playlist.is_empty() {
            filled = true;
            break;
        }
    }

    assert!(
        filled,
        "треки из каталога должны появиться в списке без ввода"
    );

    let playlist = windows::PLAYLIST.viewport_id();
    assert!(
        seen.lock()
            .expect("замок не отравлен")
            .iter()
            .any(|(viewport, _)| *viewport == playlist),
        "изменившийся список должен просить перерисовку окна плейлиста"
    );
}
