//! Вспомогательные операции чтения и атомарной записи файлов конфигурации.
//!
//! Гарантируют:
//! - атомарную замену через уникальный временный файл в том же каталоге
//!   (`create_new` → `write_all` → `sync_all` → `rename` → `fsync` каталога
//!   на Unix) с удалением временного файла при ошибке;
//! - чтение с жёстким ограничением размера на открытом дескрипторе без гонки
//!   между проверкой `metadata` и чтением.

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::config::StoreError;

/// Счётчик временных файлов в процессе: исключает коллизии между потоками.
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Число попыток подобрать свободное имя временного файла.
const TEMP_ATTEMPTS: usize = 16;

/// Имя резервной копии повреждённого файла: `<имя>.bak`.
pub(crate) fn backup_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(OsString::from)
        .unwrap_or_else(|| OsString::from("store"));
    name.push(".bak");
    path.with_file_name(name)
}

/// Прочитать текстовый файл с ограничением размера `max_bytes`.
///
/// Возвращает `Ok(None)`, если файла нет. Ошибку превышения размера или
/// невалидного UTF-8 возвращает как [`StoreError::Parse`].
pub(crate) fn read_limited(
    path: &Path,
    max_bytes: u64,
    oversized_message: &str,
) -> Result<Option<String>, StoreError> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(StoreError::Read {
                path: path.to_path_buf(),
                message: error.to_string(),
            });
        }
    };
    let metadata = file.metadata().map_err(|error| StoreError::Read {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    if !metadata.is_file() {
        return Err(StoreError::Read {
            path: path.to_path_buf(),
            message: "цель не является обычным файлом".to_owned(),
        });
    }
    if metadata.len() > max_bytes {
        return Err(StoreError::Parse {
            path: path.to_path_buf(),
            message: oversized_message.to_owned(),
        });
    }
    let mut bytes = Vec::with_capacity(metadata.len().min(max_bytes) as usize);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| StoreError::Read {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
    if bytes.len() as u64 > max_bytes {
        return Err(StoreError::Parse {
            path: path.to_path_buf(),
            message: oversized_message.to_owned(),
        });
    }
    let text = String::from_utf8(bytes).map_err(|error| StoreError::Parse {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    Ok(Some(text))
}

/// Атомарно записать байты в `path` через уникальный временный файл.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| StoreError::Write {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
    }

    let (temporary, mut file) = create_temp_file(path)?;
    let write_result = (|| -> std::io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    drop(file);

    if let Err(error) = write_result {
        let _ = std::fs::remove_file(&temporary);
        return Err(StoreError::Write {
            path: temporary,
            message: error.to_string(),
        });
    }

    if let Err(error) = std::fs::rename(&temporary, path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(StoreError::Write {
            path: path.to_path_buf(),
            message: error.to_string(),
        });
    }

    sync_parent_dir(path);
    Ok(())
}

/// Создать уникальный временный файл рядом с `path`.
fn create_temp_file(path: &Path) -> Result<(PathBuf, File), StoreError> {
    let base = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "store".to_owned());
    let pid = std::process::id();

    for _ in 0..TEMP_ATTEMPTS {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = path.with_file_name(format!(".{base}.{pid:x}.{seq:x}.tmp"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(StoreError::Write {
                    path: candidate,
                    message: error.to_string(),
                });
            }
        }
    }

    Err(StoreError::Write {
        path: path.to_path_buf(),
        message: "не удалось создать уникальный временный файл".to_owned(),
    })
}

/// Синхронизировать родительский каталог после `rename` на Unix.
#[cfg(unix)]
fn sync_parent_dir(path: &Path) {
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if let Ok(dir) = File::open(parent) {
        let _ = dir.sync_all();
    }
}

#[cfg(not(unix))]
fn sync_parent_dir(_path: &Path) {}
