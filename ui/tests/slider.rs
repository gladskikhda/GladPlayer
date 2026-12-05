//! Слайдеры считаются от заданных значений (docs/02-ui-spec.md, §2 P-5, §3 E-8).

use egui::{Pos2, Rect};
use gladplayer_ui::theme::{self, DARK};
use gladplayer_ui::widgets::slider::{
    BAND_KNOB_CORNER_RADIUS, band_fill, filled_track, knob_center,
};

fn track() -> Rect {
    Rect::from_min_max(Pos2::new(12.0, 113.0), Pos2::new(408.0, 116.0))
}

#[test]
fn band_knob_corner_radius_matches_spec() {
    // Радиус ручки полосы EQ — из эталона `design/make_mockup.py`.
    assert_eq!(BAND_KNOB_CORNER_RADIUS, 2, "радиус углов ручки полосы EQ");
}

#[test]
fn alpha_is_the_share_of_the_color_itself() {
    // Ловушка альфы: `alpha` — доля САМОГО цвета, а не доля фона.
    // Спека E-8 требует «заливка снизу accent 55 %».
    //
    // Вторая половина ловушки: `Color32` хранит цвет премножиленным, поэтому
    // `r()` у полупрозрачного цвета отдаёт 97, а не 176. Обратное
    // преобразование `to_srgba_unmultiplied()` восстанавливает каналы с
    // погрешностью ±1 (округление 8-битного премножения).
    let accent = DARK.accent;
    let fill = theme::to_color32_alpha(accent, 0.55);
    let srgba = fill.to_srgba_unmultiplied();

    assert_eq!(srgba[3], 140, "55 % самого цвета поверх фона");
    for (got, want) in srgba[..3].iter().zip([accent.0, accent.1, accent.2]) {
        assert!(
            (i32::from(*got) - i32::from(want)).abs() <= 1,
            "каналы цвета не меняются: {got} против {want}"
        );
    }
}

#[test]
fn filled_part_starts_at_the_left_edge() {
    let filled = filled_track(track(), 0.25);
    assert_eq!(filled.left(), 12.0, "заполнение начинается с левого края");
    assert_eq!(filled.top(), 113.0, "заполнение не выше дорожки");
    assert_eq!(filled.bottom(), 116.0, "заполнение не ниже дорожки");
    assert!((filled.right() - (12.0 + (408.0 - 12.0) * 0.25)).abs() < 0.001);
}

#[test]
fn knob_sits_at_the_filled_edge() {
    let knob = knob_center(track(), 0.25);
    assert!((knob.x - (12.0 + (408.0 - 12.0) * 0.25)).abs() < 0.001);
    assert!((knob.y - 114.5).abs() < 0.001, "ползунок по центру дорожки");
}

#[test]
fn empty_track_fills_nothing() {
    let filled = filled_track(track(), 0.0);
    assert_eq!(filled.left(), 12.0);
    assert_eq!(filled.right(), 12.0, "при нуле заполнение пустое");
}

#[test]
fn band_fill_grows_from_the_bottom() {
    let track = Rect::from_min_max(Pos2::new(118.5, 70.0), Pos2::new(121.5, 142.0));
    let zero = band_fill(track, 0.0);
    assert!(
        (zero.bottom() - 142.0).abs() < 0.001,
        "заливка доходит до низа"
    );
    assert!(
        (zero.top() - 106.0).abs() < 0.001,
        "при нуле заливка — половина дорожки"
    );

    let high = band_fill(track, 1.0);
    assert!(high.top() < zero.top(), "выше значение — выше заливка");
    assert!(
        (high.bottom() - 142.0).abs() < 0.001,
        "низ заливки не меняется"
    );
}

#[test]
fn negative_value_fills_below_the_middle() {
    let track = Rect::from_min_max(Pos2::new(118.5, 70.0), Pos2::new(121.5, 142.0));
    let low = band_fill(track, -1.0);
    assert!(
        low.top() > 106.0,
        "при отрицательном значении заливка начинается ниже середины дорожки"
    );
    assert!(
        (low.top() - 142.0).abs() < 0.001,
        "при −1.0 заливка схлопывается у низа"
    );
    assert!(
        (low.bottom() - 142.0).abs() < 0.001,
        "низ заливки не меняется"
    );
}
