//! Бюджет применения тегов (docs/08-quality.md, §3): `tags_50k` ≤ 50 мс.
//!
//! Меряется работа, которую приложение делает для каждого трека пачки тегов:
//! найти трек по идентификатору и подставить ему поля (`AppState::apply_tag_batch`
//! → `Playlist::track_mut`). Без указателя «идентификатор → позиция» поиск был
//! перебором списка, и пачка из 50 000 тегов обрабатывалась квадратично:
//! полторы секунды в UI-потоке — интерфейс на это время замирал.
//!
//! Пересборка слепка поиска в измерение не входит: она не зависит от указателя
//! и делается один раз на трек, когда пришли теги.
//!
//! Фикстура синтетическая: 50 000 треков строятся в памяти, теги с диска не
//! читаются.

// Макрос `criterion_group` генерирует функцию без документации —
// `missing_docs` на ней срабатывает, а документацию к ней не приписать.
#![allow(missing_docs)]

use std::path::PathBuf;

use criterion::{Criterion, criterion_group, criterion_main};
use gladplayer_library::playlist::{Playlist, TrackId};

/// Треков в списке.
const TRACKS: usize = 50_000;

/// Название из тега: подставляется в трек вместо имени файла.
const TITLE: &str = "Track From Tag";

/// Плейлист из 50 000 треков и их идентификаторы.
fn fixture() -> (Playlist, Vec<TrackId>) {
    let paths: Vec<PathBuf> = (0..TRACKS)
        .map(|index| PathBuf::from(format!("/music/{index:05}.flac")))
        .collect();
    let mut playlist = Playlist::new();
    playlist.extend(paths.as_slice());
    let ids = playlist
        .items()
        .iter()
        .map(|track| track.id)
        .collect::<Vec<TrackId>>();
    (playlist, ids)
}

fn tags_50k(c: &mut Criterion) {
    let (mut playlist, ids) = fixture();

    c.bench_function("tags_50k", |b| {
        b.iter(|| {
            // Тот же путь, что и в приложении: пачка тегов ложится в плейлист,
            // трек за треком.
            for id in &ids {
                if let Some(track) = playlist.track_mut(*id) {
                    track.title = TITLE.to_owned();
                }
            }
        })
    });
}

criterion_group!(benches, tags_50k);
criterion_main!(benches);
