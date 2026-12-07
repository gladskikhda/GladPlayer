//! Устройства вывода: список не паникует, даже если звуковой карты нет.

use gladplayer_audio::output::cpal::CpalBackend;
use gladplayer_audio::output::{NULL_DEVICE, OutputBackend, select_backend};

#[test]
fn cpal_backend_lists_devices_without_panicking() {
    // В CI звуковой карты может не быть — проверяем, что список пуст или нет,
    // но обращения к API не паникуют.
    let backend = CpalBackend::new(None);
    let devices = backend.devices();
    for device in &devices {
        assert!(!device.id.is_empty());
        // Идентификатор вывода — имя устройства.
        assert_eq!(device.id, device.name);
    }
}

#[test]
fn null_device_name_selects_null_backend() {
    // Имя `null` включает null-бэкенд независимо от переменной окружения
    // `SLATE_AUDIO_NULL` — иначе тест зависел бы от окружения CI.
    let backend = select_backend(Some(NULL_DEVICE.to_owned()));
    let devices = backend.devices();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].id, NULL_DEVICE);
}
