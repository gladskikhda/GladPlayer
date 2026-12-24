//! Окно проигрывателя: 420×280, статичная раскладка (docs/02-ui-spec.md, §2).
//!
//! Логики нет: виджет рисует переданные данные. Состояния (`empty`, `playing`,
//! `loading`, `error`) — это разные наборы данных, которые подставляет
//! вызывающий (INV-5).

use std::time::Duration;

use egui::{Align2, CornerRadius, Pos2, Rect, Vec2};
use gladplayer_library::RepeatMode;
use gladplayer_library::tags::CoverImage;

use crate::i18n;
use crate::theme::{self, Palette, TypeScale, body_font, bold_font, mono_font};
use crate::widgets::icons::{self, Icon};
use crate::widgets::slider::{self, Slider};
use crate::widgets::text::draw_truncated;

/// Ширина окна, px.
pub const WIDTH: f32 = theme::size::PLAYER_W;
/// Высота окна, px.
pub const HEIGHT: f32 = theme::size::PLAYER_H;

/// Обложка: левая граница.
pub const COVER_LEFT: f32 = 12.0;
/// Обложка: верхняя граница.
pub const COVER_TOP: f32 = 42.0;
/// Сторона обложки, px.
///
/// Обложка совпадает с блоком метаданных P-17…P-20 по верхней и нижней
/// границе (`y 42..122`, шаг строк 22 px) — M5-R2.
pub const COVER_SIZE: f32 = 80.0;
/// Название трека: x.
///
/// Отступ от правого края обложки — `spacingMedium` 12 px
/// (`12 + 80 + 12 = 104`).
pub const TRACK_TITLE_X: f32 = 104.0;
/// Название трека: центр по вертикали.
pub const TRACK_TITLE_Y: f32 = 50.0;
/// Название трека и метаданные: предельная ширина.
pub const TRACK_TITLE_MAX_W: f32 = 268.0;
/// Исполнитель: x.
pub const ARTIST_X: f32 = TRACK_TITLE_X;
/// Исполнитель: центр по вертикали.
pub const ARTIST_Y: f32 = 72.0;
/// Альбом: x.
pub const ALBUM_X: f32 = TRACK_TITLE_X;
/// Альбом: центр по вертикали.
pub const ALBUM_Y: f32 = 94.0;
/// Параметры файла: x.
pub const PARAMS_X: f32 = TRACK_TITLE_X;
/// Параметры файла: центр по вертикали.
pub const PARAMS_Y: f32 = 116.0;
/// Кнопки панелей (эквалайзер, плейлист, справка и настройки): центр по горизонтали.
pub const PANEL_BUTTON_X: f32 = 396.0;
/// Кнопка эквалайзера: центр по вертикали.
pub const EQ_BUTTON_Y: f32 = 54.0;
/// Кнопка плейлиста: центр по вертикали (на оси обложки `y 42..122`).
pub const PLAYLIST_BUTTON_Y: f32 = 82.0;
/// Кнопка «Справка и настройки»: центр по вертикали.
pub const HELP_BUTTON_Y: f32 = 110.0;
/// Полоса спектра: левая граница.
pub const SPECTRUM_LEFT: f32 = 12.0;
/// Полоса спектра: правая граница.
pub const SPECTRUM_RIGHT: f32 = 408.0;
/// Полоса спектра: верхняя граница.
///
/// Зазор от блока метаданных (низ обложки `y 122`) — 13 px, как зазор
/// титульной полосы от шапки: симметрия сверху и снизу (M5-R7; вертикаль
/// без пустот — M5-R4).
pub const SPECTRUM_TOP: f32 = 135.0;
/// Полоса спектра: нижняя граница.
pub const SPECTRUM_BOTTOM: f32 = 161.0;
/// Число столбиков спектра.
pub const SPECTRUM_BARS: usize = 48;
/// Ширина столбика спектра.
pub const SPECTRUM_BAR_W: f32 = 4.0;
/// Базовая высота столбика, px.
///
/// Минимум обычных столбиков и высота статичных столбиков энергосбережения
/// (P-4: «48 столбиков высотой 3»); без подложки столбики стоят на нижней
/// границе полосы (M5-R5).
pub const SPECTRUM_BAR_MIN: f32 = 3.0;
/// Максимальная высота столбика, px.
pub const SPECTRUM_MAX_H: f32 = 15.0;
/// Радиус столбика спектра, px.
pub const SPECTRUM_BAR_RADIUS: u8 = theme::radius::TINY as u8;
/// Seek: левая граница.
pub const SEEK_LEFT: f32 = 12.0;
/// Seek: правая граница.
pub const SEEK_RIGHT: f32 = 408.0;
/// Seek: центр по вертикали.
pub const SEEK_Y: f32 = 173.0;
/// Время проигрывания: x.
pub const TIME_X: f32 = 12.0;
/// Время проигрывания: центр по вертикали.
pub const TIME_Y: f32 = 185.0;
/// Длительность: x по правому краю.
pub const DURATION_X: f32 = 408.0;
/// Длительность: центр по вертикали.
pub const DURATION_Y: f32 = 185.0;
/// Shuffle: центр по горизонтали.
///
/// Режимы воспроизведения (`shuffle`, `repeat`) вынесены к левому краю окна:
/// левый край 18-пиксельной иконки `shuffle` (`21 - 9 = 12`) симметричен
/// правому краю дорожки громкости (`420 - 408 = 12`), шаг пары — 28 px
/// (`docs/02-ui-spec.md`, §2, P-8…P-15).
pub const SHUFFLE_X: f32 = 21.0;
/// Repeat: центр по горизонтали.
pub const REPEAT_X: f32 = 49.0;
/// Prev: центр по горизонтали.
///
/// Модуль транспорта (`prev`, `play`, `stop`, `next`) стоит по центру окна
/// (`x 146..274`, ось `x 210`) с одинаковым визуальным зазором 12 px между
/// краями всех соседних кнопок (круг `play` r 20, квадрат `stop` полушириной
/// 10, у `prev`/`next` полуширина глифа 8).
pub const PREV_X: f32 = 154.0;
/// Play: центр по горизонтали.
pub const PLAY_X: f32 = 194.0;
/// Stop: центр по горизонтали.
pub const STOP_X: f32 = 236.0;
/// Next: центр по горизонтали.
pub const NEXT_X: f32 = 266.0;
/// Громкость: центр по горизонтали.
pub const VOLUME_X: f32 = 320.0;
/// Дорожка громкости: левая граница.
pub const VOLUME_TRACK_LEFT: f32 = 336.0;
/// Дорожка громкости: правая граница.
pub const VOLUME_TRACK_RIGHT: f32 = 408.0;
/// Линия транспорта: центр по вертикали.
pub const TRANSPORT_Y: f32 = 217.0;
/// Радиус кнопки play.
pub const PLAY_RADIUS: f32 = 20.0;
/// Размер иконок shuffle и repeat.
pub const TRANSPORT_SMALL_ICON: f32 = theme::icon::LARGE;
/// Размер иконок остального транспорта.
pub const TRANSPORT_ICON: f32 = theme::icon::INDICATOR;
/// Диаметр точки активного состояния, px (P-8, P-9: shuffle и repeat).
pub const ACTIVE_DOT_SIZE: f32 = 2.0;
/// Смещение точки активного состояния вниз от центра иконки, px.
pub const ACTIVE_DOT_Y: f32 = 10.0;
/// Доля `caption` для цифры «1» внутри кнопки повтора одного трека (P-9):
/// оставляет зазор от верхней и нижней стрелок глифа.
const REPEAT_ONE_SCALE: f32 = 0.6;

/// Сторона логотипа-заглушки, px: соответствует `packaging/assets/icon.rgba`.
const LOGO_SIZE: usize = 64;
/// Логотип плеера для заглушки обложки.
const LOGO_RGBA: &[u8] = include_bytes!("../../../packaging/assets/icon.rgba");

/// Обложка текущего трека с ключом кэша текстуры.
#[derive(Clone, Copy, Debug)]
pub struct CoverArt<'a> {
    /// Ключ трека: по нему текстура переиспользуется между кадрами.
    pub key: u64,
    /// Декодированное изображение.
    pub image: &'a CoverImage,
}

/// Данные окна проигрывателя.
#[derive(Clone, Debug)]
pub struct PlayerView<'a> {
    /// Название трека.
    pub title: &'a str,
    /// Исполнитель.
    pub artist: &'a str,
    /// Альбом (или статус на месте альбома).
    pub album: &'a str,
    /// Параметры файла, например `MP3, 44.1 кГц, 320 кбит/с, Стерео`.
    pub params: &'a str,
    /// Обложка текущего трека; `None` — логотип плеера.
    pub cover: Option<CoverArt<'a>>,
    /// Текущая позиция.
    pub position: Duration,
    /// Длительность трека.
    pub duration: Duration,
    /// Идёт ли воспроизведение.
    pub playing: bool,
    /// Открывается ли файл.
    pub loading: bool,
    /// Громкость: 0.0..=1.0.
    pub volume: f32,
    /// Выключен ли звук.
    ///
    /// Громкость при этом сохраняется: снятие mute возвращает её
    /// (`docs/02-ui-spec.md`, §2, P-15).
    pub muted: bool,
    /// Спектр: `SPECTRUM_BARS` значений, 0.0..=1.0.
    pub spectrum: [f32; SPECTRUM_BARS],
    /// Режим энергосбережения: полоса рисует статичные столбики (P-4, D8).
    pub energy_saving: bool,
    /// Включено ли перемешивание (P-8).
    pub shuffle: bool,
    /// Режим повтора (P-9).
    pub repeat: RepeatMode,
    /// Открыто ли окно эквалайзера.
    pub eq_open: bool,
    /// Открыто ли окно плейлиста.
    pub playlist_open: bool,
    /// Открыто ли окно «Справка и настройки».
    pub about_open: bool,
}

/// Нарисовать окно проигрывателя.
pub fn draw(ui: &egui::Ui, palette: &Palette, view: &PlayerView) {
    // Содержимое рисуется ниже титульной полосы: начало области содержимого —
    // `окно.min.y + 29`, а координаты таблицы переводятся как
    // `y_содержимого = y_окна − 29`. Если взять начало координат от верха
    // окна, весь контент уедет на 29 px на титульную полосу.
    let window = ui.max_rect();
    let origin = Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H);
    draw_cover(ui, palette, view, origin);
    draw_metadata(ui, palette, view, origin);
    draw_panel_buttons(ui, palette, view, origin);
    draw_spectrum(ui, palette, view, origin);
    draw_seek(ui, palette, view, origin);
    draw_times(ui, palette, view, origin);
    draw_transport(ui, palette, view, origin);
}

/// Обложка или логотип плеера.
fn draw_cover(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let rect = Rect::from_min_size(
        origin + Vec2::new(COVER_LEFT, COVER_TOP - theme::TITLE_BAR_H),
        Vec2::splat(COVER_SIZE),
    );
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(theme::radius::CONTROL as u8),
        theme::to_color32(palette.surface_sunken),
    );
    let valid_cover = view.cover.filter(|cover| {
        let image = cover.image;
        image.width > 0
            && image.height > 0
            && (image.width as usize)
                .checked_mul(image.height as usize)
                .and_then(|pixels| pixels.checked_mul(4))
                == Some(image.rgba.len())
    });
    match valid_cover {
        Some(cover) => {
            let image = cover.image;
            let texture = cached_texture(ui.ctx(), cover.key, || {
                egui::ColorImage::from_rgba_unmultiplied(
                    [image.width as usize, image.height as usize],
                    &image.rgba,
                )
            });
            let uv = cover_uv(image.width as f32, image.height as f32, rect.size());
            painter.image(texture.id(), rect, uv, egui::Color32::WHITE);
        }
        None => {
            let texture = cached_texture(ui.ctx(), u64::MAX, || {
                egui::ColorImage::from_rgba_unmultiplied([LOGO_SIZE, LOGO_SIZE], LOGO_RGBA)
            });
            painter.image(
                texture.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
    }
}

/// Кэш текстуры обложки: пересоздаётся только при смене трека.
fn cached_texture(
    ctx: &egui::Context,
    key: u64,
    create: impl FnOnce() -> egui::ColorImage,
) -> egui::TextureHandle {
    let id = egui::Id::new("gladplayer.player.cover");
    if let Some(cached) = ctx.data(|data| data.get_temp::<CachedTexture>(id))
        && cached.key == key
    {
        return cached.handle;
    }
    let handle = ctx.load_texture(
        format!("gladplayer.cover.{key}"),
        create(),
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|data| {
        data.insert_temp(
            id,
            CachedTexture {
                key,
                handle: handle.clone(),
            },
        );
    });
    handle
}

/// Кэшированная текстура обложки.
#[derive(Clone)]
struct CachedTexture {
    key: u64,
    handle: egui::TextureHandle,
}

/// UV-прямоугольник: обложка вписывается в квадрат с обрезкой по центру.
fn cover_uv(width: f32, height: f32, target: Vec2) -> Rect {
    if width <= 0.0 || height <= 0.0 {
        return Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    }
    let scale = (target.x / width).max(target.y / height);
    let visible = Vec2::new(target.x / scale / width, target.y / scale / height);
    let min = (Vec2::splat(1.0) - visible) / 2.0;
    Rect::from_min_size(Pos2::new(min.x, min.y), visible)
}

/// Название, исполнитель, альбом и параметры файла.
fn draw_metadata(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let title = if view.title.is_empty() {
        i18n::t("window.player.nothing_playing")
    } else {
        view.title.to_owned()
    };
    let title_color = if view.title.is_empty() {
        theme::to_color32(palette.text_muted)
    } else {
        theme::to_color32(palette.text_primary)
    };
    draw_truncated(
        ui,
        origin + Vec2::new(TRACK_TITLE_X, TRACK_TITLE_Y - theme::TITLE_BAR_H),
        Align2::LEFT_CENTER,
        &title,
        bold_font(TypeScale::subheading()),
        title_color,
        TRACK_TITLE_MAX_W,
    );

    if !view.artist.is_empty() {
        draw_truncated(
            ui,
            origin + Vec2::new(ARTIST_X, ARTIST_Y - theme::TITLE_BAR_H),
            Align2::LEFT_CENTER,
            view.artist,
            body_font(TypeScale::body()),
            theme::to_color32(palette.text_secondary),
            TRACK_TITLE_MAX_W,
        );
    }

    if !view.album.is_empty() {
        draw_truncated(
            ui,
            origin + Vec2::new(ALBUM_X, ALBUM_Y - theme::TITLE_BAR_H),
            Align2::LEFT_CENTER,
            view.album,
            body_font(TypeScale::body()),
            theme::to_color32(palette.text_secondary),
            TRACK_TITLE_MAX_W,
        );
    }

    let params = if view.params.is_empty() {
        i18n::t("window.player.placeholder_dash")
    } else {
        view.params.to_owned()
    };
    let params_color = if view.params.is_empty() {
        theme::to_color32(palette.text_muted)
    } else {
        theme::to_color32(palette.text_secondary)
    };
    draw_truncated(
        ui,
        origin + Vec2::new(PARAMS_X, PARAMS_Y - theme::TITLE_BAR_H),
        Align2::LEFT_CENTER,
        &params,
        body_font(TypeScale::footnote()),
        params_color,
        TRACK_TITLE_MAX_W,
    );
}

/// Кнопки панелей: эквалайзер и плейлист.
fn draw_panel_buttons(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let eq_center = Pos2::new(
        origin.x + PANEL_BUTTON_X,
        origin.y + EQ_BUTTON_Y - theme::TITLE_BAR_H,
    );
    let eq_color = if view.eq_open {
        theme::to_color32(palette.text_primary)
    } else {
        theme::to_color32(palette.text_muted)
    };
    icons::draw(ui, Icon::Eq, eq_center, theme::icon::LARGE, eq_color);

    let playlist_center = Pos2::new(
        origin.x + PANEL_BUTTON_X,
        origin.y + PLAYLIST_BUTTON_Y - theme::TITLE_BAR_H,
    );
    let playlist_color = if view.playlist_open {
        theme::to_color32(palette.text_primary)
    } else {
        theme::to_color32(palette.text_muted)
    };
    icons::draw(
        ui,
        Icon::List,
        playlist_center,
        theme::icon::LARGE,
        playlist_color,
    );

    let help_center = Pos2::new(
        origin.x + PANEL_BUTTON_X,
        origin.y + HELP_BUTTON_Y - theme::TITLE_BAR_H,
    );
    let help_color = if view.about_open {
        theme::to_color32(palette.text_primary)
    } else {
        theme::to_color32(palette.text_muted)
    };
    icons::draw(ui, Icon::Help, help_center, theme::icon::LARGE, help_color);
}

/// Полоса спектра.
fn draw_spectrum(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let painter = ui.painter();
    let rect = Rect::from_min_max(
        origin + Vec2::new(SPECTRUM_LEFT, SPECTRUM_TOP - theme::TITLE_BAR_H),
        origin + Vec2::new(SPECTRUM_RIGHT, SPECTRUM_BOTTOM - theme::TITLE_BAR_H),
    );
    // Подложки нет (M5-R5): столбики стоят прямо на `surface` окна, на всей
    // ширине полосы, без внутренних отступов. Полупрозрачные низкие столбики
    // смешиваются с `surface`.
    let gap = (rect.width() - SPECTRUM_BARS as f32 * SPECTRUM_BAR_W) / (SPECTRUM_BARS as f32 - 1.0);
    let baseline = rect.bottom();
    for (index, value) in view.spectrum.iter().enumerate() {
        let (height, color) = if view.energy_saving {
            // Энергосбережение (P-4, D8): статичные столбики базовой высоты
            // цветом `text_muted`; значения спектра из движка не используются.
            (SPECTRUM_BAR_MIN, theme::to_color32(palette.text_muted))
        } else {
            let value = if value.is_finite() {
                value.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let color = if value > 0.62 {
                theme::to_color32(palette.accent)
            } else {
                // Низкие столбики — 55 % `accent` (спецификация P-4);
                // `to_color32_alpha` трактует долю как долю самого цвета.
                theme::to_color32_alpha(palette.accent, 0.55)
            };
            (SPECTRUM_BAR_MIN + value * SPECTRUM_MAX_H, color)
        };
        let x = rect.left() + index as f32 * (SPECTRUM_BAR_W + gap);
        let bar = Rect::from_min_max(
            Pos2::new(x, baseline - height),
            Pos2::new(x + SPECTRUM_BAR_W, baseline),
        );
        painter.rect_filled(bar, CornerRadius::same(SPECTRUM_BAR_RADIUS), color);
    }
}

/// Дорожка seek.
fn draw_seek(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let half = slider::TRACK_HEIGHT / 2.0;
    let track = Rect::from_min_max(
        origin + Vec2::new(SEEK_LEFT, SEEK_Y - theme::TITLE_BAR_H - half),
        origin + Vec2::new(SEEK_RIGHT, SEEK_Y - theme::TITLE_BAR_H + half),
    );
    let value = if view.duration.is_zero() {
        0.0
    } else {
        view.position.as_secs_f32() / view.duration.as_secs_f32()
    };
    slider::draw(ui, palette, &Slider { track, value });
}

/// Время проигрывания и длительность.
fn draw_times(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let painter = ui.painter();
    let font = mono_font(TypeScale::mono_footnote());
    painter.text(
        origin + Vec2::new(TIME_X, TIME_Y - theme::TITLE_BAR_H),
        Align2::LEFT_CENTER,
        format_time(view.position),
        font.clone(),
        theme::to_color32(palette.text_secondary),
    );

    let duration = if view.loading {
        i18n::t("window.player.loading")
    } else if view.duration.is_zero() {
        i18n::t("window.player.placeholder_dash")
    } else {
        format_time(view.duration)
    };
    painter.text(
        origin + Vec2::new(DURATION_X, DURATION_Y - theme::TITLE_BAR_H),
        Align2::RIGHT_CENTER,
        duration,
        font,
        theme::to_color32(palette.text_muted),
    );
}

/// Транспорт и громкость.
fn draw_transport(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let y = origin.y + TRANSPORT_Y - theme::TITLE_BAR_H;
    let small = TRANSPORT_SMALL_ICON;
    let icon = TRANSPORT_ICON;

    let shuffle_center = Pos2::new(origin.x + SHUFFLE_X, y);
    let shuffle_color = if view.shuffle {
        theme::to_color32(palette.accent)
    } else {
        theme::to_color32(palette.text_muted)
    };
    icons::draw(ui, Icon::Shuffle, shuffle_center, small, shuffle_color);
    if view.shuffle {
        ui.painter().circle_filled(
            shuffle_center + Vec2::new(0.0, ACTIVE_DOT_Y),
            ACTIVE_DOT_SIZE / 2.0,
            shuffle_color,
        );
    }

    let repeat_center = Pos2::new(origin.x + REPEAT_X, y);
    let repeat_color = match view.repeat {
        RepeatMode::Sequential => theme::to_color32(palette.text_muted),
        RepeatMode::RepeatAll | RepeatMode::RepeatOne => theme::to_color32(palette.accent),
    };
    icons::draw(ui, Icon::Repeat, repeat_center, small, repeat_color);
    // Точка активного состояния — в обоих режимах повтора, как у shuffle
    // (P-9, M5-R6); «1» в центре у `repeat-one` сохраняется.
    if view.repeat != RepeatMode::Sequential {
        ui.painter().circle_filled(
            repeat_center + Vec2::new(0.0, ACTIVE_DOT_Y),
            ACTIVE_DOT_SIZE / 2.0,
            repeat_color,
        );
    }
    if view.repeat == RepeatMode::RepeatOne {
        let painter = ui.painter();
        let digit_size = (TypeScale::caption() * REPEAT_ONE_SCALE).round();
        let galley = painter.layout_no_wrap("1".to_owned(), bold_font(digit_size), repeat_color);
        let bounds_center = galley.mesh_bounds.center();
        let pos = Pos2::new(
            repeat_center.x - bounds_center.x,
            repeat_center.y - bounds_center.y,
        );
        painter.galley(pos, galley, repeat_color);
    }
    icons::draw(
        ui,
        Icon::Prev,
        Pos2::new(origin.x + PREV_X, y),
        icon,
        theme::to_color32(palette.text_secondary),
    );

    let play_center = Pos2::new(origin.x + PLAY_X, y);
    ui.painter()
        .circle_filled(play_center, PLAY_RADIUS, theme::to_color32(palette.accent));
    icons::draw(
        ui,
        if view.playing {
            Icon::Pause
        } else {
            Icon::Play
        },
        play_center,
        icon,
        theme::to_color32(palette.on_accent),
    );

    // Отдельной кнопки паузы нет (P-12 удалена): во время воспроизведения
    // глиф P-11 сам показывает паузу, в паузе — play.
    icons::draw(
        ui,
        Icon::Stop,
        Pos2::new(origin.x + STOP_X, y),
        icon,
        theme::to_color32(palette.text_secondary),
    );
    icons::draw(
        ui,
        Icon::Next,
        Pos2::new(origin.x + NEXT_X, y),
        icon,
        theme::to_color32(palette.text_secondary),
    );
    icons::draw(
        ui,
        if view.muted {
            Icon::VolumeMuted
        } else {
            Icon::Volume
        },
        Pos2::new(origin.x + VOLUME_X, y),
        icon,
        theme::to_color32(palette.text_muted),
    );

    // Дорожка громкости (P-15) — на линии транспорта, как и остальные
    // элементы строки. Здесь координата содержимого, а не окна: `origin`
    // уже содержит смещение титульной полосы, поэтому абсолютная координата
    // окна (`y`) прибавлялась бы второй раз и увозила дорожку за окно.
    let half = slider::TRACK_HEIGHT / 2.0;
    let track = Rect::from_min_max(
        origin + Vec2::new(VOLUME_TRACK_LEFT, TRANSPORT_Y - theme::TITLE_BAR_H - half),
        origin + Vec2::new(VOLUME_TRACK_RIGHT, TRANSPORT_Y - theme::TITLE_BAR_H + half),
    );
    slider::draw(
        ui,
        palette,
        &Slider {
            track,
            value: view.volume,
        },
    );
}

/// Время в формате `м:сс`.
fn format_time(value: Duration) -> String {
    let total = value.as_secs();
    format!("{}:{:02}", total / 60, total % 60)
}
