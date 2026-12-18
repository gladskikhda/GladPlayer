//! Путь «команда `SetEq` → колбэк»: эквалайзер в движке; DSP стоит **до**
//! микшера — при преампе +20 дБ выход ограничен лимитером (≈ 0.968).

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use gladplayer_audio::{BAND_COUNT, Command, EqBands, TrackSource};

use common::{DEADLINE, POLL, RATE, VALUE_EPS, capture_engine, fixture_path};

/// Преамп +6.0206 дБ — ровно ×2.
const DOUBLE_DB: f32 = 6.0206;
/// Преамп +20 дБ — ×10: выход уходит за порог лимитера микшера.
const TEN_DB: f32 = 20.0;
/// Порог лимитера микшера (`audio/src/mixer.rs`).
const LIMIT: f32 = 0.98;
/// Сэмплов в хвосте выхода, который проверяем.
const TAIL: usize = 512;
/// Частота полосы 1 кГц, Гц: индекс полосы — `BAND_INDEX`.
const BAND_HZ: f32 = 1000.0;
/// Индекс полосы 1 кГц в сетке полос.
const BAND_INDEX: usize = 4;
/// Амплитуда синуса фикстуры.
const SINE_AMPLITUDE: f32 = 0.1;
/// Сколько ждать, пока рампа сглаживания (50 мс) отработает.
const SETTLE: Duration = Duration::from_millis(400);
/// Кадров в фикстуре: шесть секунд — трек не должен кончиться.
const FIXTURE_FRAMES: usize = RATE as usize * 6;

/// Записать WAV: 48 кГц, стерео, 16 бит.
fn write_wav(path: &Path, data: &[u8]) {
    let mut header = Vec::with_capacity(44);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    // fmt: PCM, 2 канала, 48 кГц, 16 бит; затем кластер data.
    header.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    header.extend_from_slice(&RATE.to_le_bytes());
    header.extend_from_slice(&(RATE * 4).to_le_bytes());
    header.extend_from_slice(b"\x04\0\x10\0data");
    header.extend_from_slice(&(data.len() as u32).to_le_bytes());
    header.extend_from_slice(data);
    std::fs::write(path, header).expect("фикстура записана");
}

/// Записать WAV-фикстуру с постоянной величиной сэмпла.
fn write_fixture(path: &Path, value: f32) {
    let sample = ((value * 32768.0) as i16).to_le_bytes();
    write_wav(path, &sample.repeat(FIXTURE_FRAMES * 2));
}

/// Записать WAV-фикстуру с синусом на частоте полосы: постоянная величина
/// бесполезна — на нулевой частоте усиление пикового фильтра RBJ единичное.
fn write_sine_fixture(path: &Path) {
    let mut data = Vec::with_capacity(FIXTURE_FRAMES * 4);
    for frame in 0..FIXTURE_FRAMES {
        let phase = std::f32::consts::TAU * BAND_HZ * frame as f32 / RATE as f32;
        let sample = (SINE_AMPLITUDE * phase.sin() * 32767.0) as i16;
        data.extend_from_slice(&sample.to_le_bytes());
        data.extend_from_slice(&sample.to_le_bytes());
    }
    write_wav(path, &data);
}

/// Пик хвоста выхода: по нему видно усиление полосы.
fn peak(tail: &[f32]) -> f32 {
    tail.iter().map(|value| value.abs()).fold(0.0_f32, f32::max)
}

/// Прогнать `SetEq` через движок и вернуть установившийся хвост выхода:
/// величина перестала меняться и отличается от сухого сигнала.
fn tail_after_eq(preamp_db: f32, name: &str) -> Vec<f32> {
    let path = fixture_path(name);
    write_fixture(&path, common::FIRST);
    let (mut engine, backend) = capture_engine(vec![common::FIRST]);
    engine
        .send(Command::Load {
            source: TrackSource::Path(path),
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine
        .send(Command::SetEq {
            bands: EqBands {
                enabled: true,
                preamp_db,
                bands: [0.0; BAND_COUNT],
            },
        })
        .expect("команда принята");
    let deadline = Instant::now() + DEADLINE;
    loop {
        let tail = backend.tail(TAIL);
        if tail.len() == TAIL {
            let value = tail[0];
            let steady = tail.iter().all(|sample| (sample - value).abs() < VALUE_EPS);
            // Эквалайзер вступил в силу: выход не тишина, он устоялся и
            // отличается от сухого сигнала.
            if steady && value.abs() >= VALUE_EPS && (value - common::FIRST).abs() >= VALUE_EPS {
                return tail;
            }
        }
        assert!(
            Instant::now() < deadline,
            "эквалайзер не вступил в силу за {DEADLINE:?}: хвост {tail:?}"
        );
        std::thread::sleep(POLL);
    }
}

/// Команда `SetEq` применяется: преамп +6.0206 дБ удваивает выход.
#[test]
fn the_eq_command_doubles_the_output() {
    let tail = tail_after_eq(DOUBLE_DB, "eq-double.wav");
    let value = tail[0];
    assert!(
        (value - 0.5).abs() < VALUE_EPS,
        "выход не удвоился: {value} вместо 0.5"
    );
}

/// DSP стоит до микшера: преамп +20 дБ ограничен лимитером микшера.
#[test]
fn the_eq_is_applied_before_the_mixer() {
    let tail = tail_after_eq(TEN_DB, "eq-limit.wav");
    let value = tail[0];
    // Без микшера выход был бы 2.5, с лимитером — 0.98·tanh(2.5/0.98).
    let expected = LIMIT * (2.5 / LIMIT).tanh();
    assert!(
        (value - expected).abs() < 1e-2,
        "выход не ограничен микшером: {value} вместо {expected}"
    );
    assert!(value < 1.0, "микшер не ограничил выход: {value}");
}

/// Смена усиления полосы доходит до DSP: если бы колбэк не пересчитал
/// коэффициенты после новой команды, выход остался бы прежним.
#[test]
fn the_band_gain_change_reaches_the_dsp() {
    let path = fixture_path("eq-band.wav");
    write_sine_fixture(&path);
    let (mut engine, backend) = capture_engine(vec![SINE_AMPLITUDE]);
    engine
        .send(Command::Load {
            source: TrackSource::Path(path),
            position: Duration::ZERO,
        })
        .expect("команда принята");
    engine
        .send(Command::SetEq {
            bands: EqBands {
                enabled: true,
                preamp_db: 0.0,
                bands: [0.0; BAND_COUNT],
            },
        })
        .expect("команда принята");
    std::thread::sleep(SETTLE);
    let flat = peak(&backend.tail(TAIL));

    let mut bands = [0.0_f32; BAND_COUNT];
    bands[BAND_INDEX] = DOUBLE_DB;
    engine
        .send(Command::SetEq {
            bands: EqBands {
                enabled: true,
                preamp_db: 0.0,
                bands,
            },
        })
        .expect("команда принята");
    std::thread::sleep(SETTLE);
    let boosted = peak(&backend.tail(TAIL));

    assert!(flat > 0.0, "синус не дошёл до выхода: {flat}");
    assert!(
        boosted > flat * 1.5,
        "усиление полосы не дошло до DSP: {flat} → {boosted}"
    );
}
