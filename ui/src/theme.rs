//! Токены дизайн-системы Slate. Подключается как `ui::theme`.
//!
//! Правило (INV-1, INV-2 в AGENTS.md): ни один цвет, отступ, радиус или размер
//! шрифта не задаётся в виджетах литералом — только через эти типы.
//! Значения совпадают с `design/tokens.json`; расхождение — дефект.

use std::sync::OnceLock;

/// Именованный набор цветов одной темы.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    // поверхности
    /// Подложка под окнами, «пустое» место в плейлисте.
    pub background: Rgba,
    /// Тело окна.
    pub surface: Rgba,
    /// Всплывающие меню, тултипы.
    pub surface_alt: Rgba,
    /// Дорожки слайдеров, поле поиска, строка «формат».
    pub surface_sunken: Rgba,
    /// Титульная полоса окна, шапка колонок.
    pub panel_header: Rgba,
    /// Карточки в настройках, меню пресетов.
    pub card_surface: Rgba,
    /// Приглушённая карточка.
    pub card_surface_muted: Rgba,
    /// Рамка карточки.
    pub card_border: Rgba,
    /// Акцент карточки.
    pub card_accent: Rgba,
    /// Фон под акцентом карточки.
    pub card_accent_bg: Rgba,
    // линии
    /// Внутренние разделители.
    pub divider: Rgba,
    /// Внешняя рамка окна, рамки кнопок-призраков, рамки полей.
    pub border: Rgba,
    // текст
    /// Заголовок трека, названия в плейлисте, значения.
    pub text_primary: Rgba,
    /// Исполнитель, время проигрывания, иконки транспорта.
    pub text_secondary: Rgba,
    /// Подписи колонок, частоты EQ, плейсхолдеры, номера строк.
    pub text_muted: Rgba,
    /// Текст на заливке `accent`.
    pub on_accent: Rgba,
    // акценты и статусы
    /// Акцент: ровно пять применений (см. `docs/01-design-system.md`, §2).
    pub accent: Rgba,
    /// Фон выбранной строки плейлиста.
    pub selected: Rgba,
    /// Единственный тёплый цвет: там, где нужно вмешательство пользователя.
    pub accent_attention: Rgba,
    /// Цвет ошибки.
    pub error: Rgba,
    /// Цвет успеха.
    pub success: Rgba,
    /// Цвет предупреждения.
    pub warning: Rgba,
    /// Фон под предупреждающим баннером.
    pub warning_bg: Rgba,
    /// Цвет пустого состояния.
    pub nothing: Rgba,
    // diff
    /// Фон удалённой строки в диффе.
    pub diff_removed_bg: Rgba,
    /// Текст удалённой строки в диффе.
    pub diff_removed_text: Rgba,
    /// Фон добавленной строки в диффе.
    pub diff_added_bg: Rgba,
    /// Текст добавленной строки в диффе.
    pub diff_added_text: Rgba,
}

/// Прямое представление; конвертация в `egui::Color32` — в `ui::theme::to_color32`,
/// чтобы крейт `ui` оставался единственным, знающим про egui.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    /// Цвет из hex-значения `0xRRGGBB` с непрозрачной альфой.
    const fn hex(v: u32) -> Self {
        Self((v >> 16) as u8, (v >> 8) as u8, v as u8, 0xff)
    }

    /// Каналы цвета в порядке RGBA.
    pub const fn to_rgba8(self) -> [u8; 4] {
        [self.0, self.1, self.2, self.3]
    }
}

/// Палитра тёмной темы.
pub const DARK: Palette = Palette {
    background: Rgba::hex(0x1c1c1c),
    surface: Rgba::hex(0x242424),
    surface_alt: Rgba::hex(0x2b2b2b),
    surface_sunken: Rgba::hex(0x161616),
    panel_header: Rgba::hex(0x232323),
    card_surface: Rgba::hex(0x2f2f2f),
    card_surface_muted: Rgba::hex(0x262626),
    card_border: Rgba::hex(0x3f3f3f),
    card_accent: Rgba::hex(0x60a5fa),
    card_accent_bg: Rgba::hex(0x1c3450),
    divider: Rgba::hex(0x333333),
    border: Rgba::hex(0x3d3d3d),
    text_primary: Rgba::hex(0xececec),
    text_secondary: Rgba::hex(0xb4b4b4),
    text_muted: Rgba::hex(0x7a7a7a),
    on_accent: Rgba::hex(0x1c1c1c),
    accent: Rgba::hex(0xb0b0b0),
    selected: Rgba::hex(0x333333),
    accent_attention: Rgba::hex(0xEF6C00),
    error: Rgba::hex(0xc0392b),
    success: Rgba::hex(0x27ae60),
    warning: Rgba::hex(0xe6b800),
    warning_bg: Rgba::hex(0x3a2f12),
    nothing: Rgba::hex(0x8a8a8a),
    diff_removed_bg: Rgba::hex(0x4a2020),
    diff_removed_text: Rgba::hex(0xfca5a5),
    diff_added_bg: Rgba::hex(0x123a25),
    diff_added_text: Rgba::hex(0x86efac),
};

/// Палитра светлой темы.
pub const LIGHT: Palette = Palette {
    background: Rgba::hex(0xf2f2f2),
    surface: Rgba::hex(0xfafafa),
    surface_alt: Rgba::hex(0xffffff),
    surface_sunken: Rgba::hex(0xe8e8e8),
    panel_header: Rgba::hex(0xf6f7f9),
    card_surface: Rgba::hex(0xffffff),
    card_surface_muted: Rgba::hex(0xf1f5f9),
    card_border: Rgba::hex(0xe2e8f0),
    card_accent: Rgba::hex(0x3b82f6),
    card_accent_bg: Rgba::hex(0xeff6ff),
    divider: Rgba::hex(0xdcdcdc),
    border: Rgba::hex(0xcfcfcf),
    text_primary: Rgba::hex(0x1a1a1a),
    text_secondary: Rgba::hex(0x4a4a4a),
    text_muted: Rgba::hex(0x8c8c8c),
    on_accent: Rgba::hex(0xffffff),
    accent: Rgba::hex(0x4a4a4a),
    selected: Rgba::hex(0xe2e2e2),
    accent_attention: Rgba::hex(0xEF6C00),
    error: Rgba::hex(0xc0392b),
    success: Rgba::hex(0x27ae60),
    warning: Rgba::hex(0xe6b800),
    warning_bg: Rgba::hex(0xfdf3d7),
    nothing: Rgba::hex(0x8a8a8a),
    diff_removed_bg: Rgba::hex(0xfee2e2),
    diff_removed_text: Rgba::hex(0x991b1b),
    diff_added_bg: Rgba::hex(0xdcfce7),
    diff_added_text: Rgba::hex(0x166534),
};

// ------------------------------------------------------------------ шкалы

/// Шкала отступов.
pub mod space {
    /// Зазор внутри плотных групп.
    pub const TINY: f32 = 2.0;
    /// Зазор между иконками транспорта.
    pub const SMALL: f32 = 4.0;
    /// Базовый отступ.
    pub const BASE: f32 = 8.0;
    /// Отступ от края окна до контента.
    pub const MEDIUM: f32 = 12.0;
    /// Отступ между смысловыми блоками.
    pub const LARGE: f32 = 16.0;
    /// Отступ между секциями.
    pub const XLARGE: f32 = 24.0;
    /// Внешние поля окна настроек.
    pub const WINDOW_PADDING: f32 = 24.0;
}

/// Шкала радиусов.
pub mod radius {
    /// Почти прямой угол: столбики спектра, метка играющего трека.
    pub const TINY: f32 = 1.0;
    /// Слегка скруглённый угол: ручка полосы EQ.
    pub const SMALL: f32 = 2.0;
    /// Окна и панели.
    pub const PANEL: f32 = 4.0;
    /// Диалоги и меню.
    pub const DIALOG: f32 = 6.0;
    /// Кнопки, поля, бейджи.
    pub const CONTROL: f32 = 3.0;
}

/// Шкала толщин обводки.
///
/// Значения совпадают с `design/tokens.json`, раздел `stroke`.
pub mod stroke {
    /// Тонкая линия: разделители, рамки.
    pub const HAIRLINE: f32 = 1.0;
    /// Штрих глифа: иконки, шевроны.
    pub const GLYPH: f32 = 1.2;
}

/// Размеры контролов и окон.
pub mod size {
    /// Высота кнопок, полей ввода, селекторов.
    pub const CONTROL_HEIGHT: f32 = 28.0;
    /// Плотный список в настройках.
    pub const ROW_COMPACT: f32 = 30.0;
    /// Строки в диалогах выбора.
    pub const ROW_LARGE: f32 = 36.0;
    /// Высота панели инструментов плейлиста.
    pub const PANEL_MENU_HEIGHT: f32 = 36.0;
    /// Высота титульной полосы окна.
    pub const WINDOW_TITLE_HEIGHT: f32 = 29.0;
    /// Зазор между окнами: прилипшие окна встают вплотную, без просвета.
    pub const WINDOW_GAP: f32 = 0.0;
    /// Расстояние прилипания к краям.
    pub const SNAP_DISTANCE: f32 = 8.0;

    /// Ширина окна проигрывателя.
    pub const PLAYER_W: f32 = 420.0;
    /// Высота окна проигрывателя.
    pub const PLAYER_H: f32 = 250.0;
    /// Ширина окна эквалайзера.
    pub const EQ_W: f32 = 420.0;
    /// Высота окна эквалайзера.
    pub const EQ_H: f32 = 190.0;
    /// Ширина окна плейлиста.
    pub const PLAYLIST_W: f32 = 420.0;
    /// Высота окна плейлиста.
    pub const PLAYLIST_H: f32 = 292.0;
    /// Минимальная ширина окна плейлиста.
    pub const PLAYLIST_MIN_W: f32 = 320.0;
    /// Минимальная высота окна плейлиста.
    pub const PLAYLIST_MIN_H: f32 = 200.0;

    /// Плотность строки плейлиста: dense / cozy / comfortable.
    ///
    /// Строка двухстрочная (M5-R10): строка 1 и строка 2 (альбом). Высота
    /// совпадает с `design/tokens.json` (`listRowHeight*`) — проверяет
    /// `ui/tests/theme_matches_json.rs`.
    pub fn list_row_height(density: crate::Density) -> f32 {
        match density {
            crate::Density::Dense => 36.0,
            crate::Density::Cozy => 40.0,
            crate::Density::Comfortable => 44.0,
        }
    }
}

/// Размеры иконок.
pub mod icon {
    /// Инлайн-стрелки.
    pub const SMALL: f32 = 12.0;
    /// Транспорт, тулбар.
    pub const MEDIUM: f32 = 16.0;
    /// Панельные кнопки.
    pub const LARGE: f32 = 18.0;
    /// Индикатор состояния.
    pub const INDICATOR: f32 = 24.0;
}

// ------------------------------------------------------------------ шрифты

/// Один множитель на платформу; применяется ко всем размерам текста и иконок.
pub fn ui_scale() -> f32 {
    let s = match std::env::consts::OS {
        "macos" => 1.0,
        "windows" => 1.0,
        _ => 1.0,
    };
    // пользовательское переопределение из config.toml (ui.scale), по умолчанию 1.0
    s * USER_SCALE.get().copied().unwrap_or(1.0)
}

static USER_SCALE: OnceLock<f32> = OnceLock::new();

/// Вызывается один раз при загрузке конфигурации, до создания UI.
pub fn set_user_scale(v: f32) {
    let safe = if v.is_finite() {
        v.clamp(0.75, 2.0)
    } else {
        1.0
    };
    let _ = USER_SCALE.set(safe);
}

/// Пиксельный размер шрифта с учётом масштаба платформы.
pub fn px(size: f32) -> f32 {
    (size * ui_scale()).round()
}

/// Шкала размеров текста.
#[derive(Clone, Copy, Debug)]
pub struct TypeScale;

impl TypeScale {
    /// Подписи колонок, формат файла, частоты EQ, счётчик треков.
    pub fn caption() -> f32 {
        px(11.0)
    }
    /// Моноширинная подпись: таймкоды, номера строк, счётчики, частоты.
    pub fn mono_caption() -> f32 {
        px(11.0)
    }
    /// Подзаголовки, подсказки, бейдж «нет файла».
    pub fn footnote() -> f32 {
        px(12.0)
    }
    /// Моноширинный таймкод проигрывателя — на шаг крупнее подписи.
    pub fn mono_footnote() -> f32 {
        px(12.0)
    }
    /// Строки плейлиста, вторичный текст.
    pub fn body_small() -> f32 {
        px(13.0)
    }
    /// Кнопки, поля, меню, тело текста.
    pub fn body() -> f32 {
        px(14.0)
    }
    /// Название трека в проигрывателе (полужирное).
    pub fn subheading() -> f32 {
        px(16.0)
    }
    /// Заголовок окна настроек.
    pub fn heading3() -> f32 {
        px(18.0)
    }
    /// Зарезервированный размер заголовка.
    pub fn heading2() -> f32 {
        px(20.0)
    }
    /// Зарезервированный размер заголовка.
    pub fn heading1() -> f32 {
        px(24.0)
    }
}

/// Трекинг подписей колонок, px.
pub const CAPTION_TRACKING: f32 = 0.6;

/// Имя полужирного семейства в таблице egui.
pub const BOLD_FAMILY: &str = "system-bold";

/// Полужирное семейство: используется для титулов и заглавных подписей.
///
/// Семейство `system-bold` регистрируется всегда: под этим именем лежит
/// полужирный шрифт, а если его нет в системе — обычный системный или
/// встроенный шрифт egui. Текст остаётся видимым в любом случае.
pub fn bold_family() -> egui::FontFamily {
    egui::FontFamily::Name(BOLD_FAMILY.into())
}

/// Моноширинный шрифт платформы.
pub fn mono_family() -> &'static str {
    match std::env::consts::OS {
        "macos" => "Menlo",
        "windows" => "Consolas",
        _ => "DejaVu Sans Mono",
    }
}

/// Высота титульной полосы окна — смещение содержимого относительно окна.
///
/// Дублирует `widgets::frame::TITLE_HEIGHT` (обе = 29). Это осознанно:
/// рамка рисует титульную полосу, а виджеты содержимого смещают свои
/// координаты на ту же величину. Расхождения быть не должно — если
/// значения разойдутся, содержимое уедет относительно рамки.
pub const TITLE_BAR_H: f32 = 29.0;

/// Шрифт заданного размера в обычном семействе.
pub fn body_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Proportional)
}

/// Полужирный шрифт заданного размера.
pub fn bold_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, bold_family())
}

/// Моноширинный шрифт заданного размера.
pub fn mono_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Monospace)
}

// ------------------------------------------------------------------ тема

/// Режим темы оформления.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    /// Следовать системе.
    System,
    /// Всегда тёмная.
    Dark,
    /// Всегда светлая.
    Light,
}

impl ThemeMode {
    /// Разбор кода темы из конфигурации: `system` / `dark` / `light`.
    ///
    /// Неизвестный код — `None`: вызывающий берёт значение по умолчанию
    /// (INV-5: политика вне разбора).
    pub fn from_code(code: &str) -> Option<Self> {
        match code.trim().to_ascii_lowercase().as_str() {
            "system" => Some(Self::System),
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            _ => None,
        }
    }

    /// Код режима для записи в конфигурацию.
    pub fn code(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
}

/// Тема: режим и палитра.
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    /// Выбранный режим.
    pub mode: ThemeMode,
    /// Палитра темы.
    pub palette: &'static Palette,
    /// Тёмная ли разрешённая тема (для `Visuals::dark_mode`).
    pub dark: bool,
}

impl Theme {
    /// Разрешает режим в палитру с учётом системной темы.
    pub fn resolve(mode: ThemeMode, system_dark: bool) -> Self {
        let dark = match mode {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => system_dark,
        };
        Self {
            mode,
            palette: if dark { &DARK } else { &LIGHT },
            dark,
        }
    }
}

/// Приведение токена цвета к `egui::Color32`.
pub fn to_color32(color: Rgba) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.0, color.1, color.2, color.3)
}

/// Цвет токена с заданной прозрачностью.
///
/// Нужен для приглушённых заливок: полоса EQ заполнена `accent` на 55 %
/// поверх `surface` (docs/02-ui-spec.md, §3, E-8).
///
/// **Ловушка.** `alpha` — это доля САМОГО цвета, а не доля фона: `0.55`
/// означает «55 % `accent` поверх фона», а не «45 % `accent` поверх фона».
/// Именно из-за этого в задачах 6 и 7 путались значения (`0.45` вместо
/// `0.55`) — сверяться надо со спецификацией, а не с ощущением.
pub fn to_color32_alpha(color: Rgba, alpha: f32) -> egui::Color32 {
    let alpha = (f32::from(color.3) * alpha.clamp(0.0, 1.0)).round() as u8;
    egui::Color32::from_rgba_unmultiplied(color.0, color.1, color.2, alpha)
}

/// Визуальный стиль egui по теме.
///
pub fn visuals(theme: &Theme) -> egui::Visuals {
    let palette = theme.palette;
    // База — парные `Visuals::dark/light`, а не `Default`: последний
    // всегда тёмный. В light-теме он оставляет `text_alpha_from_coverage`
    // от тёмного режима (`2c − c²`), и тёмный текст на светлом фоне
    // выглядит жирным и без сглаживания.
    let base = if theme.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    egui::Visuals {
        panel_fill: to_color32(palette.surface),
        window_fill: to_color32(palette.surface),
        ..base
    }
}

/// Применяет тему к egui-контексту: цвета и шкала текста.
///
/// Размеры шрифтов берутся из [`TypeScale`] — литералов в разметке нет (INV-2).
pub fn apply(ctx: &egui::Context, theme: &Theme) {
    ctx.set_visuals(visuals(theme));

    let mut style = (*ctx.style()).clone();
    style.text_styles.insert(
        egui::TextStyle::Small,
        egui::FontId::new(TypeScale::caption(), egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Body,
        egui::FontId::new(TypeScale::body(), egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        egui::FontId::new(TypeScale::body(), egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Heading,
        egui::FontId::new(TypeScale::subheading(), egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        egui::FontId::new(TypeScale::mono_caption(), egui::FontFamily::Monospace),
    );
    ctx.set_style(style);
}

/// Единственная точка приведения к пиксельной сетке.
pub fn snap(v: f32) -> f32 {
    v.round()
}
