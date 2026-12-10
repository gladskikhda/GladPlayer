//! Бюджет фильтра (docs/08-quality.md, §3): `filter_50k` ≤ 40 мс.
//!
//! Меряется применение поискового запроса к списку из 50 000 треков —
//! ровно то, что приложение делает по нажатию клавиши в поле поиска
//! (`AppState::apply_search` → `Playlist::set_filter`).
//!
//! Нормализованный слепок каждого трека уже посчитан (`Track::rebuild_search`),
//! поэтому в измерение попадают только отбор треков и пересчёт видимого среза.
//!
//! Фикстура синтетическая: 50 000 треков строятся в памяти, теги не читаются
//! (условие задачи). Слепок берётся из имени файла — как у трека, у которого
//! теги ещё не прочитаны.

// Макрос `criterion_group` генерирует функцию без документации —
// `missing_docs` на ней срабатывает, а документацию к ней не приписать.
#![allow(missing_docs)]

use std::path::PathBuf;

use criterion::{Criterion, criterion_group, criterion_main};
use gladplayer_library::playlist::Playlist;

/// Треков в списке.
const TRACKS: usize = 50_000;

/// Запрос фильтра.
const QUERY: &str = "rock";

/// Жанры в имени файла: теги не читаются, поэтому в слепок поиска попадает
/// только имя файла — и запрос по нему и находит часть треков.
const GENRES: [&str; 5] = ["rock", "jazz", "metal", "pop", "ambient"];

/// Плейлист из 50 000 треков: слепки поиска уже посчитаны.
fn fixture() -> Playlist {
    let paths: Vec<PathBuf> = (0..TRACKS)
        .map(|index| {
            let genre = GENRES[index % GENRES.len()];
            PathBuf::from(format!(
                "/music/{genre}/{index:05} - {genre} track {index:05}.flac"
            ))
        })
        .collect();
    let mut playlist = Playlist::new();
    playlist.extend(paths.as_slice());
    playlist
}

fn filter_50k(c: &mut Criterion) {
    let mut playlist = fixture();

    // Фикстура должна быть осмысленной: запрос что-то находит, но не всё.
    // Иначе измерялся бы пустой отбор, а не фильтр.
    playlist.set_filter(Some(QUERY));
    assert!(
        !playlist.visible().is_empty(),
        "запрос должен находить часть треков"
    );
    assert!(
        playlist.visible().len() < playlist.len(),
        "запрос не должен находить все треки"
    );

    c.bench_function("filter_50k", |b| {
        b.iter(|| {
            // Тот же вызов, что и в приложении: смена запроса и пересчёт
            // видимого среза.
            playlist.set_filter(Some(QUERY));
            playlist.visible().len()
        })
    });
}

criterion_group!(benches, filter_50k);
criterion_main!(benches);
