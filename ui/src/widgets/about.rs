//! Окно «О программе»: 360×460, название и версия, таблица горячих
//! клавиш, язык, энергосбережение и «Закрыть» (D3).
//!
//! Виджет только рисует переданные данные и сообщает о действии (INV-5):
//! политику — смену языка, флага и закрытие окна — применяет крейт `app`.

use egui::{Align2, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::i18n::{self, Language};
use crate::theme::{self, Palette, TypeScale, body_font, bold_font, mono_font};
use crate::widgets::text::{draw_tracked, draw_truncated_in};

/// Ширина окна, px (D3).
pub const WIDTH: f32 = 360.0;
/// Высота окна, px (D3).
pub const HEIGHT: f32 = 460.0;

/// Внешнее поле содержимого, px.
const PAD: f32 = theme::space::WINDOW_PADDING;
/// Ширина кнопки «Закрыть», px.
const CLOSE_W: f32 = 84.0;
/// Высота кнопки «Закрыть» и строк управляющих элементов, px.
const CONTROL_H: f32 = theme::size::CONTROL_HEIGHT;
/// Ширина кнопки языка, px.
const LANG_W: f32 = 36.0;
/// Ширина переключателя энергосбережения, px.
const TOGGLE_W: f32 = 40.0;
/// Высота переключателя энергосбережения, px.
const TOGGLE_H: f32 = theme::space::XLARGE;
/// Ширина колонки клавиш в таблице горячих клавиш, px.
const KEY_COL_W: f32 = 116.0;

/// Строка таблицы горячих клавиш: клавиша и действие.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    /// Ключ i18n подписи клавиши.
    pub keys_key: &'static str,
    /// Ключ i18n действия.
    pub action_key: &'static str,
}

/// Горячие клавиши из `docs/02-ui-spec.md` §6 — в порядке таблицы.
pub const HOTKEYS: [Hotkey; 13] = [
    Hotkey {
        keys_key: "about.keys.space",
        action_key: "about.action.space",
    },
    Hotkey {
        keys_key: "about.keys.next_prev",
        action_key: "about.action.next_prev",
    },
    Hotkey {
        keys_key: "about.keys.seek",
        action_key: "about.action.seek",
    },
    Hotkey {
        keys_key: "about.keys.volume",
        action_key: "about.action.volume",
    },
    Hotkey {
        keys_key: "about.keys.mute",
        action_key: "about.action.mute",
    },
    Hotkey {
        keys_key: "about.keys.eq",
        action_key: "about.action.eq",
    },
    Hotkey {
        keys_key: "about.keys.playlist",
        action_key: "about.action.playlist",
    },
    Hotkey {
        keys_key: "about.keys.open_files",
        action_key: "about.action.open_files",
    },
    Hotkey {
        keys_key: "about.keys.open_folder",
        action_key: "about.action.open_folder",
    },
    Hotkey {
        keys_key: "about.keys.search",
        action_key: "about.action.search",
    },
    Hotkey {
        keys_key: "about.keys.theme",
        action_key: "about.action.theme",
    },
    Hotkey {
        keys_key: "about.keys.about",
        action_key: "about.action.about",
    },
    Hotkey {
        keys_key: "about.keys.escape",
        action_key: "about.action.escape",
    },
];

/// Действие, запрошенное окном «О программе».
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AboutAction {
    /// Ничего не нажато.
    #[default]
    None,
    /// Выбран язык интерфейса.
    SetLanguage(Language),
    /// Переключить энергосбережение.
    ToggleEnergySaving,
    /// Закрыть окно.
    Close,
}

/// Данные окна «О программе» (INV-5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AboutView<'a> {
    /// Название приложения (`brand::APP_NAME`).
    pub name: &'a str,
    /// Версия приложения (`brand::APP_VERSION`).
    pub version: &'a str,
    /// Текущий язык интерфейса.
    pub language: Language,
    /// Включено ли энергосбережение.
    pub energy_saving: bool,
}

/// Начало координат содержимого окна: ниже титульной полосы.
fn content_origin(window: Rect) -> Pos2 {
    Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H)
}

/// Прямоугольник кнопки «Закрыть» в правом нижнем углу.
pub fn close_rect(window: Rect) -> Rect {
    let right = window.right() - PAD;
    let bottom = window.bottom() - PAD;
    Rect::from_min_size(
        Pos2::new(right - CLOSE_W, bottom - CONTROL_H),
        Vec2::new(CLOSE_W, CONTROL_H),
    )
}

/// Прямоугольник строки «Энергосбережение»: ярлык и переключатель.
pub fn energy_rect(window: Rect) -> Rect {
    let close = close_rect(window);
    let bottom = close.top() - theme::space::BASE;
    Rect::from_min_max(
        Pos2::new(window.left() + PAD, bottom - CONTROL_H),
        Pos2::new(window.right() - PAD, bottom),
    )
}

/// Прямоугольники кнопок языка `RU` и `EN` в строке над переключателем.
pub fn language_rects(window: Rect) -> [(Language, Rect); 2] {
    let energy = energy_rect(window);
    let bottom = energy.top() - theme::space::BASE;
    let top = bottom - CONTROL_H;
    let right = window.right() - PAD;
    let en = Rect::from_min_size(Pos2::new(right - LANG_W, top), Vec2::new(LANG_W, CONTROL_H));
    let ru = Rect::from_min_size(
        Pos2::new(en.left() - theme::space::SMALL - LANG_W, top),
        Vec2::new(LANG_W, CONTROL_H),
    );
    [(Language::Ru, ru), (Language::En, en)]
}

/// Область прокручиваемой таблицы горячих клавиш.
pub fn hotkeys_rect(window: Rect) -> Rect {
    let origin = content_origin(window);
    let name_top = origin.y + PAD;
    let version_top = name_top + TypeScale::heading3() + theme::space::SMALL;
    let heading_top = version_top + TypeScale::footnote() + theme::space::LARGE;
    let list_top = heading_top + TypeScale::footnote() + theme::space::BASE;
    let list_bottom = language_rects(window)[0].1.top() - theme::space::LARGE;
    Rect::from_min_max(
        Pos2::new(window.left() + PAD, list_top),
        Pos2::new(window.right() - PAD, list_bottom.max(list_top)),
    )
}

/// Нарисовать окно «О программе».
pub fn draw(ui: &mut egui::Ui, palette: &Palette, view: &AboutView<'_>) -> AboutAction {
    let window = ui.max_rect();
    let origin = content_origin(window);
    let painter = ui.painter();

    let name_top = origin.y + PAD;
    painter.text(
        Pos2::new(window.left() + PAD, name_top),
        Align2::LEFT_TOP,
        view.name.to_owned(),
        bold_font(TypeScale::heading3()),
        theme::to_color32(palette.text_primary),
    );
    let version_top = name_top + TypeScale::heading3() + theme::space::SMALL;
    painter.text(
        Pos2::new(window.left() + PAD, version_top),
        Align2::LEFT_TOP,
        i18n::t_with_for(view.language, "about.version", &[("version", view.version)]),
        body_font(TypeScale::footnote()),
        theme::to_color32(palette.text_muted),
    );

    let heading_top = version_top + TypeScale::footnote() + theme::space::LARGE;
    painter.text(
        Pos2::new(window.left() + PAD, heading_top),
        Align2::LEFT_TOP,
        i18n::t_for(view.language, "about.hotkeys.title"),
        bold_font(TypeScale::footnote()),
        theme::to_color32(palette.text_secondary),
    );

    draw_hotkeys(ui, palette, view);
    let language = draw_language(ui, palette, view);
    let energy = draw_energy(ui, palette, view);
    let close = draw_close(ui, palette, view);
    close.or(energy).or(language).unwrap_or(AboutAction::None)
}

/// Таблица горячих клавиш с прокруткой, если не помещается (D3).
fn draw_hotkeys(ui: &mut egui::Ui, palette: &Palette, view: &AboutView<'_>) {
    let window = ui.max_rect();
    let area = hotkeys_rect(window);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    child.set_clip_rect(area);
    child.spacing_mut().item_spacing = Vec2::ZERO;
    let row_height = TypeScale::body_small() + theme::space::BASE;
    egui::ScrollArea::vertical()
        .id_salt("about.hotkeys")
        .max_height(area.height())
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let width = ui.available_width();
            for row in HOTKEYS {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(width, row_height), Sense::hover());
                let painter = ui.painter();
                painter.text(
                    rect.left_center(),
                    Align2::LEFT_CENTER,
                    i18n::t_for(view.language, row.keys_key),
                    mono_font(TypeScale::mono_caption()),
                    theme::to_color32(palette.text_secondary),
                );
                let action_x = rect.left() + KEY_COL_W;
                draw_truncated_in(
                    painter,
                    Pos2::new(action_x, rect.center().y),
                    Align2::LEFT_CENTER,
                    &i18n::t_for(view.language, row.action_key),
                    body_font(TypeScale::body_small()),
                    theme::to_color32(palette.text_primary),
                    (rect.right() - action_x).max(0.0),
                );
            }
        });
}

/// Ярлык «Язык» и кнопки `RU` / `EN`.
fn draw_language(
    ui: &mut egui::Ui,
    palette: &Palette,
    view: &AboutView<'_>,
) -> Option<AboutAction> {
    let window = ui.max_rect();
    let rects = language_rects(window);
    let row_center = rects[0].1.center().y;
    ui.painter().text(
        Pos2::new(window.left() + PAD, row_center),
        Align2::LEFT_CENTER,
        i18n::t_for(view.language, "about.language.label"),
        body_font(TypeScale::body_small()),
        theme::to_color32(palette.text_primary),
    );
    let radius = CornerRadius::same(theme::radius::CONTROL as u8);
    let mut action = None;
    for (language, rect) in rects {
        let response = ui.interact(
            rect,
            ui.id().with(("about.language", language.code())),
            Sense::click(),
        );
        let selected = view.language == language;
        if selected {
            ui.painter()
                .rect_filled(rect, radius, theme::to_color32(palette.accent));
        } else {
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.border)),
                StrokeKind::Inside,
            );
        }
        let color = if selected {
            palette.on_accent
        } else {
            palette.text_secondary
        };
        let key = match language {
            Language::Ru => "about.language.ru",
            Language::En => "about.language.en",
        };
        draw_tracked(
            ui,
            rect.center(),
            Align2::CENTER_CENTER,
            &i18n::t_for(view.language, key),
            bold_font(TypeScale::caption()),
            theme::to_color32(color),
            theme::CAPTION_TRACKING,
        );
        if response.clicked() {
            action = Some(AboutAction::SetLanguage(language));
        }
    }
    action
}

/// Строка «Энергосбережение» с переключателем.
fn draw_energy(ui: &mut egui::Ui, palette: &Palette, view: &AboutView<'_>) -> Option<AboutAction> {
    let window = ui.max_rect();
    let row = energy_rect(window);
    let response = ui.interact(row, ui.id().with("about.energy"), Sense::click());
    let painter = ui.painter();
    painter.text(
        Pos2::new(row.left(), row.center().y),
        Align2::LEFT_CENTER,
        i18n::t_for(view.language, "about.energy_saving"),
        body_font(TypeScale::body_small()),
        theme::to_color32(palette.text_primary),
    );
    let track = Rect::from_center_size(
        Pos2::new(row.right() - TOGGLE_W / 2.0, row.center().y),
        Vec2::new(TOGGLE_W, TOGGLE_H),
    );
    let radius = CornerRadius::same(theme::radius::CONTROL as u8);
    if view.energy_saving {
        painter.rect_filled(track, radius, theme::to_color32(palette.accent));
    } else {
        painter.rect_filled(track, radius, theme::to_color32(palette.surface_sunken));
        painter.rect_stroke(
            track,
            radius,
            Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.border)),
            StrokeKind::Inside,
        );
    }
    let knob_radius = theme::space::BASE;
    let knob_x = if view.energy_saving {
        track.right() - knob_radius - theme::space::TINY
    } else {
        track.left() + knob_radius + theme::space::TINY
    };
    let knob_color = if view.energy_saving {
        palette.on_accent
    } else {
        palette.text_muted
    };
    painter.circle_filled(
        Pos2::new(knob_x, track.center().y),
        knob_radius,
        theme::to_color32(knob_color),
    );
    response
        .clicked()
        .then_some(AboutAction::ToggleEnergySaving)
}

/// Основная кнопка «Закрыть» внизу справа.
fn draw_close(ui: &mut egui::Ui, palette: &Palette, view: &AboutView<'_>) -> Option<AboutAction> {
    let rect = close_rect(ui.max_rect());
    let response = ui.interact(rect, ui.id().with("about.close"), Sense::click());
    let radius = CornerRadius::same(theme::radius::CONTROL as u8);
    ui.painter()
        .rect_filled(rect, radius, theme::to_color32(palette.accent));
    draw_tracked(
        ui,
        rect.center(),
        Align2::CENTER_CENTER,
        &i18n::t_for(view.language, "about.close"),
        bold_font(TypeScale::caption()),
        theme::to_color32(palette.on_accent),
        theme::CAPTION_TRACKING,
    );
    response.clicked().then_some(AboutAction::Close)
}
