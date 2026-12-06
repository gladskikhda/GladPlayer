//! Палитра Rust обязана совпадать с `design/tokens.json`.
//!
//! Расхождение — дефект (шапка `ui/src/theme.rs`, docs/01-design-system.md).

use std::path::PathBuf;

use gladplayer_ui::Density;
use gladplayer_ui::theme::{
    CAPTION_TRACKING, DARK, LIGHT, Palette, Rgba, TypeScale, radius, size, stroke,
};

/// Ключи раздела `type`, которые не являются размером шрифта: масштабы,
/// трекинг и имя моноширинного семейства.
const NON_SIZE_TYPE_KEYS: &[&str] = &[
    "uiScaleMac",
    "uiScaleWindows",
    "uiScaleLinux",
    "captionTracking",
    "monoFamily",
];

fn tokens_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../design/tokens.json")
}

fn tokens() -> serde_json::Value {
    let raw = std::fs::read_to_string(tokens_path()).expect("design/tokens.json доступен");
    serde_json::from_str(&raw).expect("design/tokens.json — валидный JSON")
}

/// Все цвета палитры в виде пар «имя в JSON — токен».
fn palette_colors(palette: &Palette) -> Vec<(&'static str, Rgba)> {
    vec![
        ("background", palette.background),
        ("surface", palette.surface),
        ("surfaceAlt", palette.surface_alt),
        ("surfaceSunken", palette.surface_sunken),
        ("divider", palette.divider),
        ("border", palette.border),
        ("textPrimary", palette.text_primary),
        ("textSecondary", palette.text_secondary),
        ("textMuted", palette.text_muted),
        ("accent", palette.accent),
        ("selected", palette.selected),
        ("accentAttention", palette.accent_attention),
        ("error", palette.error),
        ("success", palette.success),
        ("warning", palette.warning),
        ("warningBg", palette.warning_bg),
        ("nothing", palette.nothing),
        ("cardSurface", palette.card_surface),
        ("cardSurfaceMuted", palette.card_surface_muted),
        ("cardBorder", palette.card_border),
        ("cardAccent", palette.card_accent),
        ("cardAccentBg", palette.card_accent_bg),
        ("panelHeaderBg", palette.panel_header),
        ("diffRemovedBg", palette.diff_removed_bg),
        ("diffRemovedText", palette.diff_removed_text),
        ("diffAddedBg", palette.diff_added_bg),
        ("diffAddedText", palette.diff_added_text),
        ("onAccent", palette.on_accent),
    ]
}

fn hex(color: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", color.0, color.1, color.2)
}

#[test]
fn palettes_match_tokens_json() {
    let json = tokens();

    for (theme, palette) in [("dark", &DARK), ("light", &LIGHT)] {
        let object = json["color"][theme]
            .as_object()
            .unwrap_or_else(|| panic!("в tokens.json есть раздел color.{theme}"));

        for (name, color) in palette_colors(palette) {
            let expected = object
                .get(name)
                .unwrap_or_else(|| panic!("в color.{theme} нет ключа {name}"))
                .as_str()
                .expect("цвет задан строкой");
            assert_eq!(
                hex(color).to_lowercase(),
                expected.to_lowercase(),
                "цвет {theme}.{name} разошёлся с design/tokens.json"
            );
        }

        let palette_names: Vec<&str> = palette_colors(palette)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        let mut extra: Vec<&str> = object
            .keys()
            .map(String::as_str)
            .filter(|name| !palette_names.contains(name))
            .collect();
        extra.sort_unstable();
        assert!(
            extra.is_empty(),
            "в color.{theme} есть цвета без токена в палитре: {extra:?}"
        );
    }
}

#[test]
fn list_row_heights_match_tokens_json() {
    let json = tokens();

    for (name, density) in [
        ("listRowHeightDense", Density::Dense),
        ("listRowHeightCozy", Density::Cozy),
        ("listRowHeightComfortable", Density::Comfortable),
    ] {
        let expected = json["size"][name]
            .as_f64()
            .unwrap_or_else(|| panic!("в size есть ключ {name}"));
        assert_eq!(
            f64::from(size::list_row_height(density)),
            expected,
            "высота строки {name} разошлась с design/tokens.json"
        );
    }
}

#[test]
fn window_sizes_match_tokens_json() {
    let json = tokens();
    let sizes = &json["size"];

    let cases = [
        ("windowTitleHeight", size::WINDOW_TITLE_HEIGHT),
        ("playerWidth", size::PLAYER_W),
        ("playerHeight", size::PLAYER_H),
        ("eqWidth", size::EQ_W),
        ("eqHeight", size::EQ_H),
        ("playlistWidth", size::PLAYLIST_W),
        ("playlistHeight", size::PLAYLIST_H),
        ("playlistMinWidth", size::PLAYLIST_MIN_W),
        ("playlistMinHeight", size::PLAYLIST_MIN_H),
        ("windowGap", size::WINDOW_GAP),
        ("snapDistance", size::SNAP_DISTANCE),
    ];

    for (name, value) in cases {
        let expected = sizes[name]
            .as_f64()
            .unwrap_or_else(|| panic!("в size есть ключ {name}"));
        assert_eq!(
            f64::from(value),
            expected,
            "размер {name} разошёлся с design/tokens.json"
        );
    }
}

#[test]
fn type_scale_matches_tokens_json() {
    let json = tokens();
    let type_scale = &json["type"];

    let cases = [
        ("caption", TypeScale::caption()),
        ("monoCaption", TypeScale::mono_caption()),
        ("footnote", TypeScale::footnote()),
        ("monoFootnote", TypeScale::mono_footnote()),
        ("bodySmall", TypeScale::body_small()),
        ("body", TypeScale::body()),
        ("subheading", TypeScale::subheading()),
        ("heading3", TypeScale::heading3()),
        ("heading2", TypeScale::heading2()),
        ("heading1", TypeScale::heading1()),
    ];

    for (name, value) in cases {
        let expected = type_scale[name]
            .as_f64()
            .unwrap_or_else(|| panic!("в type есть ключ {name}"));
        assert_eq!(
            f64::from(value),
            expected,
            "размер шрифта {name} разошёлся с design/tokens.json"
        );
    }

    // Обратная проверка: ключ-размер в `type` без шага шкалы в коде — тоже
    // расхождение (ADR-0011: токены, шкала и `TypeScale` меняются вместе).
    let object = type_scale
        .as_object()
        .unwrap_or_else(|| panic!("в tokens.json есть раздел type"));
    let mut extra: Vec<&str> = object
        .keys()
        .map(String::as_str)
        .filter(|name| !NON_SIZE_TYPE_KEYS.contains(name))
        .filter(|name| !cases.iter().any(|(case, _)| case == name))
        .collect();
    extra.sort_unstable();
    assert!(
        extra.is_empty(),
        "в type есть ключи без шага шкалы в ui::theme::TypeScale: {extra:?}"
    );
}

#[test]
fn caption_tracking_matches_tokens_json() {
    let json = tokens();

    let expected = json["type"]["captionTracking"]
        .as_f64()
        .unwrap_or_else(|| panic!("в type есть ключ captionTracking"));
    // Сравнение в f32: в JSON число хранится как f64, и прямое сравнение
    // f32 с f64 разошлось бы на единицах в последнем разряде.
    assert_eq!(
        CAPTION_TRACKING, expected as f32,
        "трекинг подписей разошёлся с design/tokens.json"
    );
}

#[test]
fn stroke_widths_match_tokens_json() {
    let json = tokens();
    let widths = &json["stroke"];

    let cases = [("hairline", stroke::HAIRLINE), ("glyph", stroke::GLYPH)];

    for (name, value) in cases {
        let expected = widths[name]
            .as_f64()
            .unwrap_or_else(|| panic!("в stroke есть ключ {name}"));
        assert_eq!(
            value, expected as f32,
            "толщина обводки {name} разошлась с design/tokens.json"
        );
    }

    // Обратная проверка: ключ в `stroke` без токена в коде — расхождение.
    let object = widths
        .as_object()
        .unwrap_or_else(|| panic!("в tokens.json есть раздел stroke"));
    let mut extra: Vec<&str> = object
        .keys()
        .map(String::as_str)
        .filter(|name| !cases.iter().any(|(case, _)| case == name))
        .collect();
    extra.sort_unstable();
    assert!(
        extra.is_empty(),
        "в stroke есть ключи без токена в ui::theme::stroke: {extra:?}"
    );
}

#[test]
fn radius_scale_matches_tokens_json() {
    let json = tokens();
    let radii = &json["radius"];

    let cases = [
        ("tiny", radius::TINY),
        ("small", radius::SMALL),
        ("control", radius::CONTROL),
        ("panel", radius::PANEL),
        ("dialog", radius::DIALOG),
    ];

    for (name, value) in cases {
        let expected = radii[name]
            .as_f64()
            .unwrap_or_else(|| panic!("в radius есть ключ {name}"));
        assert_eq!(
            value, expected as f32,
            "радиус {name} разошёлся с design/tokens.json"
        );
        // В коде радиус идёт в `CornerRadius::same(... as u8)`, а приведение
        // усекает: дробное значение в шкале молча разошлось бы с рендером.
        assert_eq!(
            value as u8 as f32, value,
            "радиус {name} не целый — приведение `as u8` усечёт его"
        );
    }

    // Обратная проверка: ключ в `radius` без шага шкалы в коде — расхождение.
    let object = radii
        .as_object()
        .unwrap_or_else(|| panic!("в tokens.json есть раздел radius"));
    let mut extra: Vec<&str> = object
        .keys()
        .map(String::as_str)
        .filter(|name| !cases.iter().any(|(case, _)| case == name))
        .collect();
    extra.sort_unstable();
    assert!(
        extra.is_empty(),
        "в radius есть ключи без шага шкалы в ui::theme::radius: {extra:?}"
    );
}
