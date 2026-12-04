//! Разбор кодов настроек из конфигурации.

use gladplayer_ui::Density;
use gladplayer_ui::theme::ThemeMode;

#[test]
fn theme_codes_are_parsed() {
    assert_eq!(ThemeMode::from_code("system"), Some(ThemeMode::System));
    assert_eq!(ThemeMode::from_code("dark"), Some(ThemeMode::Dark));
    assert_eq!(ThemeMode::from_code("light"), Some(ThemeMode::Light));
}

#[test]
fn theme_code_ignores_case_and_spaces() {
    assert_eq!(ThemeMode::from_code(" DARK "), Some(ThemeMode::Dark));
}

#[test]
fn unknown_theme_code_has_no_value() {
    assert_eq!(ThemeMode::from_code("sepia"), None);
}

#[test]
fn theme_code_round_trips() {
    for mode in [ThemeMode::System, ThemeMode::Dark, ThemeMode::Light] {
        assert_eq!(ThemeMode::from_code(mode.code()), Some(mode));
    }
}

#[test]
fn density_codes_are_parsed() {
    assert_eq!(Density::from_code("dense"), Some(Density::Dense));
    assert_eq!(Density::from_code("cozy"), Some(Density::Cozy));
    assert_eq!(
        Density::from_code("comfortable"),
        Some(Density::Comfortable)
    );
}

#[test]
fn unknown_density_code_has_no_value() {
    assert_eq!(Density::from_code("huge"), None);
}

#[test]
fn density_code_round_trips() {
    for density in [Density::Dense, Density::Cozy, Density::Comfortable] {
        assert_eq!(Density::from_code(density.code()), Some(density));
    }
}
