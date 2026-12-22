//! Чтение тегов: файл с тегами, недоступный файл, неподдерживаемый формат.
//!
//! Тестовый файл собирается на месте: во временный каталог пишется чистый
//! тон в WAV, теги в него записывает `lofty`. Фикстуры крейта `audio` — тон
//! без тегов, читать из них нечего.
//!
//! Пул и пачки проверяются отдельно — в `tests/pool.rs`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gladplayer_library::tags::{LoftyReader, TagError, TagReader};

/// Название в теге.
const TITLE: &str = "Заголовок тега";
/// Исполнитель в теге.
const ARTIST: &str = "Исполнитель тега";
/// Альбом в теге.
const ALBUM: &str = "Альбом тега";
/// Частота тона, Гц.
const SAMPLE_RATE: u32 = 8_000;
/// Длительность тона, секунды.
const TONE_SECONDS: u32 = 1;

/// Путь во временном каталоге: тест не оставляет мусора в репозитории.
fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("gladplayer-tags-{}-{name}", std::process::id()))
}

/// Чистый тон в WAV: моно, 16 бит, [`TONE_SECONDS`] секунд.
fn write_tone(path: &Path) {
    let samples = SAMPLE_RATE * TONE_SECONDS;
    let data_len = samples * 2;

    let mut bytes = Vec::with_capacity(44 + data_len as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVE");
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    bytes.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    // Тишина: тон нужен только ради длительности.
    bytes.resize(bytes.len() + data_len as usize, 0);

    std::fs::write(path, bytes).expect("тон записан");
}

/// Записать теги в файл средствами `lofty`.
fn write_tags(path: &Path) {
    use lofty::config::WriteOptions;
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::tag::{ItemKey, ItemValue, Tag, TagItem, TagType};

    let mut file = lofty::read_from_path(path).expect("файл читается");
    let mut tag = Tag::new(TagType::RiffInfo);
    tag.insert(TagItem::new(
        ItemKey::TrackTitle,
        ItemValue::Text(TITLE.to_string()),
    ));
    tag.insert(TagItem::new(
        ItemKey::TrackArtist,
        ItemValue::Text(ARTIST.to_string()),
    ));
    tag.insert(TagItem::new(
        ItemKey::AlbumTitle,
        ItemValue::Text(ALBUM.to_string()),
    ));
    file.insert_tag(tag);
    file.save_to_path(path, WriteOptions::default())
        .expect("теги записаны");
}

/// PNG-обложка заданного размера, закодированная в память.
fn png_cover(width: u32, height: u32) -> Vec<u8> {
    let image = image::DynamicImage::new_rgb8(width, height);
    let mut bytes = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("PNG собран");
    bytes.into_inner()
}

/// Записать теги с обложкой в файл средствами `lofty` (ID3v2 в WAV).
fn write_tags_with_cover(path: &Path, png: &[u8]) {
    use lofty::config::WriteOptions;
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::picture::{MimeType, Picture, PictureType};
    use lofty::tag::{Tag, TagType};

    let mut file = lofty::read_from_path(path).expect("файл читается");
    let mut tag = Tag::new(TagType::Id3v2);
    let picture = Picture::unchecked(png.to_vec())
        .pic_type(PictureType::CoverFront)
        .mime_type(MimeType::Png)
        .build();
    tag.push_picture(picture);
    file.insert_tag(tag);
    file.save_to_path(path, WriteOptions::default())
        .expect("теги с обложкой записаны");
}

#[test]
fn reads_tags_from_file() {
    let path = temp_path("with-tags.wav");
    write_tone(&path);
    write_tags(&path);

    let info = LoftyReader.read(&path).expect("теги прочитаны");

    assert_eq!(info.title.as_deref(), Some(TITLE));
    assert_eq!(info.artist.as_deref(), Some(ARTIST));
    assert_eq!(info.album.as_deref(), Some(ALBUM));
    assert_eq!(
        info.duration,
        Some(Duration::from_secs(u64::from(TONE_SECONDS)))
    );
    assert_eq!(info.sample_rate, Some(SAMPLE_RATE));
    assert_eq!(info.channels, Some(1));

    std::fs::remove_file(&path).expect("временный файл удалён");
}

#[test]
fn a_file_without_cover_reports_no_cover() {
    let path = temp_path("no-cover.wav");
    write_tone(&path);
    write_tags(&path);

    let cover = LoftyReader.read_cover(&path).expect("чтение обложки");

    assert!(cover.is_none(), "во встроенном теге картинки нет");

    std::fs::remove_file(&path).expect("временный файл удалён");
}

/// Крупная обложка уменьшается до текстурного размера (M5-R1): egui без
/// мипмапов при сжатии в разы даёт пикселизацию, поэтому ресайз делает
/// io-пул ещё при чтении тегов.
#[test]
fn big_cover_is_downscaled_to_texture_size() {
    let path = temp_path("cover-big.wav");
    write_tone(&path);
    write_tags_with_cover(&path, &png_cover(640, 400));

    let cover = LoftyReader
        .read_cover(&path)
        .expect("чтение обложки")
        .expect("обложка есть");

    assert_eq!((cover.width, cover.height), (256, 160), "640×400 → 256×160");

    std::fs::remove_file(&path).expect("временный файл удалён");
}

/// Мелкая обложка остаётся как есть: апскейл только мылит картинку.
#[test]
fn small_cover_keeps_its_size() {
    let path = temp_path("cover-small.wav");
    write_tone(&path);
    write_tags_with_cover(&path, &png_cover(96, 96));

    let cover = LoftyReader
        .read_cover(&path)
        .expect("чтение обложки")
        .expect("обложка есть");

    assert_eq!((cover.width, cover.height), (96, 96));

    std::fs::remove_file(&path).expect("временный файл удалён");
}

#[test]
fn missing_file_is_an_io_error() {
    let path = temp_path("missing.wav");

    let error = LoftyReader.read(&path).expect_err("файла нет");

    // Файл недоступен — в модели трека это `TrackState::Missing`.
    assert!(matches!(error, TagError::Io(_)), "получено: {error}");
}

#[test]
fn foreign_format_is_unsupported() {
    let path = temp_path("not-audio.txt");
    std::fs::write(&path, "это не аудиофайл".as_bytes()).expect("файл записан");

    let error = LoftyReader.read(&path).expect_err("формат не тот");

    // Формат не поддерживается — в модели трека это `TrackState::Unsupported`.
    assert!(
        matches!(error, TagError::Unsupported(_)),
        "получено: {error}"
    );

    std::fs::remove_file(&path).expect("временный файл удалён");
}

#[test]
fn empty_file_is_unsupported() {
    let path = temp_path("empty.wav");
    std::fs::write(&path, b"").expect("файл записан");

    let error = LoftyReader.read(&path).expect_err("файл пустой");

    assert!(
        matches!(error, TagError::Unsupported(_)),
        "получено: {error}"
    );

    std::fs::remove_file(&path).expect("временный файл удалён");
}
