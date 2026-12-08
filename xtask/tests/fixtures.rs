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

/// Ожидаемая сигнатура контейнера по расширению эталона.
///
/// Проверки «файл существует» недостаточно: пустой или подменённый файл проходит
/// её. Поэтому набор проверяется ещё и по началу файла — MP3 начинается с тега
/// `ID3`, FLAC — с `fLaC`, OGG — с `OggS`, AAC (ADTS) — с синхрослова.
///
/// `None` — формат неизвестен: такого эталона в наборе быть не должно.
fn has_expected_magic(name: &str, data: &[u8]) -> Option<bool> {
    let matched = match name.rsplit('.').next()? {
        "mp3" => data.starts_with(b"ID3"),
        "flac" => data.starts_with(b"fLaC"),
        "ogg" => data.starts_with(b"OggS"),
        // ADTS: синхрослово — 12 бит (0xFFF), следом идентификатор и слой, а
        // бит защиты — младший, поэтому сверяется старшая полубайтовая маска.
        "aac" => data.len() >= 2 && data[0] == 0xff && data[1] & 0xf0 == 0xf0,
        _ => return None,
    };
    Some(matched)
}

#[test]
fn reference_fixtures_are_committed() {
    let dir = references_dir();
    for name in fixtures::REFERENCE_FIXTURES {
        let path = dir.join(name);
        assert!(path.exists(), "нет эталона фикстуры: {}", path.display());
        let data = std::fs::read(&path).expect("эталон читается");
        assert!(!data.is_empty(), "эталон фикстуры пуст: {}", path.display());
        let matched = has_expected_magic(name, &data).expect("известный формат эталона");
        assert!(
            matched,
            "эталон фикстуры начинается не с сигнатуры контейнера: {}",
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
