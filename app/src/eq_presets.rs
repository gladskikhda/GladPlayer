//! Пресеты эквалайзера: встроенные кривые, операции выбора/сохранения/удаления
//! и фоновая запись пользовательских пресетов (INV-4).
//!
//! Политика и состояние — в `app::state`; здесь чистые функции без UI.
//! Формат файла — `docs/06-persistence.md` §4.1 и ADR-0024.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;

use gladplayer_audio::BAND_COUNT;
use gladplayer_store::eq_presets::{
    self as store_presets, MAX_NAME_CHARS, MAX_PRESETS, PresetEntry,
};

use crate::session::SaveOutcome;

/// Имя плоского встроенного пресета.
pub const FLAT_PRESET: &str = "Flat";

/// Встроенный пресет (`docs/superpowers/specs/2026-12-18-m3-3-eq-presets-design.md`, D1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuiltinPreset {
    /// Каноническое имя (одно для ru и en).
    pub name: &'static str,
    /// Preamp, дБ.
    pub preamp_db: f32,
    /// Усиление десяти полос, дБ.
    pub bands: [f32; BAND_COUNT],
}

/// Встроенные пресеты в порядке `docs/02-ui-spec.md` §7 (D1).
static BUILTINS: [BuiltinPreset; 8] = [
    BuiltinPreset {
        name: FLAT_PRESET,
        preamp_db: 0.0,
        bands: [0.0; BAND_COUNT],
    },
    BuiltinPreset {
        name: "Rock",
        preamp_db: 0.0,
        bands: [4.0, 3.0, 2.0, 0.5, -1.0, -1.5, -0.5, 1.0, 1.5, 2.0],
    },
    BuiltinPreset {
        name: "Pop",
        preamp_db: 0.0,
        bands: [-1.0, 1.0, 2.5, 3.5, 3.0, 1.5, 0.5, -0.5, -1.0, -1.5],
    },
    BuiltinPreset {
        name: "Jazz",
        preamp_db: 0.0,
        bands: [3.0, 2.0, 1.0, 0.5, -0.5, -1.0, 0.0, 1.0, 1.5, 2.0],
    },
    BuiltinPreset {
        name: "Classical",
        preamp_db: 0.0,
        bands: [3.0, 2.0, 0.5, 0.0, 0.0, 0.0, -1.0, 0.0, 1.0, 1.5],
    },
    BuiltinPreset {
        name: "Vocal",
        preamp_db: 0.0,
        bands: [-3.0, -2.0, -0.5, 2.0, 4.0, 4.0, 2.5, 0.0, -1.0, -1.5],
    },
    BuiltinPreset {
        name: "Bass Boost",
        preamp_db: -2.0,
        bands: [6.0, 5.0, 4.0, 2.5, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    },
    BuiltinPreset {
        name: "Treble Boost",
        preamp_db: -2.0,
        bands: [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.5, 4.0, 5.0, 5.5],
    },
];

/// Встроенные пресеты в порядке меню.
pub fn builtin_presets() -> &'static [BuiltinPreset] {
    &BUILTINS
}

/// Пользовательский пресет.
#[derive(Clone, Debug, PartialEq)]
pub struct CustomPreset {
    /// Имя пресета.
    pub name: String,
    /// Preamp, дБ.
    pub preamp_db: f32,
    /// Усиление десяти полос, дБ.
    pub bands: [f32; BAND_COUNT],
}

/// Ошибка имени пресета (D5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetNameError {
    /// Пустое имя или одни пробелы.
    Empty,
    /// Длиннее [`MAX_NAME_CHARS`] символов.
    TooLong,
    /// Совпадает с встроенным пресетом.
    Builtin,
    /// Достигнут предел [`MAX_PRESETS`] новых пресетов.
    Limit,
}

/// Занято ли имя встроенным пресетом (без учёта регистра).
pub fn is_reserved_name(name: &str) -> bool {
    builtin_presets()
        .iter()
        .any(|preset| preset.name.eq_ignore_ascii_case(name))
}

/// Найти встроенный пресет по каноническому имени.
pub fn find_builtin(name: &str) -> Option<&'static BuiltinPreset> {
    builtin_presets().iter().find(|preset| preset.name == name)
}

/// Проверить и нормализовать имя пресета: trim, длина, занятость.
pub fn validate_preset_name(raw: &str) -> Result<String, PresetNameError> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(PresetNameError::Empty);
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(PresetNameError::TooLong);
    }
    if is_reserved_name(name) {
        return Err(PresetNameError::Builtin);
    }
    Ok(name.to_owned())
}

/// Создать или перезаписать пользовательский пресет.
///
/// Имя существующего пресета ищется без учёта регистра; при перезаписи
/// сохраняется введённое (обрезанное) имя. Новое имя сверх лимита —
/// [`PresetNameError::Limit`].
pub fn upsert_custom_preset(
    custom: &mut Vec<CustomPreset>,
    raw_name: &str,
    preamp_db: f32,
    bands: [f32; BAND_COUNT],
) -> Result<String, PresetNameError> {
    let name = validate_preset_name(raw_name)?;
    if let Some(existing) = custom
        .iter_mut()
        .find(|preset| preset.name.to_lowercase() == name.to_lowercase())
    {
        existing.name = name.clone();
        existing.preamp_db = preamp_db;
        existing.bands = bands;
        return Ok(name);
    }
    if custom.len() >= MAX_PRESETS {
        return Err(PresetNameError::Limit);
    }
    custom.push(CustomPreset {
        name: name.clone(),
        preamp_db,
        bands,
    });
    Ok(name)
}

/// Удалить пользовательский пресет по точному имени.
pub fn remove_custom_preset(custom: &mut Vec<CustomPreset>, name: &str) -> bool {
    let Some(index) = custom.iter().position(|preset| preset.name == name) else {
        return false;
    };
    custom.remove(index);
    true
}

/// Значения пресета по имени: `(preamp_db, bands)`.
pub fn preset_values(name: &str, custom: &[CustomPreset]) -> Option<(f32, [f32; BAND_COUNT])> {
    if let Some(preset) = find_builtin(name) {
        return Some((preset.preamp_db, preset.bands));
    }
    custom
        .iter()
        .find(|preset| preset.name == name)
        .map(|preset| (preset.preamp_db, preset.bands))
}

/// Совпадают ли значения с определением пресета (D7).
pub fn values_match(
    name: &str,
    preamp_db: f32,
    bands: &[f32; BAND_COUNT],
    custom: &[CustomPreset],
) -> bool {
    let Some((expected_preamp, expected_bands)) = preset_values(name, custom) else {
        return false;
    };
    preamp_db == expected_preamp && *bands == expected_bands
}

/// Загрузить пользовательские пресеты из `eq_presets.json`.
///
/// Ошибка чтения — предупреждение в лог и пустой список: битый файл не
/// должен мешать запуску (D3). Имена встроенных пресетов отбрасываются.
pub fn load_custom_presets() -> Vec<CustomPreset> {
    let Some(path) = gladplayer_store::paths::presets_file() else {
        return Vec::new();
    };
    load_custom_presets_from(&path)
}

/// Прочитать пользовательские пресеты из указанного файла.
pub fn load_custom_presets_from(path: &Path) -> Vec<CustomPreset> {
    let entries = match store_presets::load_presets(path) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::warn!(%error, "пользовательские пресеты не прочитаны — список пуст");
            return Vec::new();
        }
    };
    entries
        .into_iter()
        .filter(|entry| !is_reserved_name(&entry.name))
        .map(|entry| CustomPreset {
            name: entry.name,
            preamp_db: entry.preamp,
            bands: std::array::from_fn(|index| entry.bands.get(index).copied().unwrap_or(0.0)),
        })
        .collect()
}

/// Команда потоку записи пресетов.
enum Command {
    /// Записать снимок пользовательских пресетов.
    Save(Vec<CustomPreset>),
}

/// Поток записи пользовательских пресетов `eq_presets.json`.
///
/// Устроен как `SessionWriter`: UI-поток только отправляет снимок, диск
/// трогает отдельный поток (INV-4).
#[derive(Debug)]
pub struct PresetWriter {
    /// Очередь команд потоку записи; `None` — поток закрыт.
    commands: Option<Sender<Command>>,
    /// Результаты записи.
    results: Receiver<Result<(), String>>,
    /// Поток записи; `None` — поток не запустился.
    handle: Option<JoinHandle<()>>,
}

impl PresetWriter {
    /// Запустить поток записи пресетов.
    ///
    /// `path` — `None`, если каталог конфигурации недоступен: тогда пресеты
    /// не сохраняются, но приложение работает.
    pub fn new(path: Option<PathBuf>) -> Self {
        Self::with_wake(path, None)
    }

    /// Запустить поток записи пресетов с пробуждением UI после записи.
    pub fn with_wake(path: Option<PathBuf>, wake: Option<eframe::egui::Context>) -> Self {
        let (commands, receiver) = mpsc::channel();
        let (results_sender, results) = mpsc::channel();
        let handle = path.and_then(|path| {
            std::thread::Builder::new()
                .name("preset-writer".to_owned())
                .spawn(move || writer(path, receiver, results_sender, wake))
                .ok()
        });
        Self {
            commands: Some(commands),
            results,
            handle,
        }
    }

    /// Отправить снимок пресетов на запись, не дожидаясь диска (INV-4).
    pub fn submit(&self, presets: Vec<CustomPreset>) {
        let Some(commands) = &self.commands else {
            return;
        };
        let _ = commands.send(Command::Save(presets));
    }

    /// Забрать результат последней записи: `None` — результата ещё нет.
    pub fn poll(&self) -> Option<SaveOutcome> {
        match self.results.try_recv() {
            Ok(Ok(())) => Some(SaveOutcome::Written),
            Ok(Err(message)) => Some(SaveOutcome::Failed(message)),
            Err(_) => None,
        }
    }
}

impl Drop for PresetWriter {
    fn drop(&mut self) {
        // Очередь закрыта — поток записи дописывает отправленное и выходит.
        self.commands = None;
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Поток записи: команды из очереди, файл — на диске.
fn writer(
    path: PathBuf,
    commands: Receiver<Command>,
    results: Sender<Result<(), String>>,
    wake: Option<eframe::egui::Context>,
) {
    while let Ok(Command::Save(presets)) = commands.recv() {
        let outcome = write(&path, &presets);
        if results.send(outcome).is_err() {
            // Приложение закрылось: результат никому не нужен.
            break;
        }
        if let Some(ctx) = &wake {
            ctx.request_repaint();
        }
    }
}

/// Записать снимок пресетов в файл.
fn write(path: &Path, presets: &[CustomPreset]) -> Result<(), String> {
    let entries: Vec<PresetEntry> = presets
        .iter()
        .map(|preset| PresetEntry {
            name: preset.name.clone(),
            preamp: preset.preamp_db,
            bands: preset.bands.to_vec(),
        })
        .collect();
    store_presets::save_presets(path, &entries).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_follow_spec_order_and_curves() {
        let names: Vec<&str> = builtin_presets().iter().map(|preset| preset.name).collect();
        assert_eq!(
            names,
            [
                "Flat",
                "Rock",
                "Pop",
                "Jazz",
                "Classical",
                "Vocal",
                "Bass Boost",
                "Treble Boost"
            ]
        );
        let rock = find_builtin("Rock").expect("Rock есть");
        assert_eq!(rock.preamp_db, 0.0);
        assert_eq!(
            rock.bands,
            [4.0, 3.0, 2.0, 0.5, -1.0, -1.5, -0.5, 1.0, 1.5, 2.0]
        );
        let bass = find_builtin("Bass Boost").expect("Bass Boost есть");
        assert_eq!(bass.preamp_db, -2.0);
        assert_eq!(
            bass.bands,
            [6.0, 5.0, 4.0, 2.5, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]
        );
        assert_eq!(find_builtin("rock"), None, "имя каноническое");
    }

    #[test]
    fn a_name_is_trimmed_and_validated() {
        assert_eq!(
            validate_preset_name("  My Bass  "),
            Ok("My Bass".to_owned())
        );
        assert_eq!(validate_preset_name("   "), Err(PresetNameError::Empty));
        assert_eq!(
            validate_preset_name(&"я".repeat(MAX_NAME_CHARS + 1)),
            Err(PresetNameError::TooLong)
        );
        assert_eq!(validate_preset_name("rock"), Err(PresetNameError::Builtin));
        assert_eq!(
            validate_preset_name(&"я".repeat(MAX_NAME_CHARS)),
            Ok("я".repeat(MAX_NAME_CHARS))
        );
    }

    #[test]
    fn upsert_overwrites_existing_case_insensitively() {
        let mut custom = Vec::new();
        let name = upsert_custom_preset(&mut custom, "My Bass", 0.0, [1.0; BAND_COUNT])
            .expect("пресет создаётся");
        assert_eq!(name, "My Bass");

        let name = upsert_custom_preset(&mut custom, "  my bass ", 2.0, [3.0; BAND_COUNT])
            .expect("пресет перезаписывается");
        assert_eq!(name, "my bass");
        assert_eq!(custom.len(), 1);
        assert_eq!(custom[0].name, "my bass");
        assert_eq!(custom[0].preamp_db, 2.0);
        assert_eq!(custom[0].bands, [3.0; BAND_COUNT]);
    }

    #[test]
    fn upsert_rejects_the_101st_new_name_but_allows_overwrite() {
        let mut custom: Vec<CustomPreset> = (0..MAX_PRESETS)
            .map(|index| CustomPreset {
                name: format!("Пресет {index}"),
                preamp_db: 0.0,
                bands: [0.0; BAND_COUNT],
            })
            .collect();

        assert_eq!(
            upsert_custom_preset(&mut custom, "Новый", 0.0, [0.0; BAND_COUNT]),
            Err(PresetNameError::Limit)
        );
        assert_eq!(custom.len(), MAX_PRESETS);

        assert_eq!(
            upsert_custom_preset(&mut custom, "пресет 0", 1.0, [2.0; BAND_COUNT]),
            Ok("пресет 0".to_owned())
        );
        assert_eq!(custom.len(), MAX_PRESETS);
        assert_eq!(custom[0].preamp_db, 1.0);
    }

    #[test]
    fn delete_removes_exact_name_only() {
        let mut custom = vec![CustomPreset {
            name: "My Bass".to_owned(),
            preamp_db: 0.0,
            bands: [0.0; BAND_COUNT],
        }];

        assert!(!remove_custom_preset(&mut custom, "my bass"));
        assert_eq!(custom.len(), 1);
        assert!(remove_custom_preset(&mut custom, "My Bass"));
        assert!(custom.is_empty());
    }

    #[test]
    fn values_match_respects_both_preamp_and_bands() {
        let rock = find_builtin("Rock").expect("Rock есть");
        assert!(values_match("Rock", rock.preamp_db, &rock.bands, &[]));
        assert!(!values_match(
            "Rock",
            rock.preamp_db + 0.5,
            &rock.bands,
            &[]
        ));
        let mut bands = rock.bands;
        bands[4] += 0.5;
        assert!(!values_match("Rock", rock.preamp_db, &bands, &[]));
        assert!(!values_match("Нет такого", 0.0, &[0.0; BAND_COUNT], &[]));

        let custom = vec![CustomPreset {
            name: "Свой".to_owned(),
            preamp_db: -1.0,
            bands: [1.0; BAND_COUNT],
        }];
        assert!(values_match("Свой", -1.0, &[1.0; BAND_COUNT], &custom));
        assert!(!values_match("Свой", -1.0, &[2.0; BAND_COUNT], &custom));
    }
}
