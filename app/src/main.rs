//! Точка входа GladPlayer.
//!
//! Здесь запускается цикл событий и поднимаются окна
//! (см. `docs/03-architecture.md`, §2 и §6).
//!
//! Аргументы командной строки (`docs/05-playlist.md`, §2):
//! `slate file.mp3` — очистить список и играть; `slate --append file.mp3` —
//! добавить файл к текущему списку и продолжить.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Instant;

use anyhow::Result;
use tracing_subscriber::EnvFilter;

use gladplayer_app::brand;
use gladplayer_app::state::{self, Startup};
use gladplayer_app::window::{self, PlayerApp};
use gladplayer_store::Config;

fn main() -> Result<()> {
    // Момент старта фиксируется первым действием: по нему `StartupProbe`
    // считает время до первого кадра (M5-1, D1).
    let started = Instant::now();

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    tracing::info!(
        app = brand::APP_NAME,
        version = brand::APP_VERSION,
        "старт приложения"
    );

    // Файлы командной строки. Состояние создаётся внутри окна, поэтому
    // запрос передаётся заранее (`app/src/state.rs`).
    let startup = parse_args(std::env::args_os().skip(1));
    if !startup.files.is_empty() {
        tracing::info!(files = startup.files.len(), "файлы из командной строки");
        state::set_startup(startup);
    }

    let (config, config_path) = load_config();

    eframe::run_native(
        brand::APP_NAME,
        window::native_options(config.windows.player),
        Box::new(|cc| Ok(Box::new(PlayerApp::new(cc, config, config_path, started)))),
    )
    .map_err(Into::into)
}

/// Разобрать аргументы командной строки.
///
/// `slate file.mp3` — очистить список и играть; `slate --append file.mp3` —
/// добавить к текущему списку и продолжить. Разбор свой, без новых
/// зависимостей (INV-7).
fn parse_args<I: Iterator<Item = OsString>>(args: I) -> Startup {
    let mut replace = true;
    let mut files = Vec::new();
    let mut only_paths = false;
    for arg in args {
        let text = arg.to_string_lossy().into_owned();
        if only_paths {
            push_path(&mut files, arg);
            continue;
        }
        match text.as_str() {
            "--append" => replace = false,
            // Всё после «--» — пути: так имя файла, начинающееся с «--», не
            // путается с параметром.
            "--" => only_paths = true,
            _ if text.starts_with("--") => {
                tracing::warn!("неизвестный параметр: {text}");
            }
            _ => push_path(&mut files, arg),
        }
    }
    Startup { replace, files }
}

/// Добавить путь из аргумента в список файлов.
///
/// Обрамляющие кавычки убираются: в именах файлов Windows их быть не может,
/// значит пара кавычек — перенос из командной строки, а не часть имени
/// (`docs/05-playlist.md`, §2).
fn push_path(files: &mut Vec<PathBuf>, arg: OsString) {
    let path = match arg.to_str() {
        Some(text) => {
            // Снимаем только парные внешние кавычки переноса из командной
            // строки (Windows); одиночная кавычка в имени файла на Unix не
            // трогается.
            let trimmed = text
                .strip_prefix('"')
                .and_then(|inner| inner.strip_suffix('"'))
                .unwrap_or(text);
            if trimmed.is_empty() {
                return;
            }
            PathBuf::from(trimmed)
        }
        None => PathBuf::from(arg),
    };
    files.push(path);
}

/// Прочитать конфигурацию.
///
/// Отсутствующий файл — значения по умолчанию, битый — тоже значения по
/// умолчанию и предупреждение в лог: приложение обязано запуститься
/// (docs/08-quality.md, §5).
fn load_config() -> (Config, Option<PathBuf>) {
    let Some(path) = gladplayer_store::paths::config_file() else {
        tracing::warn!("каталог конфигурации недоступен — настройки не сохраняются");
        return (Config::default(), None);
    };
    match Config::load(&path) {
        Ok(config) => (config, Some(path)),
        Err(error) => {
            tracing::warn!(%error, "конфигурация не прочитана — берём значения по умолчанию");
            (Config::default(), Some(path))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Аргументы командной строки из строк.
    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    /// Файл без параметров: список очищается, файл играет.
    #[test]
    fn a_file_replaces_the_playlist() {
        let startup = parse_args(args(&["/music/one.mp3"]).into_iter());

        assert!(startup.replace);
        assert_eq!(startup.files, vec![PathBuf::from("/music/one.mp3")]);
    }

    /// `--append`: файл добавляется к текущему списку.
    #[test]
    fn append_adds_to_the_playlist() {
        let startup = parse_args(args(&["--append", "/music/one.mp3"]).into_iter());

        assert!(!startup.replace);
        assert_eq!(startup.files, vec![PathBuf::from("/music/one.mp3")]);
    }

    /// Несколько файлов: порядок сохраняется.
    #[test]
    fn several_files_keep_their_order() {
        let startup = parse_args(args(&["one.mp3", "two.mp3"]).into_iter());

        assert_eq!(
            startup.files,
            vec![PathBuf::from("one.mp3"), PathBuf::from("two.mp3")]
        );
    }

    /// Путь Windows с пробелами и кавычками: кавычки убираются, пробелы
    /// остаются частью пути.
    #[test]
    fn a_quoted_windows_path_loses_its_quotes() {
        let startup = parse_args(args(&["\"C:\\My Music\\one.mp3\""]).into_iter());

        assert_eq!(startup.files, vec![PathBuf::from("C:\\My Music\\one.mp3")]);
    }

    /// Всё после «--» — пути: имя файла не путается с параметром.
    #[test]
    fn double_dash_ends_the_options() {
        let startup = parse_args(args(&["--", "--append"]).into_iter());

        assert_eq!(startup.files, vec![PathBuf::from("--append")]);
    }

    /// Неизвестный параметр пропускается, файлы рядом — принимаются.
    #[test]
    fn an_unknown_option_is_skipped() {
        let startup = parse_args(args(&["--unknown", "one.mp3"]).into_iter());

        assert_eq!(startup.files, vec![PathBuf::from("one.mp3")]);
    }

    /// Без аргументов: список пуст, ничего не играет.
    #[test]
    fn no_arguments_mean_no_files() {
        let startup = parse_args(args(&[]).into_iter());

        assert!(startup.files.is_empty());
    }
}
