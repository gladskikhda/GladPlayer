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
    assert_eq!(player::HEIGHT, 250.0, "высота проигрывателя");
}

#[test]
fn now_playing_matches_spec() {
    assert_eq!(player::TRACK_TITLE_X, 104.0, "x названия трека");
    assert_eq!(player::TRACK_TITLE_Y, 50.0, "центр названия трека");
    assert_eq!(player::TRACK_TITLE_MAX_W, 268.0, "ширина названия трека");
    assert_eq!(player::ARTIST_X, 104.0, "x исполнителя");
    assert_eq!(player::ARTIST_Y, 72.0, "центр исполнителя");
    assert_eq!(player::ALBUM_X, 104.0, "x альбома");
    assert_eq!(player::ALBUM_Y, 94.0, "центр альбома");
    assert_eq!(player::PARAMS_X, 104.0, "x параметров");
    assert_eq!(player::PARAMS_Y, 116.0, "центр параметров");
}

#[test]
fn cover_and_panel_buttons_match_spec() {
    assert_eq!(player::COVER_LEFT, 12.0, "левая граница обложки");
    assert_eq!(player::COVER_TOP, 42.0, "верхняя граница обложки");
    assert_eq!(player::COVER_SIZE, 80.0, "сторона обложки");
    assert_eq!(player::PANEL_BUTTON_X, 396.0, "x кнопок панелей");
    assert_eq!(player::EQ_BUTTON_Y, 54.0, "центр кнопки эквалайзера");
    assert_eq!(player::PLAYLIST_BUTTON_Y, 82.0, "центр кнопки плейлиста");
    assert_eq!(
        player::HELP_BUTTON_Y,
        110.0,
        "центр кнопки справки и настроек"
    );
    assert_eq!(
        player::PLAYLIST_BUTTON_Y - player::EQ_BUTTON_Y,
        player::HELP_BUTTON_Y - player::PLAYLIST_BUTTON_Y,
        "равный шаг кнопок правого столбца"
    );
    assert_eq!(
        player::PLAYLIST_BUTTON_Y,
        player::COVER_TOP + player::COVER_SIZE / 2.0,
        "средняя кнопка на оси обложки"
    );
}

/// Обложка P-16 совпадает с блоком метаданных P-17…P-20 по верхней и нижней
/// границе: шаг строк 22 px, название 16 px, параметры 12 px
/// (`docs/02-ui-spec.md`, §2, M5-R2).
#[test]
fn cover_matches_metadata_block_height() {
    let block_top = player::TRACK_TITLE_Y - theme::TypeScale::subheading() / 2.0;
    let block_bottom = player::PARAMS_Y + theme::TypeScale::footnote() / 2.0;
    assert_eq!(block_top, player::COVER_TOP, "верх обложки = верх блока");
    assert_eq!(
        block_bottom,
        player::COVER_TOP + player::COVER_SIZE,
        "низ обложки = низ блока"
    );
}

#[test]
fn spectrum_matches_spec() {
    assert_eq!(player::SPECTRUM_LEFT, 12.0, "левая граница спектра");
    assert_eq!(player::SPECTRUM_RIGHT, 408.0, "правая граница спектра");
    assert_eq!(player::SPECTRUM_TOP, 135.0, "верхняя граница спектра");
    assert_eq!(player::SPECTRUM_BOTTOM, 161.0, "нижняя граница спектра");
    assert_eq!(player::SPECTRUM_BARS, 48, "число столбиков спектра");
    assert_eq!(player::SPECTRUM_BAR_RADIUS, 1, "радиус столбика спектра");
}

#[test]
fn seek_and_times_match_spec() {
    assert_eq!(player::SEEK_LEFT, 12.0, "левая граница seek");
    assert_eq!(player::SEEK_RIGHT, 408.0, "правая граница seek");
    assert_eq!(player::SEEK_Y, 173.0, "центр seek");
    assert_eq!(player::TIME_X, 12.0, "x времени проигрывания");
    assert_eq!(player::TIME_Y, 185.0, "центр времени проигрывания");
    assert_eq!(player::DURATION_X, 408.0, "x длительности");
    assert_eq!(player::DURATION_Y, 185.0, "центр длительности");
}

#[test]
fn transport_matches_spec() {
    assert_eq!(player::SHUFFLE_X, 21.0, "центр shuffle");
    assert_eq!(player::REPEAT_X, 49.0, "центр repeat");
    assert_eq!(player::PREV_X, 154.0, "центр prev");
    assert_eq!(player::PLAY_X, 194.0, "центр play");
    assert_eq!(player::STOP_X, 236.0, "центр stop");
    assert_eq!(player::NEXT_X, 266.0, "центр next");
    assert_eq!(player::VOLUME_X, 320.0, "центр громкости");
    assert_eq!(player::VOLUME_TRACK_LEFT, 336.0, "левая граница громкости");
    assert_eq!(
        player::VOLUME_TRACK_RIGHT,
        408.0,
        "правая граница громкости"
    );
    assert_eq!(player::TRANSPORT_Y, 217.0, "линия транспорта");
    assert_eq!(player::PLAY_RADIUS, 20.0, "радиус кнопки play");
    assert_eq!(player::TRANSPORT_SMALL_ICON, 18.0, "иконки shuffle/repeat");
    assert_eq!(player::TRANSPORT_ICON, 24.0, "иконки остального транспорта");
}

/// Симметрия строки транспорта:
/// - левый отступ `shuffle` равен правому отступу регулятора громкости (`12 px`);
/// - визуальные зазоры между `prev`, `play`, `stop` и `next` одинаковы (`12 px`);
/// - весь модуль из четырёх кнопок отцентрирован по оси окна (`x 210`);
/// - хит-зоны кнопок не перекрываются (`docs/02-ui-spec.md`, §2, P-8…P-15).
#[test]
fn transport_block_is_centered_with_even_gaps_and_symmetric_margins() {
    let axis = player::WIDTH / 2.0;
    assert_eq!(axis, 210.0, "ось окна");

    // Внешние отступы слева (shuffle) и справа (дорожка громкости) равны.
    let left_margin = player::SHUFFLE_X - player::TRANSPORT_SMALL_ICON / 2.0;
    let right_margin = player::WIDTH - player::VOLUME_TRACK_RIGHT;
    assert_eq!(left_margin, 12.0, "отступ shuffle от левого края");
    assert_eq!(
        left_margin, right_margin,
        "отступы shuffle и громкости от краёв окна симметричны"
    );
    assert_eq!(
        player::REPEAT_X - player::SHUFFLE_X,
        28.0,
        "шаг пары shuffle/repeat"
    );

    // Визуальные полуширины глифов (сетка 24×24, штрих 2 px) и круга play.
    let prev_half = 8.0;
    let play_half = player::PLAY_RADIUS;
    let stop_half = 10.0;
    let next_half = 8.0;

    let gap_prev_play = (player::PLAY_X - play_half) - (player::PREV_X + prev_half);
    let gap_play_stop = (player::STOP_X - stop_half) - (player::PLAY_X + play_half);
    let gap_stop_next = (player::NEXT_X - next_half) - (player::STOP_X + stop_half);
    assert_eq!(gap_play_stop, 12.0, "опорный зазор play..stop");
    assert_eq!(
        gap_prev_play, gap_play_stop,
        "зазор prev..play = play..stop"
    );
    assert_eq!(
        gap_stop_next, gap_play_stop,
        "зазор stop..next = play..stop"
    );

    // Весь модуль `prev..next` стоит по центру окна.
    let module_left = player::PREV_X - prev_half;
    let module_right = player::NEXT_X + next_half;
    let module_center = (module_left + module_right) / 2.0;
    assert_eq!(module_center, axis, "модуль транспорта по центру окна");

    // Хит-зоны кнопок строки транспорта не пересекаются.
    let hitboxes = [
        (player::SHUFFLE_X, player::TRANSPORT_ICON / 2.0),
        (player::REPEAT_X, player::TRANSPORT_ICON / 2.0),
        (player::PREV_X, player::TRANSPORT_ICON / 2.0),
        (player::PLAY_X, player::PLAY_RADIUS),
        (player::STOP_X, player::TRANSPORT_ICON / 2.0),
        (player::NEXT_X, player::TRANSPORT_ICON / 2.0),
        (player::VOLUME_X, player::TRANSPORT_ICON / 2.0),
    ];
    for pair in hitboxes.windows(2) {
        let left_end = pair[0].0 + pair[0].1;
        let right_start = pair[1].0 - pair[1].1;
        assert!(
            left_end < right_start,
            "хит-зоны пересекаются: {left_end} >= {right_start}"
        );
    }
}

/// Данные окна проигрывателя для отрисовки.
fn view() -> player::PlayerView<'static> {
    player::PlayerView {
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

/// Отрисовать окно проигрывателя: прямоугольник окна и нарисованные фигуры.
///
/// Окно рисуется в харнессе размером ровно в проигрыватель (420×250), поэтому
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

/// Круги, залитые заданным цветом токена палитры: центр и радиус.
fn circles_filled(shapes: &[egui::Shape], fill: egui::Color32) -> Vec<(egui::Pos2, f32)> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Circle(circle) if circle.fill == fill => {
                Some((circle.center, circle.radius))
            }
            _ => None,
        })
        .collect()
}

/// Подложки у полосы спектра нет (M5-R5): столбики стоят прямо на `surface`,
/// поэтому `surfaceSunken`-прямоугольника шириной в полосу быть не должно.
#[test]
fn spectrum_has_no_backing() {
    let (_window, shapes) = draw_player();
    let fill = theme::to_color32(theme::DARK.surface_sunken);
    let width = player::SPECTRUM_RIGHT - player::SPECTRUM_LEFT;
    let backing = rects_filled(&shapes, fill)
        .into_iter()
        .any(|rect| (rect.width() - width).abs() < 0.01);
    assert!(!backing, "у полосы спектра осталась подложка");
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

/// В режиме повтора одного трека «1» стоит в центре кнопки (P-9).
#[test]
fn repeat_one_digit_is_centered_in_the_button() {
    let mut view = view();
    view.repeat = gladplayer_library::RepeatMode::RepeatOne;
    let (window, shapes) = draw_player_with(view);
    let (digit, font_size) = shapes
        .iter()
        .find_map(|shape| match shape {
            egui::Shape::Text(text) if text.galley.text() == "1" => Some((
                text.galley.mesh_bounds.translate(text.pos.to_vec2()),
                text.galley.job.sections[0].format.font_id.size,
            )),
            _ => None,
        })
        .expect("цифра повтора не найдена");
    assert!(
        font_size < theme::TypeScale::caption(),
        "цифра «1» должна быть уменьшена ({font_size}), чтобы не касаться иконки"
    );
    let center = digit.center();
    let expected_x = window.min.x + player::REPEAT_X;
    let expected_y = window.min.y + player::TRANSPORT_Y;
    assert!(
        (center.x - expected_x).abs() <= 0.5,
        "центр «1» по x: {} вместо {expected_x}",
        center.x
    );
    assert!(
        (center.y - expected_y).abs() <= 0.5,
        "центр «1» по y: {} вместо {expected_y}",
        center.y
    );
}

/// Точка активного состояния стоит под глифом повтора в обоих режимах —
/// как у shuffle (P-9, M5-R6); в выключенном состоянии точки нет.
#[test]
fn active_repeat_shows_the_status_dot() {
    let dot_fill = theme::to_color32(theme::DARK.accent);
    for repeat in [
        gladplayer_library::RepeatMode::RepeatAll,
        gladplayer_library::RepeatMode::RepeatOne,
    ] {
        let mut view = view();
        view.repeat = repeat;
        let (window, shapes) = draw_player_with(view);
        let expected = egui::Pos2::new(
            window.min.x + player::REPEAT_X,
            window.min.y + player::TRANSPORT_Y + player::ACTIVE_DOT_Y,
        );
        let dot = circles_filled(&shapes, dot_fill)
            .into_iter()
            .find(|(center, radius)| {
                (*center - expected).length() < 0.5
                    && (*radius - player::ACTIVE_DOT_SIZE / 2.0).abs() < 0.01
            });
        assert!(
            dot.is_some(),
            "точка под глифом повтора не найдена: {repeat:?}"
        );
    }

    let mut view = view();
    view.repeat = gladplayer_library::RepeatMode::Sequential;
    let (window, shapes) = draw_player_with(view);
    let expected = egui::Pos2::new(
        window.min.x + player::REPEAT_X,
        window.min.y + player::TRANSPORT_Y + player::ACTIVE_DOT_Y,
    );
    let dot = circles_filled(&shapes, dot_fill)
        .into_iter()
        .any(|(center, radius)| {
            (center - expected).length() < 0.5
                && (radius - player::ACTIVE_DOT_SIZE / 2.0).abs() < 0.01
        });
    assert!(!dot, "у выключенного повтора не должно быть точки");
}

/// Обложка (или логотип) занимает квадрат в левой части шапки.
#[test]
fn cover_is_at_spec_position() {
    let (window, shapes) = draw_player();
    let fill = theme::to_color32(theme::DARK.surface_sunken);
    let cover = rects_filled(&shapes, fill)
        .into_iter()
        .find(|rect| {
            (rect.width() - player::COVER_SIZE).abs() < 0.01
                && (rect.height() - player::COVER_SIZE).abs() < 0.01
        })
        .expect("подложка обложки не найдена");
    assert!(
        (cover.left() - window.min.x - player::COVER_LEFT).abs() < 0.01,
        "левая граница обложки"
    );
    assert!(
        (cover.top() - window.min.y - player::COVER_TOP).abs() < 0.01,
        "верхняя граница обложки"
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
            (bar.height() - player::SPECTRUM_BAR_MIN).abs() < 0.01,
            "высота столбика {}",
            bar.height()
        );
        assert!(
            bar.top() >= top && bar.bottom() <= bottom,
            "столбик вне полосы спектра"
        );
    }
}
