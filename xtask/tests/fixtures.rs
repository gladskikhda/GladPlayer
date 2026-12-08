//! Набор фикстур обязателен: отсутствующий эталон — падение теста (AC M1-5).

use std::path::PathBuf;

use xtask::fixtures;
use xtask::workspace_root;

/// Каталог с закоммиченными эталонами.
fn references_dir() -> PathBuf {
    workspace_root().join("audio/tests/fixtures/binaries")
}

/// Каталог для собранного набора.
fn generated_dir() -> PathBuf {
    workspace_root().join("target/fixtures-test")
}

#[test]
fn reference_fixtures_are_committed() {
    let dir = references_dir();
    for name in fixtures::REFERENCE_FIXTURES {
        let path = dir.join(name);
        assert!(path.exists(), "нет эталона фикстуры: {}", path.display());
    }
}

#[test]
fn generated_set_is_complete() {
    let dir = generated_dir();
    let files = fixtures::generate(&dir, &references_dir()).expect("набор собран");
    assert_eq!(
        files.len(),
        fixtures::WAV_FIXTURES.len() + fixtures::REFERENCE_FIXTURES.len()
    );
    for file in &files {
        assert!(file.exists(), "нет файла набора: {}", file.display());
    }
}

#[test]
fn missing_reference_is_an_error() {
    let dir = generated_dir();
    let empty = generated_dir().join("empty");
    let err = fixtures::generate(&dir, &empty).expect_err("эталона нет — ошибка");
    assert!(
        err.to_string().contains("нет эталона фикстуры"),
        "неожиданная ошибка: {err}"
    );
}
