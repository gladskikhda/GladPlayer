//! Состояния ошибок (D7): строки Missing/Unsupported, цвет ошибки, старт без
//! устройства и сброс ошибки загрузкой.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use eframe::egui;
use gladplayer_app::audio_client::{AudioClient, seek};
use gladplayer_app::draw::draw_window;
use gladplayer_app::fonts;
use gladplayer_app::library_client::LibraryClient;
use gladplayer_app::state::{AppError, AppState, SharedState};
use gladplayer_app::window::startup_error;
use gladplayer_app::windows;
use gladplayer_audio::Command;
use gladplayer_library::tags::{TagBatch, TagError};
use gladplayer_library::{TrackId, TrackState};
use gladplayer_ui::i18n::{self, Language};
use gladplayer_ui::theme;

static LANGUAGE_LOCK: Mutex<()> = Mutex::new(());

/// Замок тестов, меняющих глобальный язык; после теста язык возвращается к ru.
struct LanguageReset<'a> {
    _guard: MutexGuard<'a, ()>,
}

impl Drop for LanguageReset<'_> {
    fn drop(&mut self) {
        i18n::set_language(Language::Ru);
    }
}

fn language_lock() -> LanguageReset<'static> {
    let guard = LANGUAGE_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    i18n::set_language(Language::Ru);
    LanguageReset { _guard: guard }
}

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::system_fonts());
    ctx
}

fn null_client() -> Arc<Mutex<AudioClient>> {
    Arc::new(Mutex::new(AudioClient::new_null()))
}

fn null_library() -> Arc<Mutex<LibraryClient>> {
    Arc::new(Mutex::new(LibraryClient::new_null()))
}

fn playlist_screen() -> egui::Rect {
    egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(theme::size::PLAYLIST_W, theme::size::PLAYLIST_H),
    )
}

fn draw_player(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
) -> egui::FullOutput {
    let library = null_library();
    ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(theme::size::PLAYER_W, theme::size::PLAYER_H),
            )),
            ..Default::default()
        },
        |ctx| draw_window(ctx, windows::PLAYER, state, client, &library),
    )
}

fn draw_playlist(
    ctx: &egui::Context,
    state: &SharedState,
    client: &Arc<Mutex<AudioClient>>,
) -> egui::FullOutput {
    let library = null_library();
    ctx.run(
        egui::RawInput {
            screen_rect: Some(playlist_screen()),
            ..Default::default()
        },
        |ctx| draw_window(ctx, windows::PLAYLIST, state, client, &library),
    )
}

fn text_color(output: &egui::FullOutput, wanted: &str) -> Option<egui::Color32> {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text() == wanted => Some(text.fallback_color),
            _ => None,
        })
}

fn has_text(output: &egui::FullOutput, wanted: &str) -> bool {
    output.shapes.iter().any(
        |clipped| matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == wanted),
    )
}

fn state_with_track(state: TrackState, duration: Option<Duration>) -> (SharedState, TrackId) {
    let mut app = AppState::default();
    let id = app.playlist.push(Path::new("/music/one.mp3"));
    let track = app.playlist.track_mut(id).expect("трек в списке");
    track.title = "Трек".to_owned();
    track.state = state;
    track.duration = duration;
    (Arc::new(Mutex::new(app)), id)
}

#[test]
fn missing_and_unsupported_rows_render_distinct_accents() {
    let _lang = language_lock();
    let ctx = context();
    let client = null_client();

    for (state, key) in [
        (TrackState::Missing, "window.playlist.missing"),
        (TrackState::Unsupported, "window.playlist.unsupported"),
    ] {
        let (state_shared, _) = state_with_track(state, None);
        let _ = draw_playlist(&ctx, &state_shared, &client);
        let output = draw_playlist(&ctx, &state_shared, &client);
        let notice = i18n::t(key);
        assert_eq!(
            text_color(&output, &notice),
            Some(theme::to_color32(theme::DARK.accent_attention)),
            "подпись {key} должна быть accentAttention"
        );
        assert_eq!(
            text_color(&output, "Трек"),
            Some(theme::to_color32(theme::DARK.text_muted)),
            "название недоступного трека приглушено"
        );
        let other = if state == TrackState::Missing {
            "window.playlist.unsupported"
        } else {
            "window.playlist.missing"
        };
        assert!(
            !has_text(&output, &i18n::t(other)),
            "подписи состояний не должны смешиваться"
        );
    }
}

#[test]
fn a_broken_tag_marks_the_track_unsupported_and_renders_its_notice() {
    let _lang = language_lock();
    let ctx = context();
    let client = null_client();
    let (state, id) = state_with_track(TrackState::Unknown, None);
    {
        let mut guard = state.lock().expect("замок не отравлен");
        guard.apply_tag_batch(&TagBatch {
            items: vec![(id, Err(TagError::Unsupported("нечитаемый тег".to_owned())))],
        });
        assert_eq!(
            guard.playlist.track(id).expect("трек в списке").state,
            TrackState::Unsupported
        );
    }

    let _ = draw_playlist(&ctx, &state, &client);
    let output = draw_playlist(&ctx, &state, &client);
    let notice = i18n::t("window.playlist.unsupported");
    assert_eq!(
        text_color(&output, &notice),
        Some(theme::to_color32(theme::DARK.accent_attention)),
        "битый тег показывается как «не поддерживается»"
    );
}

#[test]
fn the_unsupported_notice_is_translated_in_both_languages() {
    let _lang = language_lock();
    let ctx = context();
    let client = null_client();
    let (state, _) = state_with_track(TrackState::Unsupported, None);

    for language in [Language::Ru, Language::En] {
        i18n::set_language(language);
        let _ = draw_playlist(&ctx, &state, &client);
        let output = draw_playlist(&ctx, &state, &client);
        let notice = i18n::t_for(language, "window.playlist.unsupported");
        assert_eq!(
            text_color(&output, &notice),
            Some(theme::to_color32(theme::DARK.accent_attention)),
            "подпись {notice} в языке {language:?}"
        );
    }
}

#[test]
fn an_unknown_track_shows_a_placeholder_dash() {
    let _lang = language_lock();
    let ctx = context();
    let client = null_client();
    let (state, _) = state_with_track(TrackState::Unknown, None);

    let _ = draw_playlist(&ctx, &state, &client);
    let output = draw_playlist(&ctx, &state, &client);
    let dash = i18n::t("window.player.placeholder_dash");
    assert_eq!(
        text_color(&output, &dash),
        Some(theme::to_color32(theme::DARK.text_muted)),
        "непрочитанный трек показывает прочерк"
    );
    assert!(!has_text(&output, &i18n::t("window.playlist.missing")));
    assert!(!has_text(&output, &i18n::t("window.playlist.unsupported")));
}

#[test]
fn startup_without_a_device_shows_the_error_and_keeps_working() {
    let _lang = language_lock();
    let ctx = context();
    let client = null_client();

    assert_eq!(
        startup_error(false),
        Some(AppError::new("player.error.device"))
    );
    assert_eq!(startup_error(true), None);

    let state = Arc::new(Mutex::new(AppState {
        error: startup_error(false),
        ..AppState::default()
    }));
    let _ = draw_player(&ctx, &state, &client);
    let output = draw_player(&ctx, &state, &client);

    let expected = format!(
        "{}: {}",
        i18n::t("player.error.label"),
        i18n::t("player.error.device")
    );
    assert_eq!(
        text_color(&output, &expected),
        Some(theme::to_color32(theme::DARK.accent_attention)),
        "ошибка старта видна на месте подзаголовка"
    );
}

#[test]
fn playback_commands_on_a_null_client_do_not_panic() {
    let mut client = AudioClient::new_null();
    let mut state = AppState {
        duration: Some(Duration::from_secs(10)),
        ..AppState::default()
    };

    for command in [
        Command::Play,
        Command::Pause,
        Command::Stop,
        Command::Seek {
            position: Duration::from_secs(3),
        },
    ] {
        assert!(
            client.send(command).is_ok(),
            "команда в null-клиент безопасна"
        );
    }
    seek(&mut client, &mut state, Duration::from_secs(4));
    assert_eq!(state.position, Duration::from_secs(4));
    client.pump(&mut state);
}
