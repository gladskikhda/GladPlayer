//! Служебные команды разработки GladPlayer.
//!
//! Крейт-библиотека: команды доступны и как `cargo run -p xtask -- <команда>`,
//! и из интеграционных тестов.

use std::path::{Path, PathBuf};

pub mod bench_report;
pub mod bench_start;
pub mod fixtures;
pub mod lint_i18n;
pub mod lint_tokens;
pub mod package;
pub mod plan_check;

/// Корень workspace: ближайший каталог вверх с секцией `[workspace]`.
pub fn workspace_root() -> PathBuf {
    let mut dir: &Path = Path::new(env!("CARGO_MANIFEST_DIR"));
    loop {
        let manifest = dir.join("Cargo.toml");
        if let Ok(text) = std::fs::read_to_string(&manifest)
            && text.contains("[workspace]")
        {
            return dir.to_path_buf();
        }
        match dir.parent() {
            Some(parent) => dir = parent,
            None => return PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        }
    }
}
