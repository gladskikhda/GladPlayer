//! Бюджет импорта (docs/08-quality.md, §3): `import_10k` ≤ 400 мс.
//!
//! Меряется импорт 10 000 файлов без чтения тегов: обход каталога и
//! добавление найденных путей в плейлист (`library::import::import_dir`) —
//! то же, что делает приложение по кнопке «+ ПАПКА».
//!
//! Файлы фикстуры создаются заранее, в измерение попадает только импорт:
//! создание 10 000 файлов — работа теста, а не продукта.
//!
//! Дополнительно измеряется `import_10k_playlist` — только добавление путей
//! в плейлист, без обхода каталога. Это служебная величина (разложение
//! импорта на части), бюджету `import_10k` она не соответствует.

// Макрос `criterion_group` генерирует функцию без документации —
// `missing_docs` на ней срабатывает, а документацию к ней не приписать.
#![allow(missing_docs)]

use std::fs;
use std::path::{Path, PathBuf};

use criterion::{Criterion, criterion_group, criterion_main};
use gladplayer_library::import;
use gladplayer_library::playlist::Playlist;

/// Файлов в фикстуре.
const FILES: usize = 10_000;

/// Подкаталогов в фикстуре: обход идёт рекурсивно.
const ALBUMS: usize = 100;

/// Расширение файла фикстуры: формат, который умеет декодер.
const EXTENSION: &str = "flac";

/// Каталог фикстуры: 10 000 пустых файлов нужного расширения.
///
/// Каталог под `CARGO_TARGET_TMPDIR` — как в интеграционных тестах крейта
/// (`library/tests/import.rs`): файлы пользователя не трогаются, запись
/// идёт только во временный каталог сборки (INV-11).
fn fixture() -> PathBuf {
    let root =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("import-bench-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("создать каталог фикстуры");
    for album in 0..ALBUMS {
        let dir = root.join(format!("album-{album:03}"));
        fs::create_dir_all(&dir).expect("создать каталог альбома");
    }
    for index in 0..FILES {
        let album = root.join(format!("album-{:03}", index % ALBUMS));
        let path = album.join(format!("track-{index:05}.{EXTENSION}"));
        fs::write(&path, b"").expect("создать файл фикстуры");
    }
    root
}

/// Оба замера: фикстура создаётся один раз на процесс.
fn import_budget(c: &mut Criterion) {
    let dir = fixture();
    // Пути обхода — для второго замера (только добавление в плейлист).
    let paths = import::scan_dir(&dir).expect("обход каталога").paths;
    assert_eq!(paths.len(), FILES, "фикстура: все файлы найдены обходом");

    c.bench_function("import_10k", |b| {
        // `SmallInput`: плейлист на каждый заход свежий — иначе список
        // накапливал бы треки от прошлых заходов.
        b.iter_batched(
            Playlist::new,
            |mut playlist| {
                import::import_dir(&mut playlist, &dir)
                    .expect("импорт каталога")
                    .ids
                    .len()
            },
            criterion::BatchSize::SmallInput,
        );
    });

    c.bench_function("import_10k_playlist", |b| {
        b.iter_batched(
            Playlist::new,
            |mut playlist| import::import(&mut playlist, &paths).len(),
            criterion::BatchSize::SmallInput,
        );
    });
}

criterion_group!(benches, import_budget);
criterion_main!(benches);
