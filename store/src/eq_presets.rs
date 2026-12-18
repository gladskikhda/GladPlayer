//! Пользовательские пресеты эквалайзера: `eq_presets.json`
//! (`docs/06-persistence.md`, §4.1; ADR-0024).
//!
//! Запись атомарная: `<file>.tmp` → `fsync` → `rename` (§5). Битый файл,
//! неверная схема или файл больше 1 МБ откладываются в `eq_presets.json.bak`,
//! а вызывающий получает ошибку и решает сам, что делать: приложение обязано
//! запуститься с пустым списком пресетов.

use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::StoreError;

/// Версия схемы `eq_presets.json` (ADR-0024).
pub const EQ_PRESETS_SCHEMA_VERSION: u32 = 1;

/// Максимальное число пользовательских пресетов.
pub const MAX_PRESETS: usize = 100;

/// Максимальная длина имени пресета в символах.
pub const MAX_NAME_CHARS: usize = 64;

/// Максимальный размер файла: больше — файл повреждён.
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

/// Число полос эквалайзера (`docs/06-persistence.md`, §4.1).
const BAND_COUNT: usize = 10;

/// Предел усиления preamp и полос, дБ.
const RANGE_DB: f32 = 20.0;

/// Пресет эквалайзера в файле (ADR-0024).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PresetEntry {
    /// Имя пресета.
    pub name: String,
    /// Preamp, дБ.
    pub preamp: f32,
    /// Усиление полос, дБ.
    #[serde(default)]
    pub bands: Vec<f32>,
}

/// Файл `eq_presets.json` для чтения и записи.
#[derive(Serialize, Deserialize)]
struct PresetFile {
    /// Версия схемы файла.
    schema_version: u32,
    /// Пользовательские пресеты.
    #[serde(default)]
    presets: Vec<PresetEntry>,
}

/// Прочитать пользовательские пресеты.
///
/// Отсутствующий файл — пустой список. Битый файл (в том числе слишком
/// большой) или неизвестная версия схемы откладываются в `.bak`, а
/// вызывающий получает ошибку и продолжает с пустым списком.
pub fn load_presets(path: &Path) -> Result<Vec<PresetEntry>, StoreError> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // Файла нет — пресетов ещё не сохраняли.
            return Ok(Vec::new());
        }
        Err(error) => {
            return Err(StoreError::Read {
                path: path.to_path_buf(),
                message: error.to_string(),
            });
        }
    };
    if metadata.len() > MAX_FILE_BYTES {
        backup(path);
        return Err(StoreError::Parse {
            path: path.to_path_buf(),
            message: format!("файл больше {MAX_FILE_BYTES} байт — пресеты повреждены"),
        });
    }
    let text = std::fs::read_to_string(path).map_err(|error| StoreError::Read {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    let file: PresetFile = match serde_json::from_str(&text) {
        Ok(file) => file,
        Err(error) => {
            backup(path);
            return Err(StoreError::Parse {
                path: path.to_path_buf(),
                message: error.to_string(),
            });
        }
    };
    if file.schema_version != EQ_PRESETS_SCHEMA_VERSION {
        backup(path);
        return Err(StoreError::Parse {
            path: path.to_path_buf(),
            message: format!("неизвестная версия схемы {}", file.schema_version),
        });
    }
    Ok(normalize(file.presets))
}

/// Записать пользовательские пресеты атомарно.
///
/// Список больше [`MAX_PRESETS`] не пишется: это ошибка записи, а не молчаливая
/// обрезка — в диалоге создания лимит проверяется заранее.
pub fn save_presets(path: &Path, presets: &[PresetEntry]) -> Result<(), StoreError> {
    if presets.len() > MAX_PRESETS {
        return Err(StoreError::Write {
            path: path.to_path_buf(),
            message: format!("пресетов больше {MAX_PRESETS}"),
        });
    }
    let file = PresetFile {
        schema_version: EQ_PRESETS_SCHEMA_VERSION,
        presets: normalize(presets.to_vec()),
    };
    let bytes = serde_json::to_vec(&file).map_err(|error| StoreError::Write {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| StoreError::Write {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
    }

    let temporary = path.with_extension("json.tmp");
    {
        let mut file = std::fs::File::create(&temporary).map_err(|error| StoreError::Write {
            path: temporary.clone(),
            message: error.to_string(),
        })?;
        file.write_all(&bytes).map_err(|error| StoreError::Write {
            path: temporary.clone(),
            message: error.to_string(),
        })?;
        file.sync_all().map_err(|error| StoreError::Write {
            path: temporary.clone(),
            message: error.to_string(),
        })?;
    }
    std::fs::rename(&temporary, path).map_err(|error| StoreError::Write {
        path: path.to_path_buf(),
        message: error.to_string(),
    })
}

/// Отложить повреждённый файл: `eq_presets.json` → `eq_presets.json.bak`.
fn backup(path: &Path) {
    let _ = std::fs::rename(path, path.with_extension("json.bak"));
}

/// Нормализовать список пресетов: имена, полосы, дубликаты и лимит.
fn normalize(presets: Vec<PresetEntry>) -> Vec<PresetEntry> {
    let mut result: Vec<PresetEntry> = Vec::with_capacity(presets.len().min(MAX_PRESETS));
    for mut preset in presets {
        preset.name = preset.name.trim().to_owned();
        if preset.name.is_empty() || preset.name.chars().count() > MAX_NAME_CHARS {
            continue;
        }
        let lowered = preset.name.to_lowercase();
        if result
            .iter()
            .any(|entry| entry.name.to_lowercase() == lowered)
        {
            continue;
        }
        preset.preamp = normalized_db(preset.preamp);
        preset.bands = normalized_bands(preset.bands);
        result.push(preset);
        if result.len() >= MAX_PRESETS {
            break;
        }
    }
    result
}

/// Усиление в пределах ±20 дБ; не-конечное значение — ноль.
fn normalized_db(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-RANGE_DB, RANGE_DB)
    } else {
        0.0
    }
}

/// Ровно десять полос в пределах ±20 дБ; недостающие — нули.
fn normalized_bands(bands: Vec<f32>) -> Vec<f32> {
    (0..BAND_COUNT)
        .map(|index| normalized_db(bands.get(index).copied().unwrap_or(0.0)))
        .collect()
}
