//! Чтение и запись `config.toml` (docs/06-persistence.md, §3).
//!
//! Запись через `toml_edit`: пользовательские комментарии и неизвестные ключи
//! сохраняются. Запись атомарная: `<file>.tmp` → `fsync` → `rename`.

use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Key, Table, value};

use crate::io::{atomic_write, backup_path, read_limited};

/// Версия схемы, которую понимает бинарь.
pub const SCHEMA_VERSION: u32 = 2;

/// Предельный размер файла настроек (1 МБ).
const MAX_CONFIG_BYTES: u64 = 1024 * 1024;

/// Громкость по умолчанию (docs/02-ui-spec.md, §2, P-15: заполнение 0.68).
pub const DEFAULT_VOLUME: f32 = 0.68;

/// Ошибка чтения или записи конфигурации.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// Файл не прочитан.
    Read {
        /// Путь к файлу.
        path: PathBuf,
        /// Текст ошибки операционной системы.
        message: String,
    },
    /// Файл не разобран.
    Parse {
        /// Путь к файлу.
        path: PathBuf,
        /// Текст ошибки разбора.
        message: String,
    },
    /// Файл не записан.
    Write {
        /// Путь к файлу.
        path: PathBuf,
        /// Текст ошибки операционной системы.
        message: String,
    },
    /// Каталог конфигурации недоступен.
    NoConfigDir,
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read { path, message } => {
                write!(
                    formatter,
                    "не удалось прочитать {}: {message}",
                    path.display()
                )
            }
            Self::Parse { path, message } => {
                write!(
                    formatter,
                    "не удалось разобрать {}: {message}",
                    path.display()
                )
            }
            Self::Write { path, message } => {
                write!(
                    formatter,
                    "не удалось записать {}: {message}",
                    path.display()
                )
            }
            Self::NoConfigDir => write!(formatter, "каталог конфигурации недоступен"),
        }
    }
}

impl std::error::Error for StoreError {}

/// Настройки интерфейса: секция `[ui]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiConfig {
    /// Режим темы: `system` / `dark` / `light`.
    pub theme: String,
    /// Язык интерфейса: `ru` / `en`.
    pub language: String,
    /// Плотность строк списка: `dense` / `cozy` / `comfortable`.
    pub density: String,
    /// Показывать ли окно эквалайзера.
    pub show_eq: bool,
    /// Показывать ли окно плейлиста.
    pub show_playlist: bool,
    /// Энергосбережение: отключает визуализацию спектра (M4-5, ADR-0026).
    pub energy_saving: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            theme: "system".to_owned(),
            language: "ru".to_owned(),
            density: "cozy".to_owned(),
            show_eq: true,
            show_playlist: true,
            energy_saving: false,
        }
    }
}

/// Геометрия одного окна: секция `[windows.*]`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowConfig {
    /// Позиция по горизонтали, если окно уже где-то стояло.
    pub x: Option<f32>,
    /// Позиция по вертикали, если окно уже где-то стояло.
    pub y: Option<f32>,
    /// Ширина — только у плейлиста.
    pub w: Option<f32>,
    /// Высота — только у плейлиста.
    pub h: Option<f32>,
}

/// Позиции и размеры трёх окон.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowsConfig {
    /// Проигрыватель.
    pub player: WindowConfig,
    /// Эквалайзер.
    pub equalizer: WindowConfig,
    /// Плейлист.
    pub playlist: WindowConfig,
}

/// Настройки воспроизведения: секция `[playback]` (docs/06-persistence.md, §3).
///
/// Секция добавлена аддитивно (M5-R8, M5-R9): файл без ключей читается со
/// значениями по умолчанию, комментарии и неизвестные ключи сохраняются.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaybackConfig {
    /// Громкость 0.0…1.0, линейная шкала UI (docs/02-ui-spec.md, §2, P-15).
    pub volume: f32,
    /// Перемешивание включено.
    pub shuffle: bool,
    /// Режим повтора: `off` / `all` / `one`.
    pub repeat: String,
    /// Режим ресемплера: `quality` / `fast` (ADR-0017).
    pub resampler: String,
    /// Gapless-обрезка по LAME-заголовку (`docs/04-audio.md`, §2).
    pub gapless: bool,
}

impl Default for PlaybackConfig {
    fn default() -> Self {
        Self {
            volume: DEFAULT_VOLUME,
            shuffle: false,
            repeat: "off".to_owned(),
            resampler: "quality".to_owned(),
            gapless: true,
        }
    }
}

/// Конфигурация приложения целиком.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Версия схемы файла.
    pub schema_version: u32,
    /// Настройки интерфейса.
    pub ui: UiConfig,
    /// Настройки воспроизведения.
    pub playback: PlaybackConfig,
    /// Геометрия окон.
    pub windows: WindowsConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            ui: UiConfig::default(),
            playback: PlaybackConfig::default(),
            windows: WindowsConfig::default(),
        }
    }
}

impl Config {
    /// Читает конфиг.
    ///
    /// Отсутствующий файл — значения по умолчанию. Битый файл откладывается
    /// в `<file>.bak` и даёт ошибку: что делать с этим, решает вызывающий
    /// (docs/06-persistence.md, §6).
    pub fn load(path: &Path) -> Result<Self, StoreError> {
        let oversized = format!("файл больше {MAX_CONFIG_BYTES} байт — настройки повреждены");
        let text = match read_limited(path, MAX_CONFIG_BYTES, &oversized) {
            Ok(Some(text)) => text,
            Ok(None) => return Ok(Self::default()),
            Err(error @ StoreError::Parse { .. }) => {
                let _ = std::fs::rename(path, backup_path(path));
                return Err(error);
            }
            Err(error) => return Err(error),
        };
        match text.parse::<DocumentMut>() {
            Ok(document) => Ok(Self::from_document(&document)),
            Err(error) => {
                let _ = std::fs::rename(path, backup_path(path));
                Err(StoreError::Parse {
                    path: path.to_path_buf(),
                    message: error.to_string(),
                })
            }
        }
    }

    /// Пишет конфиг атомарно и сохраняет комментарии: сначала читается текущий
    /// файл (если он есть), затем правится в нём.
    pub fn save(&self, path: &Path) -> Result<(), StoreError> {
        let oversized = format!("файл больше {MAX_CONFIG_BYTES} байт — настройки повреждены");
        let mut document = match read_limited(path, MAX_CONFIG_BYTES, &oversized) {
            Ok(Some(text)) => match text.parse::<DocumentMut>() {
                Ok(document) => document,
                Err(_) => {
                    let _ = std::fs::rename(path, backup_path(path));
                    DocumentMut::new()
                }
            },
            Ok(None) => DocumentMut::new(),
            Err(StoreError::Parse { .. }) => {
                let _ = std::fs::rename(path, backup_path(path));
                DocumentMut::new()
            }
            // Временная ошибка чтения (блокировка файла и т. п.) не должна
            // затирать пользовательские комментарии и неизвестные ключи.
            Err(error) => return Err(error),
        };
        self.patch(&mut document);
        atomic_write(path, document.to_string().as_bytes())
    }

    /// Переносит значения конфигурации в документ.
    fn patch(&self, document: &mut DocumentMut) {
        document["schema_version"] = value(self.schema_version as i64);
        let ui = section_mut(document.as_table_mut(), "ui");
        ui["theme"] = value(self.ui.theme.clone());
        ui["language"] = value(self.ui.language.clone());
        ui["density"] = value(self.ui.density.clone());
        ui["show_eq"] = value(self.ui.show_eq);
        ui["show_playlist"] = value(self.ui.show_playlist);
        ui["energy_saving"] = value(self.ui.energy_saving);
        let playback = section_mut(document.as_table_mut(), "playback");
        playback["volume"] = number(self.playback.volume);
        playback["shuffle"] = value(self.playback.shuffle);
        playback["repeat"] = value(self.playback.repeat.clone());
        playback["resampler"] = value(self.playback.resampler.clone());
        playback["gapless"] = value(self.playback.gapless);
        patch_window(document, "player", self.windows.player);
        patch_window(document, "equalizer", self.windows.equalizer);
        patch_window(document, "playlist", self.windows.playlist);
    }

    /// Читает значения конфигурации из документа.
    fn from_document(document: &DocumentMut) -> Self {
        let mut config = Self::default();
        if let Some(version) = document
            .get("schema_version")
            .and_then(Item::as_integer)
            .and_then(|value| u32::try_from(value).ok())
        {
            config.schema_version = version;
        }
        if let Some(ui) = document.get("ui").and_then(Item::as_table_like) {
            if let Some(theme) = ui.get("theme").and_then(Item::as_str) {
                config.ui.theme = theme.to_owned();
            }
            if let Some(language) = ui.get("language").and_then(Item::as_str) {
                config.ui.language = language.to_owned();
            }
            if let Some(density) = ui.get("density").and_then(Item::as_str) {
                config.ui.density = density.to_owned();
            }
            if let Some(show_eq) = ui.get("show_eq").and_then(Item::as_bool) {
                config.ui.show_eq = show_eq;
            }
            if let Some(show_playlist) = ui.get("show_playlist").and_then(Item::as_bool) {
                config.ui.show_playlist = show_playlist;
            }
            if let Some(energy_saving) = ui.get("energy_saving").and_then(Item::as_bool) {
                config.ui.energy_saving = energy_saving;
            }
        }
        if let Some(playback) = document.get("playback").and_then(Item::as_table_like) {
            // Громкость вне 0.0…1.0 и не-число — значение по умолчанию: файл
            // читается, а не отбрасывается целиком (docs/06-persistence.md, §6).
            if let Some(volume) = playback.get("volume").and_then(number_of)
                && volume.is_finite()
            {
                config.playback.volume = volume.clamp(0.0, 1.0);
            }
            if let Some(shuffle) = playback.get("shuffle").and_then(Item::as_bool) {
                config.playback.shuffle = shuffle;
            }
            if let Some(repeat) = playback.get("repeat").and_then(Item::as_str) {
                // Неизвестное значение — выключенный повтор: файл читается,
                // а не отбрасывается целиком (docs/06-persistence.md, §6).
                if matches!(repeat, "off" | "all" | "one") {
                    config.playback.repeat = repeat.to_owned();
                }
            }
            if let Some(resampler) = playback.get("resampler").and_then(Item::as_str) {
                // Неизвестный режим — качественный ресемплер (ADR-0017).
                if matches!(resampler, "quality" | "fast") {
                    config.playback.resampler = resampler.to_owned();
                }
            }
            if let Some(gapless) = playback.get("gapless").and_then(Item::as_bool) {
                config.playback.gapless = gapless;
            }
        }
        config.windows = WindowsConfig {
            player: read_window(document, "player"),
            equalizer: read_window(document, "equalizer"),
            playlist: read_window(document, "playlist"),
        };
        config
    }
}

/// Записывает геометрию окна в документ.
fn patch_window(document: &mut DocumentMut, name: &str, window: WindowConfig) {
    let windows = section_mut(document.as_table_mut(), "windows");
    let section = section_mut(windows, name);
    if let Some(x) = window.x {
        section["x"] = number(x);
    }
    if let Some(y) = window.y {
        section["y"] = number(y);
    }
    if let Some(w) = window.w {
        section["w"] = number(w);
    }
    if let Some(h) = window.h {
        section["h"] = number(h);
    }
}

/// Секция документа как обычная таблица `[имя]`.
///
/// При авто-создании ключа `toml_edit` делает внутреннюю таблицу, и файл
/// получается одной строкой — править его руками неудобно. Поэтому секции
/// создаются явно, а уже существующие внутренние таблицы переводятся в
/// обычные с сохранением значений.
fn section_mut<'a>(table: &'a mut Table, name: &str) -> &'a mut Table {
    let inline = match table.get(name) {
        Some(Item::Value(value)) => value.as_inline_table().map(|inline| {
            inline
                .iter()
                .map(|(key, value)| (key.to_owned(), value.clone()))
                .collect::<Vec<_>>()
        }),
        _ => None,
    };
    if let Some(entries) = inline {
        let mut section = Table::new();
        for (key, value) in entries {
            section.insert_formatted(&Key::new(key.as_str()), Item::Value(value));
        }
        table.insert_formatted(&Key::new(name), Item::Table(section));
    }
    if !matches!(table.get(name), Some(Item::Table(_))) {
        table.insert_formatted(&Key::new(name), Item::Table(Table::new()));
    }
    table
        .get_mut(name)
        .and_then(Item::as_table_mut)
        .expect("секция только что создана таблицей")
}

/// Читает геометрию окна из документа.
fn read_window(document: &DocumentMut, name: &str) -> WindowConfig {
    let Some(window) = document
        .get("windows")
        .and_then(Item::as_table_like)
        .and_then(|windows| windows.get(name))
        .and_then(Item::as_table_like)
    else {
        return WindowConfig::default();
    };
    WindowConfig {
        x: window
            .get("x")
            .and_then(number_of)
            .filter(|v| v.is_finite()),
        y: window
            .get("y")
            .and_then(number_of)
            .filter(|v| v.is_finite()),
        w: window
            .get("w")
            .and_then(number_of)
            .filter(|v| v.is_finite() && *v > 0.0),
        h: window
            .get("h")
            .and_then(number_of)
            .filter(|v| v.is_finite() && *v > 0.0),
    }
}

/// Значение TOML: целое без дробной части, иначе — дробное.
fn number(raw: f32) -> toml_edit::Item {
    let safe = if raw.is_finite() { raw } else { 0.0 };
    if safe.fract() == 0.0 && safe.abs() < 9_007_199_254_740_992.0 {
        value(safe as i64)
    } else {
        value(safe as f64)
    }
}

/// Число из элемента TOML: и целое, и дробное.
fn number_of(item: &Item) -> Option<f32> {
    match item {
        Item::Value(inner) => inner
            .as_float()
            .or_else(|| inner.as_integer().map(|value| value as f64))
            .map(|value| value as f32),
        _ => None,
    }
}
