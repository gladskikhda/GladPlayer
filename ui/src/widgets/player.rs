//! Окно проигрывателя: 420×170, статичная раскладка (docs/02-ui-spec.md, §2).
//!
//! Логики нет: виджет рисует переданные данные. Состояния (`empty`, `playing`,
//! `loading`, `error`) — это разные наборы данных, которые подставляет
//! вызывающий (INV-5).

use std::time::Duration;

use egui::{Align2, CornerRadius, Pos2, Rect, Vec2};
use gladplayer_library::RepeatMode;

use crate::i18n;
use crate::theme::{self, Palette, TypeScale, body_font, bold_font, mono_font};
use crate::widgets::icons::{self, Icon};
use crate::widgets::slider::{self, Slider};
use crate::widgets::text::draw_truncated;

/// Ширина окна, px.
pub const WIDTH: f32 = theme::size::PLAYER_W;
/// Высота окна, px.
pub const HEIGHT: f32 = theme::size::PLAYER_H;

/// Название трека: x.
pub const TRACK_TITLE_X: f32 = 12.0;
/// Название трека: центр по вертикали.
pub const TRACK_TITLE_Y: f32 = 44.0;
/// Название трека: предельная ширина.
pub const TRACK_TITLE_MAX_W: f32 = 268.0;
/// Подзаголовок: x.
pub const SUBTITLE_X: f32 = 12.0;
/// Подзаголовок: центр по вертикали.
pub const SUBTITLE_Y: f32 = 63.0;
/// Бейдж формата: левая граница.
pub const CODEC_LEFT: f32 = 292.0;
/// Бейдж формата: правая граница.
pub const CODEC_RIGHT: f32 = 408.0;
/// Бейдж формата: верхняя граница.
pub const CODEC_TOP: f32 = 36.0;
/// Бейдж формата: нижняя граница.
pub const CODEC_BOTTOM: f32 = 54.0;
/// Полоса спектра: левая граница.
pub const SPECTRUM_LEFT: f32 = 12.0;
/// Полоса спектра: правая граница.
pub const SPECTRUM_RIGHT: f32 = 408.0;
/// Полоса спектра: верхняя граница.
pub const SPECTRUM_TOP: f32 = 76.0;
/// Полоса спектра: нижняя граница.
pub const SPECTRUM_BOTTOM: f32 = 102.0;
/// Число столбиков спектра.
pub const SPECTRUM_BARS: usize = 48;
/// Ширина столбика спектра.
pub const SPECTRUM_BAR_W: f32 = 4.0;
/// Отступ полосы спектра от края дорожки, px.
pub const SPECTRUM_PAD: f32 = theme::space::SMALL;
/// Внутренняя ширина полосы спектра, px.
pub const SPECTRUM_INNER_W: f32 = theme::space::BASE;
/// Высота базовой линии столбиков, px.
pub const SPECTRUM_BASELINE: f32 = theme::radius::CONTROL;
/// Максимальная высота столбика, px.
pub const SPECTRUM_MAX_H: f32 = 15.0;
/// Радиус столбика спектра, px.
pub const SPECTRUM_BAR_RADIUS: u8 = theme::radius::TINY as u8;
/// Seek: левая граница.
pub const SEEK_LEFT: f32 = 12.0;
/// Seek: правая граница.
pub const SEEK_RIGHT: f32 = 408.0;
/// Seek: центр по вертикали.
pub const SEEK_Y: f32 = 114.0;
/// Время проигрывания: x.
pub const TIME_X: f32 = 12.0;
/// Время проигрывания: центр по вертикали.
pub const TIME_Y: f32 = 126.0;
/// Длительность: x по правому краю.
pub const DURATION_X: f32 = 408.0;
/// Длительность: центр по вертикали.
pub const DURATION_Y: f32 = 126.0;
/// Shuffle: центр по горизонтали.
///
/// Транспорт — блок из шести кнопок с шагом 32 px. Круг play/pause стоит на
/// оси окна (`x 210`), остальные кнопки блока смещены влево
/// (`docs/02-ui-spec.md`, §2, P-8…P-15).
pub const SHUFFLE_X: f32 = 114.0;
/// Repeat: центр по горизонтали.
pub const REPEAT_X: f32 = 146.0;
/// Prev: центр по горизонтали.
pub const PREV_X: f32 = 178.0;
/// Play: центр по горизонтали — на оси окна.
pub const PLAY_X: f32 = 210.0;
/// Stop: центр по горизонтали.
pub const STOP_X: f32 = 242.0;
/// Next: центр по горизонтали.
pub const NEXT_X: f32 = 274.0;
/// Громкость: центр по горизонтали.
pub const VOLUME_X: f32 = 320.0;
/// Дорожка громкости: левая граница.
pub const VOLUME_TRACK_LEFT: f32 = 336.0;
/// Дорожка громкости: правая граница.
pub const VOLUME_TRACK_RIGHT: f32 = 408.0;
/// Линия транспорта: центр по вертикали.
pub const TRANSPORT_Y: f32 = 148.0;
/// Радиус кнопки play.
pub const PLAY_RADIUS: f32 = 14.0;
/// Диаметр точки активного shuffle, px (P-8).
pub const SHUFFLE_DOT_SIZE: f32 = 2.0;
/// Смещение точки активного shuffle вниз от центра иконки, px.
pub const SHUFFLE_DOT_Y: f32 = 9.0;
/// Смещение «1» режима repeat-one от центра иконки, px (P-9).
pub const REPEAT_ONE_OFFSET: f32 = 5.0;

/// Данные окна проигрывателя.
#[derive(Clone, Debug)]
pub struct PlayerView<'a> {
    /// Название трека.
    pub title: &'a str,
    /// Исполнитель и альбом.
    pub subtitle: &'a str,
    /// Формат и характеристики файла, например `FLAC 44.1 · 2ch`.
    pub codec: &'a str,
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
}

/// Нарисовать окно проигрывателя.
pub fn draw(ui: &egui::Ui, palette: &Palette, view: &PlayerView) {
    // Содержимое рисуется ниже титульной полосы: начало области содержимого —
    // `окно.min.y + 29`, а координаты таблицы переводятся как
    // `y_содержимого = y_окна − 29` (дизайн-спека, §6). Если взять начало
    // координат от верха окна, весь контент уедет на 29 px на титульную полосу.
    let window = ui.max_rect();
    let origin = Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H);
    draw_title(ui, palette, view, origin);
    draw_codec(ui, palette, view, origin);
    draw_spectrum(ui, palette, view, origin);
    draw_seek(ui, palette, view, origin);
    draw_times(ui, palette, view, origin);
    draw_transport(ui, palette, view, origin);
}

/// Название трека и подзаголовок.
fn draw_title(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let title = if view.title.is_empty() {
        i18n::t("window.player.nothing_playing")
    } else {
        view.title.to_owned()
    };
    let color = if view.title.is_empty() {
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
        color,
        TRACK_TITLE_MAX_W,
    );

    if !view.subtitle.is_empty() {
        draw_truncated(
            ui,
            origin + Vec2::new(SUBTITLE_X, SUBTITLE_Y - theme::TITLE_BAR_H),
            Align2::LEFT_CENTER,
            view.subtitle,
            body_font(TypeScale::footnote()),
            theme::to_color32(palette.text_secondary),
            TRACK_TITLE_MAX_W,
        );
    }
}

/// Бейдж формата файла.
fn draw_codec(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let painter = ui.painter();
    let rect = Rect::from_min_max(
        origin + Vec2::new(CODEC_LEFT, CODEC_TOP - theme::TITLE_BAR_H),
        origin + Vec2::new(CODEC_RIGHT, CODEC_BOTTOM - theme::TITLE_BAR_H),
    );
    painter.rect_filled(
        rect,
        CornerRadius::same(theme::radius::CONTROL as u8),
        theme::to_color32(palette.surface_sunken),
    );
    let text = if view.codec.is_empty() {
        i18n::t("window.player.placeholder_dash")
    } else {
        view.codec.to_owned()
    };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        mono_font(TypeScale::mono_caption()),
        theme::to_color32(palette.text_muted),
    );
}

/// Полоса спектра.
fn draw_spectrum(ui: &egui::Ui, palette: &Palette, view: &PlayerView, origin: Pos2) {
    let painter = ui.painter();
    let rect = Rect::from_min_max(
        origin + Vec2::new(SPECTRUM_LEFT, SPECTRUM_TOP - theme::TITLE_BAR_H),
        origin + Vec2::new(SPECTRUM_RIGHT, SPECTRUM_BOTTOM - theme::TITLE_BAR_H),
    );
    // Фон полосы — `surface_sunken` с радиусом 3 (эталон
    // `design/make_mockup.py:251`, спецификация P-4 «фон `surfaceSunken`»).
    // Без фона полупрозрачные низкие столбики смешиваются с `surface` окна
    // вместо `surface_sunken`, и полоса выглядит другой.
    painter.rect_filled(
        rect,
        CornerRadius::same(theme::radius::CONTROL as u8),
        theme::to_color32(palette.surface_sunken),
    );
    let inner = rect.width() - SPECTRUM_INNER_W;
    let gap = (inner - SPECTRUM_BARS as f32 * SPECTRUM_BAR_W) / (SPECTRUM_BARS as f32 - 1.0);
    let baseline = rect.bottom() - SPECTRUM_BASELINE;
    for (index, value) in view.spectrum.iter().enumerate() {
        let (height, color) = if view.energy_saving {
            // Энергосбережение (P-4, D8): статичные столбики базовой высоты
            // цветом `text_muted`; значения спектра из движка не используются.
            (SPECTRUM_BASELINE, theme::to_color32(palette.text_muted))
        } else {
            let value = value.clamp(0.0, 1.0);
            let color = if value > 0.62 {
                theme::to_color32(palette.accent)
            } else {
                // Низкие столбики — 55 % `accent` на фоне (спецификация P-4);
                // `to_color32_alpha` трактует долю как долю самого цвета.
                theme::to_color32_alpha(palette.accent, 0.55)
            };
            (SPECTRUM_BASELINE + value * SPECTRUM_MAX_H, color)
        };
        let x = rect.left() + SPECTRUM_PAD + index as f32 * (SPECTRUM_BAR_W + gap);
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
    let small = theme::icon::SMALL;
    let medium = theme::icon::MEDIUM;

    let shuffle_center = Pos2::new(origin.x + SHUFFLE_X, y);
    let shuffle_color = if view.shuffle {
        theme::to_color32(palette.accent)
    } else {
        theme::to_color32(palette.text_muted)
    };
    icons::draw(ui, Icon::Shuffle, shuffle_center, small, shuffle_color);
    if view.shuffle {
        ui.painter().circle_filled(
            shuffle_center + Vec2::new(0.0, SHUFFLE_DOT_Y),
            SHUFFLE_DOT_SIZE / 2.0,
            shuffle_color,
        );
    }

    let repeat_center = Pos2::new(origin.x + REPEAT_X, y);
    let repeat_color = match view.repeat {
        RepeatMode::Sequential => theme::to_color32(palette.text_muted),
        RepeatMode::RepeatAll | RepeatMode::RepeatOne => theme::to_color32(palette.accent),
    };
    icons::draw(ui, Icon::Repeat, repeat_center, small, repeat_color);
    if view.repeat == RepeatMode::RepeatOne {
        ui.painter().text(
            repeat_center + Vec2::splat(REPEAT_ONE_OFFSET),
            Align2::CENTER_CENTER,
            "1",
            mono_font(TypeScale::mono_caption()),
            repeat_color,
        );
    }
    icons::draw(
        ui,
        Icon::Prev,
        Pos2::new(origin.x + PREV_X, y),
        medium,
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
        medium,
        theme::to_color32(palette.on_accent),
    );

    // Отдельной кнопки паузы нет (P-12 удалена): во время воспроизведения
    // глиф P-11 сам показывает паузу, в паузе — play.
    icons::draw(
        ui,
        Icon::Stop,
        Pos2::new(origin.x + STOP_X, y),
        medium,
        theme::to_color32(palette.text_secondary),
    );
    icons::draw(
        ui,
        Icon::Next,
        Pos2::new(origin.x + NEXT_X, y),
        medium,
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
        medium,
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
