//! Чтение тегов аудиофайлов.
//!
//! Парсер — `lofty` за трейтом `TagReader`: точка расширения из
//! `docs/03-architecture.md` §8. Чтение идёт в io-пуле (задача 9),
//! результаты приходят пачками: аудио-движок о библиотеке не знает.
//!
//! Пока тег не прочитан, у трека `duration = None`, а состояние файла —
//! `Unknown`. Ошибка чтения переводит трек в `Missing` (файл недоступен)
//! или `Unsupported` (формат не поддерживается) — спека §5.2.
//!
//! Сам пул живёт в [`crate::pool`]: rayon на два потока и канал пачек.
//! Приложение разбирает пачки через `try_iter` в цикле кадра: UI-поток не
//! ждёт диск и не декодирует (INV-4, решение D4 спеки).

use std::borrow::Cow;
use std::io::Cursor;
use std::path::Path;
use std::time::Duration;

use image::{ImageReader, Limits};
use lofty::config::ParseOptions;
use lofty::file::{AudioFile, TaggedFile, TaggedFileExt};
use lofty::picture::PictureType;
use lofty::probe::Probe;
use lofty::tag::{Accessor, Tag};

use crate::playlist::TrackId;

/// Предельный размер встроенного изображения обложки в байтах (32 МБ).
const MAX_COVER_BYTES: usize = 32 * 1024 * 1024;
/// Предельная сторона декодируемого исходника обложки, px.
const MAX_COVER_SOURCE_DIM: u32 = 8192;
/// Предельный бюджет памяти декодера изображений (64 МБ).
const MAX_COVER_DECODE_ALLOC: u64 = 64 * 1024 * 1024;

/// Что удалось прочитать из файла.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TagInfo {
    /// Название трека.
    pub title: Option<String>,
    /// Исполнитель.
    pub artist: Option<String>,
    /// Альбом.
    pub album: Option<String>,
    /// Длительность аудио.
    ///
    /// Берётся из свойств файла, а не из тега: тег длительность содержит не
    /// всегда, а поток аудио знает её всегда. Пусто — длительность неизвестна,
    /// приложение восстановит её при первом воспроизведении (спека §5.3).
    pub duration: Option<Duration>,
    /// Частота дискретизации, Гц.
    pub sample_rate: Option<u32>,
    /// Число каналов.
    pub channels: Option<u8>,
    /// Битрейт, кбит/с.
    pub bitrate: Option<u32>,
}

/// Декодированная обложка альбома.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverImage {
    /// Ширина, px.
    pub width: u32,
    /// Высота, px.
    pub height: u32,
    /// Пиксели RGBA без предумножения, построчно.
    pub rgba: Vec<u8>,
}

/// Ошибка чтения тегов.
///
/// `Io` — файл недоступен: нет файла, нет прав, каталог вместо файла; в
/// модели трека это `TrackState::Missing`. `Unsupported` — формат файла не
/// поддерживается; в модели трека это `TrackState::Unsupported`.
#[derive(Clone, Debug, thiserror::Error)]
pub enum TagError {
    /// Файл недоступен.
    #[error("файл недоступен: {0}")]
    Io(String),
    /// Формат файла не поддерживается.
    #[error("формат не поддерживается: {0}")]
    Unsupported(String),
}

/// Источник тегов — трейт, чтобы парсер можно было заменить.
pub trait TagReader: Send + Sync {
    /// Прочитать теги файла.
    ///
    /// Файла нет или он недоступен — [`TagError::Io`], формат не тот —
    /// [`TagError::Unsupported`].
    fn read(&self, path: &Path) -> Result<TagInfo, TagError>;

    /// Прочитать и декодировать встроенную обложку.
    ///
    /// Обложки нет или она не декодируется — `Ok(None)`: интерфейс покажет
    /// логотип плеера.
    fn read_cover(&self, path: &Path) -> Result<Option<CoverImage>, TagError> {
        let _ = path;
        Ok(None)
    }
}

/// Реализация на `lofty`.
#[derive(Clone, Copy, Debug, Default)]
pub struct LoftyReader;

impl TagReader for LoftyReader {
    fn read(&self, path: &Path) -> Result<TagInfo, TagError> {
        // Файл недоступен — это отдельное состояние трека (`Missing`), а не
        // «формат не тот»: проверка идёт до `lofty`, у которого свой набор
        // ошибок.
        let metadata = std::fs::metadata(path)
            .map_err(|error| TagError::Io(format!("{}: {error}", path.display())))?;
        if !metadata.is_file() {
            return Err(TagError::Io(format!("{}: это не файл", path.display())));
        }
        // Пустой файл формата не имеет: `lofty` на нём падает с ошибкой
        // чтения, а файл доступен — значит, это `Unsupported`, не `Missing`.
        if metadata.len() == 0 {
            return Err(TagError::Unsupported(format!(
                "{}: пустой файл",
                path.display()
            )));
        }

        let probe = Probe::open(path)
            .map_err(|error| map_error(path, error))?
            .options(ParseOptions::new().read_cover_art(false));
        let tagged = probe.read().map_err(|error| map_error(path, error))?;
        let tags = tags_in_order(&tagged);
        let properties = tagged.properties();

        Ok(TagInfo {
            title: pick(&tags, Tag::title),
            artist: pick(&tags, Tag::artist),
            album: pick(&tags, Tag::album),
            duration: duration_of(&tagged),
            sample_rate: properties.sample_rate(),
            channels: properties.channels(),
            bitrate: properties.audio_bitrate(),
        })
    }

    fn read_cover(&self, path: &Path) -> Result<Option<CoverImage>, TagError> {
        let metadata = std::fs::metadata(path)
            .map_err(|error| TagError::Io(format!("{}: {error}", path.display())))?;
        if !metadata.is_file() || metadata.len() == 0 {
            return Ok(None);
        }
        let Ok(probe) = Probe::open(path) else {
            return Ok(None);
        };
        let Ok(tagged) = probe
            .options(ParseOptions::new().read_properties(false))
            .read()
        else {
            return Ok(None);
        };
        let tags = tags_in_order(&tagged);
        // Сначала пробуем лицевую обложку, затем остальные картинки.
        let front = tags
            .iter()
            .flat_map(|tag| tag.pictures())
            .filter(|pic| pic.pic_type() == PictureType::CoverFront);
        let others = tags
            .iter()
            .flat_map(|tag| tag.pictures())
            .filter(|pic| pic.pic_type() != PictureType::CoverFront);
        for picture in front.chain(others) {
            let bytes = picture.data();
            if bytes.is_empty() || bytes.len() > MAX_COVER_BYTES {
                continue;
            }
            if let Some(decoded) = decode_cover_bounded(bytes) {
                let rgba = cover_rgba(decoded);
                return Ok(Some(CoverImage {
                    width: rgba.width(),
                    height: rgba.height(),
                    rgba: rgba.into_raw(),
                }));
            }
        }
        Ok(None)
    }
}

/// Декодировать обложку с жёсткими лимитами по размерам и памяти (защита от
/// PNG-бомб и всплесков RSS).
fn decode_cover_bounded(bytes: &[u8]) -> Option<image::DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_COVER_SOURCE_DIM);
    limits.max_image_height = Some(MAX_COVER_SOURCE_DIM);
    limits.max_alloc = Some(MAX_COVER_DECODE_ALLOC);
    reader.limits(limits);
    reader.decode().ok()
}

/// Предельная сторона текстуры обложки, px.
///
/// Текстура показывается в квадрат обложки P-16 (≤ 120 px); сторона 256
/// покрывает масштаб интерфейса до 2.0 и неквадратные пропорции.
const COVER_MAX_SIDE: u32 = 256;

/// RGBA обложки, уменьшенная до текстурного размера.
///
/// В тегах бывают обложки 1280×1280, а рисуются они в квадрат ~120 px
/// (P-16). GPU-сэмплер egui мипмапов не строит: линейное сжатие в десять
/// раз даёт пикселизацию и лесенку (M5-R1), поэтому изображение уменьшается
/// сразу в io-пуле — UI-поток диск не ждёт (INV-4). Мелкие обложки не
/// растягиваются.
fn cover_rgba(decoded: image::DynamicImage) -> image::RgbaImage {
    let (width, height) = (decoded.width(), decoded.height());
    let longest = width.max(height);
    let scaled = if longest <= COVER_MAX_SIDE {
        decoded
    } else {
        let scale = COVER_MAX_SIDE as f32 / longest as f32;
        let new_width = ((width as f32 * scale) as u32).max(1);
        let new_height = ((height as f32 * scale) as u32).max(1);
        decoded.resize_exact(new_width, new_height, image::imageops::FilterType::Lanczos3)
    };
    scaled.to_rgba8()
}

/// Теги файла: сначала основной, потом остальные.
///
/// Значение поля берётся из первого тега, где оно есть. Порядок важен: у mp3
/// основной тег — ID3v2, а у wav основной тип — ID3v2, тогда как лежит
/// RIFF INFO.
fn tags_in_order(file: &TaggedFile) -> Vec<&Tag> {
    let mut tags: Vec<&Tag> = file.tags().iter().collect();
    if let Some(primary) = file.primary_tag()
        && let Some(position) = tags.iter().position(|tag| std::ptr::eq(*tag, primary))
    {
        let primary = tags.remove(position);
        tags.insert(0, primary);
    }
    tags
}

/// Первое непустое значение поля среди тегов.
fn pick<'a>(tags: &[&'a Tag], get: fn(&'a Tag) -> Option<Cow<'a, str>>) -> Option<String> {
    tags.iter().copied().find_map(|tag| {
        get(tag)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    })
}

/// Длительность из свойств файла.
fn duration_of(file: &TaggedFile) -> Option<Duration> {
    let duration = file.properties().duration();
    (duration > Duration::ZERO).then_some(duration)
}

/// Ошибка `lofty` — ошибка библиотеки.
///
/// Файл недоступен — [`TagError::Io`], всё остальное (неизвестный формат,
/// битый файл) — [`TagError::Unsupported`]: в обоих случаях пользователь
/// видит «нет файла», но состояния трека разные (спека §5.2).
fn map_error(path: &Path, error: lofty::error::LoftyError) -> TagError {
    use lofty::error::ErrorKind;

    let text = error.to_string();
    match error.kind() {
        ErrorKind::Io(error) => TagError::Io(format!("{}: {error}", path.display())),
        ErrorKind::UnknownFormat => {
            TagError::Unsupported(format!("{}: неизвестный формат", path.display()))
        }
        _ => TagError::Unsupported(format!("{}: {text}", path.display())),
    }
}

/// Пачка результатов чтения тегов.
///
/// Пачка едет в канале библиотеки как [`crate::pool::LibraryEvent::Tags`]:
/// аудио-движок о библиотеке не знает (`docs/03-architecture.md` §2, решение
/// D4 спеки). Ошибка одного файла едет в пачке рядом с успешными записями —
/// остальные треки не теряются.
#[derive(Clone, Debug)]
pub struct TagBatch {
    /// Результаты чтения тегов: трек и то, что прочитано (или ошибка).
    pub items: Vec<(TrackId, Result<TagInfo, TagError>)>,
}
