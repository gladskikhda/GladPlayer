//! Геометрия проигрывателя совпадает со спецификацией
//! (docs/02-ui-spec.md, §2). Расхождение — дефект макета.
//!
//! Первая группа тестов сверяет константы раскладки с таблицей координат
//! P-1…P-15. Вторая группа проверяет, что содержимое действительно нарисовано
//! в этих координатах: сдвиг всего содержимого относительно окна константы
//! не показывают — они остаются верными, а картинка уезжает на титульную
//! полосу.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui_kittest::Harness;
use gladplayer_ui::theme;
use gladplayer_ui::widgets::player;

#[test]
fn window_size_matches_spec() {
    assert_eq!(player::WIDTH, 420.0, "ширина проигрывателя");
    assert_eq!(player::HEIGHT, 170.0, "высота проигрывателя");
}

#[test]
fn now_playing_matches_spec() {
    assert_eq!(player::TRACK_TITLE_X, 12.0, "x названия трека");
    assert_eq!(player::TRACK_TITLE_Y, 44.0, "центр названия трека");
    assert_eq!(player::TRACK_TITLE_MAX_W, 268.0, "ширина названия трека");
    assert_eq!(player::SUBTITLE_X, 12.0, "x подзаголовка");
    assert_eq!(player::SUBTITLE_Y, 63.0, "центр подзаголовка");
}

#[test]
fn codec_badge_matches_spec() {
    assert_eq!(player::CODEC_LEFT, 292.0, "левая граница бейджа");
    assert_eq!(player::CODEC_RIGHT, 408.0, "правая граница бейджа");
    assert_eq!(player::CODEC_TOP, 36.0, "верхняя граница бейджа");
    assert_eq!(player::CODEC_BOTTOM, 54.0, "нижняя граница бейджа");
}

#[test]
fn spectrum_matches_spec() {
    assert_eq!(player::SPECTRUM_LEFT, 12.0, "левая граница спектра");
    assert_eq!(player::SPECTRUM_RIGHT, 408.0, "правая граница спектра");
    assert_eq!(player::SPECTRUM_TOP, 76.0, "верхняя граница спектра");
    assert_eq!(player::SPECTRUM_BOTTOM, 102.0, "нижняя граница спектра");
    assert_eq!(player::SPECTRUM_BARS, 48, "число столбиков спектра");
    assert_eq!(player::SPECTRUM_BAR_RADIUS, 1, "радиус столбика спектра");
}

#[test]
fn seek_and_times_match_spec() {
    assert_eq!(player::SEEK_LEFT, 12.0, "левая граница seek");
    assert_eq!(player::SEEK_RIGHT, 408.0, "правая граница seek");
    assert_eq!(player::SEEK_Y, 114.0, "центр seek");
    assert_eq!(player::TIME_X, 12.0, "x времени проигрывания");
    assert_eq!(player::TIME_Y, 126.0, "центр времени проигрывания");
    assert_eq!(player::DURATION_X, 408.0, "x длительности");
    assert_eq!(player::DURATION_Y, 126.0, "центр длительности");
}

#[test]
fn transport_matches_spec() {
    assert_eq!(player::SHUFFLE_X, 114.0, "центр shuffle");
    assert_eq!(player::REPEAT_X, 146.0, "центр repeat");
    assert_eq!(player::PREV_X, 178.0, "центр prev");
    assert_eq!(player::PLAY_X, 210.0, "центр play");
    assert_eq!(player::STOP_X, 242.0, "центр stop");
    assert_eq!(player::NEXT_X, 274.0, "центр next");
    assert_eq!(player::VOLUME_X, 320.0, "центр громкости");
    assert_eq!(player::VOLUME_TRACK_LEFT, 336.0, "левая граница громкости");
    assert_eq!(
        player::VOLUME_TRACK_RIGHT,
        408.0,
        "правая граница громкости"
    );
    assert_eq!(player::TRANSPORT_Y, 148.0, "линия транспорта");
    assert_eq!(player::PLAY_RADIUS, 14.0, "радиус кнопки play");
}

/// Транспорт: круг play/pause — на оси окна, блок кнопок — влево.
///
/// Блок из шести кнопок с шагом 32 px. Самая заметная кнопка — круг
/// play/pause — стоит на оси окна (`x 210`), поэтому пять остальных смещены
/// влево: блок занимает `x 114 … 274`, его середина — `x 194`. Громкость
/// прижата вправо (`docs/02-ui-spec.md`, §2, P-8…P-15).
#[test]
fn the_play_button_sits_on_the_window_axis() {
    let axis = player::WIDTH / 2.0;
    assert_eq!(axis, 210.0, "ось окна");
    assert_eq!(player::PLAY_X, axis, "круг play на оси окна");
    // Шаг между кнопками блока — одинаковый.
    let centers = [
        player::SHUFFLE_X,
        player::REPEAT_X,
        player::PREV_X,
        player::PLAY_X,
        player::STOP_X,
        player::NEXT_X,
    ];
    for pair in centers.windows(2) {
        assert_eq!(pair[1] - pair[0], 32.0, "шаг между кнопками транспорта");
    }
    // Блок смещён влево: его середина — на 16 px левее оси окна.
    let block_center = (player::SHUFFLE_X + player::NEXT_X) / 2.0;
    assert_eq!(block_center, 194.0, "середина блока транспорта");
    assert!(block_center < axis, "блок смещён влево от оси окна");
    // Громкость — за блоком, у правого края окна.
    let volume = player::VOLUME_X;
    assert!(volume > player::NEXT_X, "громкость за блоком");
    assert_eq!(player::VOLUME_TRACK_RIGHT, player::WIDTH - 12.0);
}

/// Данные окна проигрывателя для отрисовки.
fn view() -> player::PlayerView<'static> {
    player::PlayerView {
        title: "Название трека",
        subtitle: "Исполнитель — Альбом",
        codec: "FLAC 44.1 · 2ch",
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
    }
}

/// Отрисовать окно проигрывателя: прямоугольник окна и нарисованные фигуры.
///
/// Окно рисуется в харнессе размером ровно в проигрыватель (420×170), поэтому
/// `ui.max_rect()` — это и есть окно, а координаты фигур считаются от его
/// верхнего левого угла.
fn draw_player() -> (egui::Rect, Vec<egui::Shape>) {
    draw_player_with(view())
}

/// Отрисовать проигрыватель с переданными данными.
fn draw_player_with(view: player::PlayerView<'static>) -> (egui::Rect, Vec<egui::Shape>) {
    let window: Arc<Mutex<Option<egui::Rect>>> = Arc::new(Mutex::new(None));
    let sink = Arc::clone(&window);
    let mut frame = 0_u32;
    let mut harness = Harness::builder()
        .with_size(egui::Vec2::new(player::WIDTH, player::HEIGHT))
        .build(move |ctx| {
            frame += 1;
            if frame == 1 {
                // egui применяет новую таблицу шрифтов со следующего кадра,
                // поэтому в первом кадре только регистрируем семейство
                // `system-bold` (на непривязанном семействе egui паникует)
                // и ничего не рисуем.
                let mut definitions = egui::FontDefinitions::default();
                definitions.families.insert(
                    egui::FontFamily::Name(theme::BOLD_FAMILY.into()),
                    vec!["Ubuntu-Light".to_owned()],
                );
                ctx.set_fonts(definitions);
                return;
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    *sink.lock().expect("замок не отравлен") = Some(ui.max_rect());
                    player::draw(ui, &theme::DARK, &view);
                });
        });
    harness.run();
    let rect = window
        .lock()
        .expect("замок не отравлен")
        .expect("окно проигрывателя отрисовано");
    let shapes = harness
        .output()
        .shapes
        .iter()
        .map(|clipped| clipped.shape.clone())
        .collect();
    (rect, shapes)
}

/// Прямоугольники, залитые заданным цветом токена палитры.
fn rects_filled(shapes: &[egui::Shape], fill: egui::Color32) -> Vec<egui::Rect> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
            _ => None,
        })
        .collect()
}

/// C22: фон полосы спектра должен лежать в координатах окна (`y 76…102`).
///
/// Константы раскладки такой сдвиг не показывают: они остаются верными,
/// а содержимое уезжает на 29 px выше — на титульную полосу.
#[test]
fn spectrum_background_is_at_spec_position() {
    let (window, shapes) = draw_player();
    let fill = theme::to_color32(theme::DARK.surface_sunken);
    let width = player::SPECTRUM_RIGHT - player::SPECTRUM_LEFT;
    let background = rects_filled(&shapes, fill)
        .into_iter()
        .find(|rect| (rect.width() - width).abs() < 0.01)
        .expect("фон полосы спектра не найден");

    let top = background.top() - window.min.y;
    let bottom = background.bottom() - window.min.y;
    let left = background.left() - window.min.x;
    let right = background.right() - window.min.x;
    assert!(
        (top - player::SPECTRUM_TOP).abs() < 0.01,
        "верх фона полосы спектра: ожидалось {}, получено {top}",
        player::SPECTRUM_TOP
    );
    assert!(
        (bottom - player::SPECTRUM_BOTTOM).abs() < 0.01,
        "низ фона полосы спектра: ожидалось {}, получено {bottom}",
        player::SPECTRUM_BOTTOM
    );
    assert!(
        (left - player::SPECTRUM_LEFT).abs() < 0.01,
        "левая граница фона полосы спектра: ожидалось {}, получено {left}",
        player::SPECTRUM_LEFT
    );
    assert!(
        (right - player::SPECTRUM_RIGHT).abs() < 0.01,
        "правая граница фона полосы спектра: ожидалось {}, получено {right}",
        player::SPECTRUM_RIGHT
    );
}

/// C22: дорожка seek должна лежать в координатах окна (центр `y 114`).
///
/// Второй элемент той же проверки: сдвиг содержимого видно и по дорожке
/// seek, у которой есть собственная заливка (`divider`).
#[test]
fn seek_track_is_at_spec_position() {
    let (window, shapes) = draw_player();
    let fill = theme::to_color32(theme::DARK.divider);
    let width = player::SEEK_RIGHT - player::SEEK_LEFT;
    let track = rects_filled(&shapes, fill)
        .into_iter()
        .find(|rect| (rect.width() - width).abs() < 0.01)
        .expect("дорожка seek не найдена");

    let center = track.center().y - window.min.y;
    let left = track.left() - window.min.x;
    let right = track.right() - window.min.x;
    assert!(
        (center - player::SEEK_Y).abs() < 0.01,
        "центр дорожки seek: ожидалось {}, получено {center}",
        player::SEEK_Y
    );
    assert!(
        (left - player::SEEK_LEFT).abs() < 0.01,
        "левая граница дорожки seek: ожидалось {}, получено {left}",
        player::SEEK_LEFT
    );
    assert!(
        (right - player::SEEK_RIGHT).abs() < 0.01,
        "правая граница дорожки seek: ожидалось {}, получено {right}",
        player::SEEK_RIGHT
    );
}

/// C22: дорожка громкости должна лежать на линии транспорта (центр `y 148`).
///
/// Третий элемент проверки фактических координат: дорожка громкости (P-15)
/// — заливка `divider`, ширина 88 px. В кадре заливок `divider` две — seek
/// (396 px) и громкость (88 px), поэтому фильтр по ширине обязателен.
#[test]
fn volume_track_is_at_spec_position() {
    let (window, shapes) = draw_player();
    let fill = theme::to_color32(theme::DARK.divider);
    let width = player::VOLUME_TRACK_RIGHT - player::VOLUME_TRACK_LEFT;
    let track = rects_filled(&shapes, fill)
        .into_iter()
        .find(|rect| (rect.width() - width).abs() < 0.01)
        .expect("дорожка громкости не найдена");

    let center = track.center().y - window.min.y;
    let left = track.left() - window.min.x;
    let right = track.right() - window.min.x;
    assert!(
        (center - player::TRANSPORT_Y).abs() < 0.01,
        "центр дорожки громкости: ожидалось {}, получено {center}",
        player::TRANSPORT_Y
    );
    assert!(
        (left - player::VOLUME_TRACK_LEFT).abs() < 0.01,
        "левая граница дорожки громкости: ожидалось {}, получено {left}",
        player::VOLUME_TRACK_LEFT
    );
    assert!(
        (right - player::VOLUME_TRACK_RIGHT).abs() < 0.01,
        "правая граница дорожки громкости: ожидалось {}, получено {right}",
        player::VOLUME_TRACK_RIGHT
    );
}

/// P-4/D8: при энергосбережении столбики статичны — высота 3 и цвет
/// `text_muted`, значения спектра не используются.
#[test]
fn energy_saving_draws_static_muted_bars() {
    let mut view = view();
    view.energy_saving = true;
    view.spectrum = [1.0; player::SPECTRUM_BARS];
    let (window, shapes) = draw_player_with(view);
    let muted = theme::to_color32(theme::DARK.text_muted);
    let bars: Vec<_> = rects_filled(&shapes, muted)
        .into_iter()
        .filter(|rect| (rect.width() - player::SPECTRUM_BAR_W).abs() < 0.01)
        .collect();
    assert_eq!(bars.len(), player::SPECTRUM_BARS, "по столбику на бин");
    let top = window.min.y + player::SPECTRUM_TOP;
    let bottom = window.min.y + player::SPECTRUM_BOTTOM;
    for bar in bars {
        assert!(
            (bar.height() - player::SPECTRUM_BASELINE).abs() < 0.01,
            "высота столбика {}",
            bar.height()
        );
        assert!(
            bar.top() >= top && bar.bottom() <= bottom,
            "столбик вне полосы спектра"
        );
    }
}
