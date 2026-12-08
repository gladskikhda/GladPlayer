//! Набор фикстур обязателен: отсутствующий эталон — падение теста (AC M1-5).
//! Пустой или подменённый эталон — тоже падение: проверяется сигнатура
//! контейнера.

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

/// Сигнатура контейнера по расширению эталона.
///
/// Проверки «файл существует» недостаточно: пустой или подменённый файл проходит
/// её. Поэтому набор проверяется ещё и по началу файла — MP3 начинается с тега
/// `ID3`, FLAC — с `fLaC`, OGG — с `OggS`, AAC (ADTS) — с синхрослова
/// `0xFF 0xF1`.
fn expected_magic(name: &str) -> Option<&'static [u8]> {
    if name.ends_with(".mp3") {
        Some(b"ID3")
    } else if name.ends_with(".flac") {
        Some(b"fLaC")
    } else if name.ends_with(".ogg") {
        Some(b"OggS")
    } else if name.ends_with(".aac") {
        Some(&[0xff, 0xf1])
    } else {
        None
    }
}

#[test]
fn reference_fixtures_are_committed() {
    let dir = references_dir();
    for name in fixtures::REFERENCE_FIXTURES {
        let path = dir.join(name);
        assert!(path.exists(), "нет эталона фикстуры: {}", path.display());
        let data = std::fs::read(&path).expect("эталон читается");
        assert!(!data.is_empty(), "эталон фикстуры пуст: {}", path.display());
        let magic = expected_magic(name).expect("известный формат эталона");
        assert!(
            data.starts_with(magic),
            "эталон фикстуры начинается не с сигнатуры {:?}: {}",
            magic,
            path.display()
        );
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
