//! Спектр в приложении (M4-5): затухание в паузе и синхронизация
//! включения анализатора.

use std::time::Duration;

use gladplayer_app::audio_client::{AudioClient, sync_spectrum};
use gladplayer_app::state::{AppState, decay_spectrum};
use gladplayer_audio::{SPECTRUM_BINS, Transport};

/// За 33 мс значение умножается на 0.85 (D8).
#[test]
fn decay_spectrum_scales_by_0_85_per_33ms() {
    let mut spectrum = [0.0_f32; SPECTRUM_BINS];
    spectrum[3] = 0.8;
    decay_spectrum(&mut spectrum, Duration::from_millis(33));
    assert!(
        (spectrum[3] - 0.8 * 0.85).abs() < 1e-4,
        "ожидали {}, получили {}",
        0.8 * 0.85,
        spectrum[3]
    );
    assert_eq!(spectrum[0], 0.0);
}

/// Экспоненциально по `dt`: 66 мс равны двум шагам по 33 мс.
#[test]
fn decay_spectrum_is_exponential_by_dt() {
    let mut one = [0.8_f32; SPECTRUM_BINS];
    let mut two = [0.8_f32; SPECTRUM_BINS];
    decay_spectrum(&mut one, Duration::from_millis(33));
    decay_spectrum(&mut two, Duration::from_millis(66));
    assert!(
        (two[0] - one[0] * 0.85).abs() < 1e-4,
        "два шага: {} против {}",
        two[0],
        one[0] * 0.85
    );
}

/// За ~1 с спектр гаснет полностью (P-4: «медленно гаснет за 1 с»).
#[test]
fn decay_spectrum_fades_to_zero_in_about_a_second() {
    let mut spectrum = [1.0_f32; SPECTRUM_BINS];
    for _ in 0..10 {
        decay_spectrum(&mut spectrum, Duration::from_millis(33));
    }
    assert!(
        spectrum[0] < 0.25 && spectrum[0] > 0.1,
        "после 10 шагов (0.85^10 ≈ 0.197): {}",
        spectrum[0]
    );
    for _ in 0..30 {
        decay_spectrum(&mut spectrum, Duration::from_millis(33));
    }
    assert!(
        spectrum.iter().all(|&value| value == 0.0),
        "за 1.3 с спектр должен погаснуть полностью"
    );
}

/// Малые значения обнуляются, а не остаются в «почти нуле».
#[test]
fn small_spectrum_values_are_zeroed() {
    let mut spectrum = [0.01_f32; SPECTRUM_BINS];
    decay_spectrum(&mut spectrum, Duration::from_millis(33));
    assert!(
        spectrum.iter().all(|&value| value == 0.0),
        "значения ниже 0.01 после шага обнуляются"
    );
}

/// Синхронизация включения: игра + видимое окно + без энергосбережения.
#[test]
fn sync_spectrum_tracks_desired_state() {
    let mut state = AppState {
        transport: Transport::Playing,
        ..AppState::default()
    };
    let mut client = AudioClient::new_null();

    sync_spectrum(&mut client, &mut state, true);
    assert!(state.spectrum_enabled);

    state.spectrum = [0.4; SPECTRUM_BINS];
    state.energy_saving = true;
    sync_spectrum(&mut client, &mut state, true);
    assert!(!state.spectrum_enabled);
    assert_eq!(state.spectrum, [0.0; SPECTRUM_BINS]);

    state.energy_saving = false;
    state.spectrum = [0.4; SPECTRUM_BINS];
    state.transport = Transport::Paused;
    sync_spectrum(&mut client, &mut state, true);
    assert!(!state.spectrum_enabled);
    assert_eq!(
        state.spectrum, [0.4; SPECTRUM_BINS],
        "пауза не обнуляет значения — их гасит decay_spectrum"
    );

    state.transport = Transport::Playing;
    sync_spectrum(&mut client, &mut state, false);
    assert!(!state.spectrum_enabled);
}
