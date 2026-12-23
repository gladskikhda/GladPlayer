//! Смена трека обновляет текстуру обложки, не залипая на прежней (M5-R13).
//!
//! Во время чтения новой обложки в io-пуле окно плеера держит прежнюю
//! картинку, чтобы не мигать логотипом (`docs/02-ui-spec.md`, §2, P-16).
//! Как только пул возвращает обложку нового трека, виджет обязан загрузить
//! и нарисовать новую текстуру — а не доставать из кэша прежнюю под ключом
//! нового трека.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use gladplayer_app::audio_client::AudioClient;
use gladplayer_app::draw::draw_window;
use gladplayer_app::fonts;
use gladplayer_app::library_client::LibraryClient;
use gladplayer_app::state::{AppState, SharedState};
use gladplayer_app::window::pump_library;
use gladplayer_app::windows;
use gladplayer_library::tags::{CoverImage, TagError, TagInfo, TagReader};
use gladplayer_ui::theme;
use gladplayer_ui::widgets::player;

/// Заглушка читателя тегов с управляемой задержкой для выбранного пути.
///
/// Позволяет гарантированно отрисовать кадр в момент, пока io-пул ещё
/// декодирует обложку нового трека, без произвольных `sleep`.
struct GatedCoverReader {
    covers: Mutex<HashMap<PathBuf, Option<CoverImage>>>,
    /// Путь, чтение обложки которого ждёт открытия шлюза.
    gated_path: Mutex<Option<PathBuf>>,
    /// Шлюз: `(открыт, поток_дошёл_до_шлюза)`.
    gate: Mutex<(bool, bool)>,
    condvar: Condvar,
}

impl GatedCoverReader {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            covers: Mutex::new(HashMap::new()),
            gated_path: Mutex::new(None),
            gate: Mutex::new((true, false)),
            condvar: Condvar::new(),
        })
    }

    fn set_cover(&self, path: &Path, image: Option<CoverImage>) {
        self.covers
            .lock()
            .expect("замок обложек не отравлен")
            .insert(path.to_path_buf(), image);
    }

    /// Задержать чтение обложки для `path` до вызова `release`.
    fn block_path(&self, path: &Path) {
        *self.gated_path.lock().expect("замок пути не отравлен") = Some(path.to_path_buf());
        let mut gate = self.gate.lock().expect("замок шлюза не отравлен");
        *gate = (false, false);
    }

    /// Дождаться, пока поток пула дойдёт до чтения задержанного пути.
    fn wait_until_blocked(&self) {
        let mut gate = self.gate.lock().expect("замок шлюза не отравлен");
        let deadline = Instant::now() + Duration::from_secs(2);
        while !gate.1 {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(!remaining.is_zero(), "пул не начал читать обложку вовремя");
            let (guard, _) = self
                .condvar
                .wait_timeout(gate, remaining)
                .expect("condvar не отравлен");
            gate = guard;
        }
    }

    /// Отпустить задержанное чтение обложки.
    fn release(&self) {
        let mut gate = self.gate.lock().expect("замок шлюза не отравлен");
        gate.0 = true;
        self.condvar.notify_all();
    }
}

impl TagReader for GatedCoverReader {
    fn read(&self, _path: &Path) -> Result<TagInfo, TagError> {
        Ok(TagInfo::default())
    }

    fn read_cover(&self, path: &Path) -> Result<Option<CoverImage>, TagError> {
        let should_block = self
            .gated_path
            .lock()
            .expect("замок пути не отравлен")
            .as_deref()
            == Some(path);
        if should_block {
            let mut gate = self.gate.lock().expect("замок шлюза не отравлен");
            gate.1 = true;
            self.condvar.notify_all();
            while !gate.0 {
                gate = self.condvar.wait(gate).expect("condvar не отравлен");
            }
        }
        Ok(self
            .covers
            .lock()
            .expect("замок обложек не отравлен")
            .get(path)
            .cloned()
            .flatten())
    }
}

/// Одноцветная обложка 4×4 для проверки пикселей текстуры.
fn solid_cover(rgba: [u8; 4]) -> CoverImage {
    CoverImage {
        width: 4,
        height: 4,
        rgba: rgba.repeat(16),
    }
}

/// Модель текстурной памяти рендерера: применяет `textures_delta` между кадрами.
#[derive(Default)]
struct TextureStore {
    textures: HashMap<egui::TextureId, egui::ColorImage>,
}

impl TextureStore {
    fn apply(&mut self, delta: &egui::TexturesDelta) {
        for (id, image_delta) in &delta.set {
            let egui::ImageData::Color(image) = &image_delta.image;
            self.textures.insert(*id, (**image).clone());
        }
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    fn get(&self, id: egui::TextureId) -> Option<&egui::ColorImage> {
        self.textures.get(&id)
    }
}

/// Найти текстуру, которой в этом кадре нарисована область обложки P-16.
fn cover_texture_id(shapes: &[egui::epaint::ClippedShape]) -> Option<egui::TextureId> {
    let expected = egui::Rect::from_min_size(
        egui::pos2(player::COVER_LEFT, player::COVER_TOP),
        egui::Vec2::splat(player::COVER_SIZE),
    );
    for clipped in shapes {
        if let Some(id) = find_mesh_texture(&clipped.shape, expected) {
            return Some(id);
        }
    }
    None
}

fn find_mesh_texture(shape: &egui::Shape, expected: egui::Rect) -> Option<egui::TextureId> {
    match shape {
        egui::Shape::Mesh(mesh) => {
            let bounds = mesh.calc_bounds();
            if (bounds.min.x - expected.min.x).abs() < 1.0
                && (bounds.min.y - expected.min.y).abs() < 1.0
                && (bounds.width() - expected.width()).abs() < 1.0
                && (bounds.height() - expected.height()).abs() < 1.0
            {
                return Some(mesh.texture_id);
            }
            None
        }
        egui::Shape::Vec(shapes) => shapes
            .iter()
            .find_map(|child| find_mesh_texture(child, expected)),
        _ => None,
    }
}

/// Контекст egui со шрифтами приложения.
fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::system_fonts());
    ctx
}

/// Отрисовать один кадр окна проигрывателя и вернуть текстуру на месте P-16.
fn render_cover_image(
    ctx: &egui::Context,
    store: &mut TextureStore,
    state: &SharedState,
    audio: &Arc<Mutex<AudioClient>>,
    library: &Arc<Mutex<LibraryClient>>,
) -> egui::ColorImage {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(theme::size::PLAYER_W, theme::size::PLAYER_H),
        )),
        ..egui::RawInput::default()
    };
    let output = ctx.run(input, |ctx| {
        draw_window(ctx, windows::PLAYER, state, audio, library);
    });
    store.apply(&output.textures_delta);
    let texture_id = cover_texture_id(&output.shapes).expect("область обложки P-16 не нарисована");
    store
        .get(texture_id)
        .expect("текстура обложки должна быть загружена в рендерер")
        .clone()
}

/// Ждать, пока `pump_library` применит событие из пула.
fn pump_until_applied(
    ctx: &egui::Context,
    state: &SharedState,
    library: &Arc<Mutex<LibraryClient>>,
) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        let applied = {
            let mut state = state.lock().expect("замок состояния не отравлен");
            let mut library = library.lock().expect("замок библиотеки не отравлен");
            pump_library(ctx, &mut state, &mut library)
        };
        if applied {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("ответ io-пула с обложкой не пришёл за отведённое время");
}

/// Смена трека: во время декодирования остаётся прежняя обложка, а после
/// ответа пула на экране появляется текстура нового трека, а не закэшированная
/// обложка прежнего.
#[test]
fn track_change_renders_the_new_cover_after_keeping_the_previous_one() {
    let red = [220, 20, 20, 255];
    let blue = [20, 60, 230, 255];
    let first_path = Path::new("/music/first.mp3");
    let second_path = Path::new("/music/second.mp3");

    let reader = GatedCoverReader::new();
    reader.set_cover(first_path, Some(solid_cover(red)));
    reader.set_cover(second_path, Some(solid_cover(blue)));

    let mut initial = AppState::default();
    let first = initial.playlist.push(first_path);
    let second = initial.playlist.push(second_path);
    initial.playlist.set_current(first);

    let ctx = context();
    let mut store = TextureStore::default();
    let state: SharedState = Arc::new(Mutex::new(initial));
    let audio = Arc::new(Mutex::new(AudioClient::new_null()));
    let library = Arc::new(Mutex::new(
        LibraryClient::with_reader(reader.clone()).expect("io-пул собрался"),
    ));

    // Запрашиваем и получаем обложку первого трека (красную).
    {
        let mut s = state.lock().expect("замок состояния не отравлен");
        let mut l = library.lock().expect("замок библиотеки не отравлен");
        pump_library(&ctx, &mut s, &mut l);
    }
    pump_until_applied(&ctx, &state, &library);
    let first_frame = render_cover_image(&ctx, &mut store, &state, &audio, &library);
    assert_eq!(
        first_frame.pixels[0].to_srgba_unmultiplied(),
        red,
        "первый трек должен показывать свою красную обложку"
    );

    // Переключаемся на второй трек, чья обложка ещё читается в пуле.
    reader.block_path(second_path);
    state
        .lock()
        .expect("замок состояния не отравлен")
        .playlist
        .set_current(second);
    {
        let mut s = state.lock().expect("замок состояния не отравлен");
        let mut l = library.lock().expect("замок библиотеки не отравлен");
        pump_library(&ctx, &mut s, &mut l);
    }
    reader.wait_until_blocked();

    // Кадр во время декодирования: на экране держится прежняя красная обложка
    // (без мигания логотипом, M5-R13).
    let while_decoding = render_cover_image(&ctx, &mut store, &state, &audio, &library);
    assert_eq!(
        while_decoding.pixels[0].to_srgba_unmultiplied(),
        red,
        "пока новая обложка декодируется, должна оставаться прежняя"
    );

    // Пул заканчивает декодировать синюю обложку второго трека.
    reader.release();
    pump_until_applied(&ctx, &state, &library);

    // Следующий кадр обязан показать синюю обложку нового трека, а не
    // закэшированную красную от предыдущего.
    let second_frame = render_cover_image(&ctx, &mut store, &state, &audio, &library);
    assert_eq!(
        second_frame.pixels[0].to_srgba_unmultiplied(),
        blue,
        "после загрузки новой обложки окно плеера должно показывать обложку текущего трека"
    );
}

/// Переход на трек без обложки: во время декодирования держится прежняя,
/// после ответа `None` показывается логотип плеера.
#[test]
fn track_change_to_coverless_track_switches_to_logo_after_decode() {
    let red = [220, 20, 20, 255];
    let first_path = Path::new("/music/first.mp3");
    let second_path = Path::new("/music/no-cover.mp3");

    let reader = GatedCoverReader::new();
    reader.set_cover(first_path, Some(solid_cover(red)));

    let mut initial = AppState::default();
    let first = initial.playlist.push(first_path);
    let second = initial.playlist.push(second_path);
    initial.playlist.set_current(first);

    let ctx = context();
    let mut store = TextureStore::default();
    let state: SharedState = Arc::new(Mutex::new(initial));
    let audio = Arc::new(Mutex::new(AudioClient::new_null()));
    let library = Arc::new(Mutex::new(
        LibraryClient::with_reader(reader.clone()).expect("io-пул собрался"),
    ));

    {
        let mut s = state.lock().expect("замок состояния не отравлен");
        let mut l = library.lock().expect("замок библиотеки не отравлен");
        pump_library(&ctx, &mut s, &mut l);
    }
    pump_until_applied(&ctx, &state, &library);
    let first_frame = render_cover_image(&ctx, &mut store, &state, &audio, &library);
    assert_eq!(first_frame.size, [4, 4]);

    reader.block_path(second_path);
    state
        .lock()
        .expect("замок состояния не отравлен")
        .playlist
        .set_current(second);
    {
        let mut s = state.lock().expect("замок состояния не отравлен");
        let mut l = library.lock().expect("замок библиотеки не отравлен");
        pump_library(&ctx, &mut s, &mut l);
    }
    reader.wait_until_blocked();

    // Во время чтения — всё ещё прежняя обложка 4×4.
    let while_decoding = render_cover_image(&ctx, &mut store, &state, &audio, &library);
    assert_eq!(while_decoding.size, [4, 4]);

    // Ответ «обложки нет» возвращает логотип (не 4×4).
    reader.release();
    pump_until_applied(&ctx, &state, &library);
    let after_decode = render_cover_image(&ctx, &mut store, &state, &audio, &library);
    assert_ne!(
        after_decode.size,
        [4, 4],
        "после ответа «обложки нет» должен показываться логотип, а не старая обложка"
    );
}

/// Если кадр успел отрисоваться после смены текущего трека, но до вызова
/// `request_cover`, обложка всё равно не мигает логотипом.
#[test]
fn track_change_before_request_cover_does_not_flash_logo() {
    let red = [220, 20, 20, 255];
    let first_path = Path::new("/music/first.mp3");
    let second_path = Path::new("/music/second.mp3");

    let reader = GatedCoverReader::new();
    reader.set_cover(first_path, Some(solid_cover(red)));

    let mut initial = AppState::default();
    let first = initial.playlist.push(first_path);
    let second = initial.playlist.push(second_path);
    initial.playlist.set_current(first);

    let ctx = context();
    let mut store = TextureStore::default();
    let state: SharedState = Arc::new(Mutex::new(initial));
    let audio = Arc::new(Mutex::new(AudioClient::new_null()));
    let library = Arc::new(Mutex::new(
        LibraryClient::with_reader(reader).expect("io-пул собрался"),
    ));

    {
        let mut s = state.lock().expect("замок состояния не отравлен");
        let mut l = library.lock().expect("замок библиотеки не отравлен");
        pump_library(&ctx, &mut s, &mut l);
    }
    pump_until_applied(&ctx, &state, &library);
    let first_frame = render_cover_image(&ctx, &mut store, &state, &audio, &library);
    assert_eq!(first_frame.size, [4, 4]);

    // Трек сменился, а `request_cover` ещё не вызывали: логотип не должен мигнуть.
    state
        .lock()
        .expect("замок состояния не отравлен")
        .playlist
        .set_current(second);
    let before_request = render_cover_image(&ctx, &mut store, &state, &audio, &library);
    assert_eq!(
        before_request.pixels[0].to_srgba_unmultiplied(),
        red,
        "до вызова request_cover должна держаться прежняя обложка, а не логотип"
    );
}
