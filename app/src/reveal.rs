//! Показать файл в системном файловом менеджере (D2, INV-4).
//!
//! Запуск — в фоновом потоке: UI-поток не ждёт ни диск, ни процесс (INV-4).
//! Ошибка запуска — `warn`, без паник.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Команда показа файла: программа и аргументы.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevealCommand {
    /// Исполняемый файл.
    pub program: String,
    /// Аргументы.
    pub args: Vec<String>,
}

/// Команда показа файла в папке для текущей ОС (D2).
///
/// Windows — `explorer /select, "<путь>"` (ключ и путь — отдельными
/// аргументами: `/select,<путь>` одним аргументом при пробелах в пути
/// `Command` заключает в кавычки целиком, и Explorer не видит ключ,
/// открывая «Документы»), macOS — `open -R <путь>`, Linux — `xdg-open <каталог>`.
pub fn command_for(path: &Path) -> RevealCommand {
    match std::env::consts::OS {
        "windows" => RevealCommand {
            program: "explorer".to_owned(),
            args: vec!["/select,".to_owned(), path.display().to_string()],
        },
        "macos" => RevealCommand {
            program: "open".to_owned(),
            args: vec!["-R".to_owned(), safe_unix_arg(path)],
        },
        _ => {
            // Относительный файл без каталога (`song.mp3`) имеет `parent() == ""`:
            // открываем текущий каталог `.`, а не сам файл в стороннем плеере.
            let folder = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            RevealCommand {
                program: "xdg-open".to_owned(),
                args: vec![safe_unix_arg(folder)],
            }
        }
    }
}

/// Защитить относительный путь, начинающийся с `-`, чтобы `open`/`xdg-open`
/// не приняли его за флаг командной строки.
fn safe_unix_arg(path: &Path) -> String {
    let text = path.display().to_string();
    if text.starts_with('-') {
        format!("./{text}")
    } else {
        text
    }
}

/// Открыть файл в системном файловом менеджере в фоновом потоке (INV-4).
pub fn spawn_reveal(path: &Path) {
    let command = command_for(path);
    let path: PathBuf = path.to_path_buf();
    let spawned = std::thread::Builder::new()
        .name("reveal".to_owned())
        .spawn(move || run(&command, &path));
    if let Err(error) = spawned {
        tracing::warn!("не удалось запустить поток показа файла: {error}");
    }
}

/// Запустить команду в фоновом потоке и записать ошибку в лог.
fn run(command: &RevealCommand, path: &Path) {
    match Command::new(&command.program).args(&command.args).status() {
        Ok(status) if !status.success() => {
            // На Windows `explorer.exe /select,` всегда возвращает код 1 даже
            // при успешном открытии папки — не засоряем лог ложным `warn!`.
            if cfg!(windows) && status.code() == Some(1) {
                return;
            }
            tracing::warn!(
                "показ файла завершился с ошибкой: {} ({status})",
                path.display()
            );
        }
        Ok(_) => {}
        Err(error) => {
            tracing::warn!(
                "не удалось показать файл в папке: {}: {error}",
                path.display()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_matches_the_platform() {
        let path = Path::new("/music/album/track.mp3");
        let command = command_for(path);
        if cfg!(windows) {
            assert_eq!(command.program, "explorer");
            assert_eq!(command.args, vec!["/select,", "/music/album/track.mp3"]);
        } else if cfg!(target_os = "macos") {
            assert_eq!(command.program, "open");
            assert_eq!(command.args, vec!["-R", "/music/album/track.mp3"]);
        } else {
            assert_eq!(command.program, "xdg-open");
            assert_eq!(command.args, vec!["/music/album"]);
        }
    }

    #[test]
    fn linux_command_opens_the_parent_folder() {
        if !cfg!(all(not(windows), not(target_os = "macos"))) {
            return;
        }
        let command = command_for(Path::new("/music/track.mp3"));
        assert_eq!(command.args, vec!["/music"]);
    }
}
