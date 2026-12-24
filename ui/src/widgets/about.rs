//! Окно «Справка и настройки»: 360×460, название и версия, две вкладки
//! («Горячие клавиши» и «Настройки») и футер с кнопкой «Закрыть» (D3).
//!
//! Виджет только рисует переданные данные и сообщает о действии (INV-5):
//! политику — переключение вкладки, смену языка, флага и закрытие окна —
//! применяет крейт `app`.

use egui::{Align2, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::i18n::{self, Language};
use crate::theme::{self, Palette, ThemeMode, TypeScale, body_font, bold_font, mono_font};
use crate::widgets::playlist_rows::baseline_offset;
use crate::widgets::text::{draw_tracked, draw_truncated_in};

/// Ширина окна, px (D3).
pub const WIDTH: f32 = 360.0;
/// Высота окна, px (D3).
pub const HEIGHT: f32 = 460.0;

/// Внешнее горизонтальное поле содержимого, px.
const PAD: f32 = theme::space::WINDOW_PADDING;
/// Верхний отступ шапки под титульной полосой, px.
const HEADER_TOP_PAD: f32 = theme::space::LARGE;
/// Высота строки шапки (название и версия), px.
const HEADER_H: f32 = theme::space::XLARGE;
/// Зазор между шапкой и строкой вкладок, px.
const HEADER_TO_TABS_GAP: f32 = theme::space::MEDIUM;
/// Высота строки вкладок, px.
const TAB_H: f32 = theme::size::ROW_COMPACT;
/// Толщина подчёркивания активной вкладки, px.
const TAB_INDICATOR_H: f32 = theme::space::TINY;

/// Вертикальный отступ содержимого внутри списка горячих клавиш, px.
const LIST_PAD_Y: f32 = theme::space::MEDIUM;
/// Высота строки горячей клавиши, px.
const HOTKEY_ROW_H: f32 = theme::size::CONTROL_HEIGHT;
/// Высота разделителя между группами горячих клавиш, px.
const GROUP_SEP_H: f32 = theme::space::MEDIUM + theme::stroke::HAIRLINE;
/// Высота кейкапа клавиши, px.
const KEYCAP_H: f32 = 22.0;
/// Минимальная ширина кейкапа клавиши, px (одиночные символы — квадрат).
const KEYCAP_MIN_W: f32 = KEYCAP_H;
/// Горизонтальный внутренний отступ широких кейкапов, px.
const KEYCAP_PAD_X: f32 = theme::space::BASE;
/// Зазор между кейкапами в комбинации, px.
const KEYCAP_GAP: f32 = theme::space::SMALL;
/// Минимальный зазор между текстом действия и левым кейкапом, px.
const ACTION_TO_KEYS_GAP: f32 = theme::space::MEDIUM;
/// Ширина тонкого ползунка скроллбара, px (как L-6 в плейлисте).
const SCROLLBAR_W: f32 = theme::space::TINY + theme::stroke::HAIRLINE;

/// Высота одной строки на вкладке «Настройки», px.
const SETTINGS_ROW_H: f32 = 56.0;
/// Высота строки выбора темы (подпись над тремя равными кнопками), px.
const THEME_ROW_H: f32 = 82.0;
/// Внутренний вертикальный отступ строки темы, px.
const THEME_ROW_PAD_Y: f32 = theme::space::LARGE;
/// Ширина кнопки языка, px.
const LANG_W: f32 = 40.0;
/// Высота кнопки языка и кнопки «Закрыть», px.
const CONTROL_H: f32 = theme::size::CONTROL_HEIGHT;
/// Ширина переключателя энергосбережения, px.
const TOGGLE_W: f32 = 44.0;
/// Высота переключателя энергосбережения, px.
const TOGGLE_H: f32 = theme::space::XLARGE;
/// Зазор между ползунком и краем дорожки переключателя, px.
const TOGGLE_PAD: f32 = theme::space::SMALL;

/// Вертикальный отступ кнопки «Закрыть» внутри футера, px.
const FOOTER_PAD_Y: f32 = theme::space::MEDIUM;
/// Высота футера с кнопкой «Закрыть», px.
const FOOTER_H: f32 = CONTROL_H + FOOTER_PAD_Y * 2.0;
/// Ширина кнопки «Закрыть», px.
const CLOSE_W: f32 = 92.0;

/// Активная вкладка окна «Справка и настройки» (INV-5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AboutTab {
    /// Вкладка «Горячие клавиши».
    #[default]
    Hotkeys,
    /// Вкладка «Настройки».
    Settings,
}

/// Строка таблицы горячих клавиш: группа, ключи кейкапов и действие.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    /// Номер группы для визуального разделения тонкими линиями.
    pub group: u8,
    /// Ключи i18n подписей клавиш (по одному кейкапу на элемент).
    pub key_keys: &'static [&'static str],
    /// Ключ i18n действия.
    pub action_key: &'static str,
}

/// Горячие клавиши из `docs/02-ui-spec.md` §6 — в порядке таблицы.
pub const HOTKEYS: [Hotkey; 13] = [
    // Группа 0: воспроизведение и звук.
    Hotkey {
        group: 0,
        key_keys: &["about.key.space"],
        action_key: "about.action.space",
    },
    Hotkey {
        group: 0,
        key_keys: &["about.key.ctrl", "about.key.left", "about.key.right"],
        action_key: "about.action.next_prev",
    },
    Hotkey {
        group: 0,
        key_keys: &["about.key.left", "about.key.right"],
        action_key: "about.action.seek",
    },
    Hotkey {
        group: 0,
        key_keys: &["about.key.down", "about.key.up"],
        action_key: "about.action.volume",
    },
    Hotkey {
        group: 0,
        key_keys: &["about.key.m"],
        action_key: "about.action.mute",
    },
    // Группа 1: окна.
    Hotkey {
        group: 1,
        key_keys: &["about.key.e"],
        action_key: "about.action.eq",
    },
    Hotkey {
        group: 1,
        key_keys: &["about.key.l"],
        action_key: "about.action.playlist",
    },
    // Группа 2: файлы.
    Hotkey {
        group: 2,
        key_keys: &["about.key.ctrl", "about.key.o"],
        action_key: "about.action.open_files",
    },
    Hotkey {
        group: 2,
        key_keys: &["about.key.ctrl", "about.key.shift", "about.key.o"],
        action_key: "about.action.open_folder",
    },
    // Группа 3: навигация и интерфейс.
    Hotkey {
        group: 3,
        key_keys: &["about.key.ctrl", "about.key.f"],
        action_key: "about.action.search",
    },
    Hotkey {
        group: 3,
        key_keys: &["about.key.ctrl", "about.key.t"],
        action_key: "about.action.theme",
    },
    Hotkey {
        group: 3,
        key_keys: &["about.key.f1"],
        action_key: "about.action.about",
    },
    Hotkey {
        group: 3,
        key_keys: &["about.key.esc"],
        action_key: "about.action.escape",
    },
];

/// Действие, запрошенное окном «Справка и настройки».
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AboutAction {
    /// Ничего не нажато.
    #[default]
    None,
    /// Переключить активную вкладку.
    SelectTab(AboutTab),
    /// Выбран язык интерфейса.
    SetLanguage(Language),
    /// Выбран режим темы оформления.
    SetTheme(ThemeMode),
    /// Переключить энергосбережение.
    ToggleEnergySaving,
    /// Закрыть окно.
    Close,
}

/// Данные окна «Справка и настройки» (INV-5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AboutView<'a> {
    /// Название приложения (`brand::APP_NAME`).
    pub name: &'a str,
    /// Версия приложения (`brand::APP_VERSION`).
    pub version: &'a str,
    /// Активная вкладка.
    pub tab: AboutTab,
    /// Текущий язык интерфейса.
    pub language: Language,
    /// Текущий режим темы оформления.
    pub theme: ThemeMode,
    /// Включено ли энергосбережение.
    pub energy_saving: bool,
}

/// Начало координат содержимого окна: ниже титульной полосы.
fn content_origin(window: Rect) -> Pos2 {
    Pos2::new(window.min.x, window.min.y + theme::TITLE_BAR_H)
}

/// Y-координата верхней линии футера.
fn footer_top(window: Rect) -> f32 {
    window.bottom() - FOOTER_H
}

/// Прямоугольник строки шапки (название слева, версия справа).
fn header_rect(window: Rect) -> Rect {
    let origin = content_origin(window);
    let top = origin.y + HEADER_TOP_PAD;
    Rect::from_min_max(
        Pos2::new(window.left() + PAD, top),
        Pos2::new(window.right() - PAD, top + HEADER_H),
    )
}

/// Прямоугольники двух симметричных вкладок.
pub fn tab_rects(window: Rect) -> [(AboutTab, Rect); 2] {
    let header = header_rect(window);
    let top = header.bottom() + HEADER_TO_TABS_GAP;
    let bottom = top + TAB_H;
    let left = window.left() + PAD;
    let right = window.right() - PAD;
    let mid = theme::snap((left + right) / 2.0);
    [
        (
            AboutTab::Hotkeys,
            Rect::from_min_max(Pos2::new(left, top), Pos2::new(mid, bottom)),
        ),
        (
            AboutTab::Settings,
            Rect::from_min_max(Pos2::new(mid, top), Pos2::new(right, bottom)),
        ),
    ]
}

/// Область содержимого активной вкладки (между линией вкладок и футером).
pub fn body_rect(window: Rect) -> Rect {
    let tabs_bottom = tab_rects(window)[0].1.bottom();
    let top = tabs_bottom + theme::stroke::HAIRLINE;
    let bottom = footer_top(window);
    Rect::from_min_max(
        Pos2::new(window.left(), top),
        Pos2::new(window.right(), bottom.max(top)),
    )
}

/// Область прокручиваемого списка горячих клавиш (без учёта боковых полей).
pub fn hotkeys_rect(window: Rect) -> Rect {
    let body = body_rect(window);
    Rect::from_min_max(
        Pos2::new(window.left() + PAD, body.top()),
        Pos2::new(window.right() - PAD, body.bottom()),
    )
}

/// Прямоугольник строки «Язык интерфейса» на вкладке «Настройки».
fn language_row_rect(window: Rect) -> Rect {
    let body = body_rect(window);
    Rect::from_min_max(
        Pos2::new(window.left() + PAD, body.top()),
        Pos2::new(window.right() - PAD, body.top() + SETTINGS_ROW_H),
    )
}

/// Прямоугольники кнопок языка `RU` и `EN` на вкладке «Настройки».
pub fn language_rects(window: Rect) -> [(Language, Rect); 2] {
    let row = language_row_rect(window);
    let top = theme::snap(row.center().y - CONTROL_H / 2.0);
    let right = row.right();
    let en = Rect::from_min_size(Pos2::new(right - LANG_W, top), Vec2::new(LANG_W, CONTROL_H));
    let ru = Rect::from_min_size(
        Pos2::new(en.left() - theme::space::SMALL - LANG_W, top),
        Vec2::new(LANG_W, CONTROL_H),
    );
    [(Language::Ru, ru), (Language::En, en)]
}

/// Прямоугольник строки «Тема» на вкладке «Настройки».
fn theme_row_rect(window: Rect) -> Rect {
    let lang_row = language_row_rect(window);
    let top = lang_row.bottom() + theme::stroke::HAIRLINE;
    Rect::from_min_max(
        Pos2::new(lang_row.left(), top),
        Pos2::new(lang_row.right(), top + THEME_ROW_H),
    )
}

/// Прямоугольники трёх равных кнопок выбора темы (`Светлая` / `Тёмная` / `Системная`).
pub fn theme_rects(window: Rect) -> [(ThemeMode, Rect); 3] {
    let row = theme_row_rect(window);
    let gap = theme::space::SMALL;
    let total_gaps = gap * 2.0;
    let button_w = ((row.width() - total_gaps) / 3.0).floor();
    let top = row.bottom() - THEME_ROW_PAD_Y - CONTROL_H;
    let light_x = row.left();
    let dark_x = light_x + button_w + gap;
    let system_x = dark_x + button_w + gap;
    [
        (
            ThemeMode::Light,
            Rect::from_min_size(Pos2::new(light_x, top), Vec2::new(button_w, CONTROL_H)),
        ),
        (
            ThemeMode::Dark,
            Rect::from_min_size(Pos2::new(dark_x, top), Vec2::new(button_w, CONTROL_H)),
        ),
        (
            ThemeMode::System,
            Rect::from_min_size(
                Pos2::new(system_x, top),
                Vec2::new(row.right() - system_x, CONTROL_H),
            ),
        ),
    ]
}

/// Прямоугольник строки «Энергосбережение» на вкладке «Настройки».
pub fn energy_rect(window: Rect) -> Rect {
    let theme_row = theme_row_rect(window);
    let top = theme_row.bottom() + theme::stroke::HAIRLINE;
    Rect::from_min_max(
        Pos2::new(theme_row.left(), top),
        Pos2::new(theme_row.right(), top + SETTINGS_ROW_H),
    )
}

/// Прямоугольник кнопки «Закрыть» в футере справа.
pub fn close_rect(window: Rect) -> Rect {
    let right = window.right() - PAD;
    let top = theme::snap(footer_top(window) + FOOTER_PAD_Y);
    Rect::from_min_size(
        Pos2::new(right - CLOSE_W, top),
        Vec2::new(CLOSE_W, CONTROL_H),
    )
}

/// Нарисовать окно «Справка и настройки».
pub fn draw(ui: &mut egui::Ui, palette: &Palette, view: &AboutView<'_>) -> AboutAction {
    let window = ui.max_rect();
    draw_header(ui, palette, view, window);
    let tab_action = draw_tabs(ui, palette, view, window);

    let body_action = match view.tab {
        AboutTab::Hotkeys => {
            draw_hotkeys(ui, palette, view, window);
            None
        }
        AboutTab::Settings => draw_settings(ui, palette, view, window),
    };

    let close_action = draw_footer(ui, palette, view, window);
    close_action
        .or(tab_action)
        .or(body_action)
        .unwrap_or(AboutAction::None)
}

/// Шапка: название слева и версия справа, выровнены по базовой линии.
fn draw_header(ui: &egui::Ui, palette: &Palette, view: &AboutView<'_>, window: Rect) {
    let rect = header_rect(window);
    let name_font = bold_font(TypeScale::heading3());
    let version_font = body_font(TypeScale::footnote());
    let version_text =
        i18n::t_with_for(view.language, "about.version", &[("version", view.version)]);

    let version_shift = ui.ctx().fonts(|fonts| {
        baseline_offset(fonts, view.name, name_font.clone())
            - baseline_offset(fonts, &version_text, version_font.clone())
    });

    let painter = ui.painter();
    let center_y = theme::snap(rect.center().y);
    painter.text(
        Pos2::new(rect.left(), center_y),
        Align2::LEFT_CENTER,
        view.name.to_owned(),
        name_font,
        theme::to_color32(palette.text_primary),
    );
    painter.text(
        Pos2::new(rect.right(), center_y + version_shift),
        Align2::RIGHT_CENTER,
        version_text,
        version_font,
        theme::to_color32(palette.text_muted),
    );
}

/// Две симметричные вкладки с общей линией снизу и индикатором активной вкладки.
fn draw_tabs(
    ui: &mut egui::Ui,
    palette: &Palette,
    view: &AboutView<'_>,
    window: Rect,
) -> Option<AboutAction> {
    let tabs = tab_rects(window);
    let line_left = tabs[0].1.left();
    let line_right = tabs[1].1.right();
    let line_y = tabs[0].1.bottom();

    let mut chosen = None;
    for (tab, rect) in tabs {
        let id = ui.id().with(("about.tab", tab as u8));
        let response = ui.interact(rect, id, Sense::click());
        let active = view.tab == tab;
        let label_key = match tab {
            AboutTab::Hotkeys => "about.tab.hotkeys",
            AboutTab::Settings => "about.tab.settings",
        };
        let font = if active {
            bold_font(TypeScale::body_small())
        } else {
            body_font(TypeScale::body_small())
        };
        let color = if active || response.hovered() {
            palette.text_primary
        } else {
            palette.text_muted
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            i18n::t_for(view.language, label_key),
            font,
            theme::to_color32(color),
        );
        if response.clicked() && !active {
            chosen = Some(AboutAction::SelectTab(tab));
        }
    }

    let painter = ui.painter();
    painter.hline(
        egui::emath::Rangef::new(line_left, line_right),
        line_y,
        Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.divider)),
    );
    for (tab, rect) in tabs {
        if view.tab == tab {
            let indicator = Rect::from_min_max(
                Pos2::new(
                    rect.left(),
                    line_y - TAB_INDICATOR_H + theme::stroke::HAIRLINE / 2.0,
                ),
                Pos2::new(rect.right(), line_y + theme::stroke::HAIRLINE / 2.0),
            );
            painter.rect_filled(
                indicator,
                CornerRadius::ZERO,
                theme::to_color32(palette.text_primary),
            );
        }
    }

    chosen
}

/// Вкладка «Горячие клавиши»: прокручиваемый список групп с кейкапами.
fn draw_hotkeys(ui: &mut egui::Ui, palette: &Palette, view: &AboutView<'_>, window: Rect) {
    let area = body_rect(window);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    child.set_clip_rect(area);
    child.spacing_mut().item_spacing = Vec2::ZERO;

    // Тонкий плавающий ползунок без трека — как L-6 в окне плейлиста.
    // Ползунок остаётся видимым и в покое, чтобы подсказывать прокрутку.
    {
        let style = child.style_mut();
        style.spacing.scroll.floating = true;
        style.spacing.scroll.bar_width = SCROLLBAR_W;
        style.spacing.scroll.floating_width = SCROLLBAR_W;
        style.spacing.scroll.floating_allocated_width = 0.0;
        style.spacing.scroll.bar_inner_margin = 0.0;
        style.spacing.scroll.bar_outer_margin = theme::space::BASE;
        style.spacing.scroll.handle_min_length = theme::space::XLARGE;
        style.spacing.scroll.dormant_handle_opacity = 1.0;
        style.spacing.scroll.dormant_background_opacity = 0.0;
        style.spacing.scroll.active_background_opacity = 0.0;
        style.spacing.scroll.active_handle_opacity = 1.0;
        style.visuals.widgets.inactive.bg_fill = theme::to_color32(palette.border);
        style.visuals.widgets.hovered.bg_fill = theme::to_color32(palette.text_muted);
        style.visuals.widgets.active.bg_fill = theme::to_color32(palette.text_muted);
        style.visuals.widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
        style.visuals.widgets.hovered.weak_bg_fill = egui::Color32::TRANSPARENT;
        style.visuals.widgets.active.weak_bg_fill = egui::Color32::TRANSPARENT;
        style.visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        style.visuals.widgets.hovered.bg_stroke = Stroke::NONE;
        style.visuals.widgets.active.bg_stroke = Stroke::NONE;
        style.visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;
        style.visuals.extreme_bg_color = egui::Color32::TRANSPARENT;
    }

    egui::ScrollArea::vertical()
        .id_salt("about.hotkeys")
        .max_height(area.height())
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let width = ui.available_width();
            ui.allocate_space(Vec2::new(width, LIST_PAD_Y));

            let mut prev_group = HOTKEYS[0].group;
            for row in HOTKEYS {
                if row.group != prev_group {
                    prev_group = row.group;
                    let (sep_rect, _) =
                        ui.allocate_exact_size(Vec2::new(width, GROUP_SEP_H), Sense::hover());
                    ui.painter().hline(
                        egui::emath::Rangef::new(sep_rect.left() + PAD, sep_rect.right() - PAD),
                        theme::snap(sep_rect.center().y),
                        Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.divider)),
                    );
                }

                let (row_rect, _) =
                    ui.allocate_exact_size(Vec2::new(width, HOTKEY_ROW_H), Sense::hover());
                draw_hotkey_row(ui, palette, view.language, row_rect, row);
            }

            ui.allocate_space(Vec2::new(width, LIST_PAD_Y));
        });
}

/// Выбрать ключ i18n обозначения клавиши с учётом операционной системы.
///
/// На macOS `command` — это `⌘`, а `Shift` обозначается символом `⇧`
/// (`docs/02-ui-spec.md` §6).
pub fn platform_key_id(key: &'static str, is_macos: bool) -> &'static str {
    if is_macos {
        match key {
            "about.key.ctrl" => "about.key.cmd",
            "about.key.shift" => "about.key.shift_mac",
            _ => key,
        }
    } else {
        key
    }
}

/// Одна строка списка горячих клавиш: действие слева и кейкапы справа.
fn draw_hotkey_row(
    ui: &egui::Ui,
    palette: &Palette,
    language: Language,
    row_rect: Rect,
    row: Hotkey,
) {
    let is_macos = cfg!(target_os = "macos");
    let key_font = mono_font(TypeScale::mono_caption());
    let key_labels: Vec<String> = row
        .key_keys
        .iter()
        .map(|key| i18n::t_for(language, platform_key_id(key, is_macos)))
        .collect();
    let key_widths: Vec<f32> = key_labels
        .iter()
        .map(|label| keycap_width(ui, label, &key_font))
        .collect();
    let total_keys_w: f32 =
        key_widths.iter().sum::<f32>() + KEYCAP_GAP * key_widths.len().saturating_sub(1) as f32;

    let content_left = row_rect.left() + PAD;
    let content_right = row_rect.right() - PAD;
    let action_max_w = (content_right - content_left - total_keys_w - ACTION_TO_KEYS_GAP).max(0.0);

    let painter = ui.painter();
    draw_truncated_in(
        painter,
        Pos2::new(content_left, theme::snap(row_rect.center().y)),
        Align2::LEFT_CENTER,
        &i18n::t_for(language, row.action_key),
        body_font(TypeScale::body_small()),
        theme::to_color32(palette.text_primary),
        action_max_w,
    );

    let cap_top = theme::snap(row_rect.center().y - KEYCAP_H / 2.0);
    let cap_radius = CornerRadius::same(theme::radius::CONTROL as u8);
    let mut x = content_right - total_keys_w;
    for (label, cap_w) in key_labels.iter().zip(key_widths.iter()) {
        let cap = Rect::from_min_size(
            Pos2::new(theme::snap(x), cap_top),
            Vec2::new(*cap_w, KEYCAP_H),
        );
        painter.rect_filled(cap, cap_radius, theme::to_color32(palette.surface_alt));
        painter.rect_stroke(
            cap,
            cap_radius,
            Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.border)),
            StrokeKind::Inside,
        );
        painter.text(
            cap.center(),
            Align2::CENTER_CENTER,
            label.to_owned(),
            key_font.clone(),
            theme::to_color32(palette.text_primary),
        );
        x += cap_w + KEYCAP_GAP;
    }
}

/// Ширина кейкапа: одиночные символы квадратные, слова — с боковым отступом.
fn keycap_width(ui: &egui::Ui, label: &str, font: &egui::FontId) -> f32 {
    if label.chars().count() == 1 {
        return KEYCAP_MIN_W;
    }
    let text_w = ui.ctx().fonts(|fonts| {
        fonts
            .layout_no_wrap(label.to_owned(), font.clone(), egui::Color32::WHITE)
            .size()
            .x
    });
    (text_w + KEYCAP_PAD_X * 2.0).ceil().max(KEYCAP_MIN_W)
}

/// Вкладка «Настройки»: язык интерфейса, тема и энергосбережение.
fn draw_settings(
    ui: &mut egui::Ui,
    palette: &Palette,
    view: &AboutView<'_>,
    window: Rect,
) -> Option<AboutAction> {
    let language = draw_language(ui, palette, view, window);

    let lang_row = language_row_rect(window);
    let sep_y = lang_row.bottom() + theme::stroke::HAIRLINE / 2.0;
    ui.painter().hline(
        egui::emath::Rangef::new(lang_row.left(), lang_row.right()),
        sep_y,
        Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.divider)),
    );

    let theme_action = draw_theme(ui, palette, view, window);

    let theme_row = theme_row_rect(window);
    let theme_sep_y = theme_row.bottom() + theme::stroke::HAIRLINE / 2.0;
    ui.painter().hline(
        egui::emath::Rangef::new(theme_row.left(), theme_row.right()),
        theme_sep_y,
        Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.divider)),
    );

    let energy = draw_energy(ui, palette, view, window);
    energy.or(theme_action).or(language)
}

/// Строка «Тема» и кнопки `Светлая` / `Тёмная` / `Системная`.
fn draw_theme(
    ui: &mut egui::Ui,
    palette: &Palette,
    view: &AboutView<'_>,
    window: Rect,
) -> Option<AboutAction> {
    let row = theme_row_rect(window);
    let rects = theme_rects(window);
    ui.painter().text(
        Pos2::new(row.left(), row.top() + THEME_ROW_PAD_Y),
        Align2::LEFT_TOP,
        i18n::t_for(view.language, "about.theme.label"),
        body_font(TypeScale::body_small()),
        theme::to_color32(palette.text_primary),
    );
    let radius = CornerRadius::same(theme::radius::CONTROL as u8);
    let mut action = None;
    for (mode, rect) in rects {
        let response = ui.interact(
            rect,
            ui.id().with(("about.theme", mode.code())),
            Sense::click(),
        );
        let selected = view.theme == mode;
        if selected {
            ui.painter()
                .rect_filled(rect, radius, theme::to_color32(palette.accent));
        } else {
            ui.painter()
                .rect_filled(rect, radius, theme::to_color32(palette.surface_alt));
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.border)),
                StrokeKind::Inside,
            );
        }
        let color = if selected {
            palette.on_accent
        } else if response.hovered() {
            palette.text_primary
        } else {
            palette.text_secondary
        };
        let key = match mode {
            ThemeMode::Light => "about.theme.light",
            ThemeMode::Dark => "about.theme.dark",
            ThemeMode::System => "about.theme.system",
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
            action = Some(AboutAction::SetTheme(mode));
        }
    }
    action
}

/// Строка «Язык интерфейса» и кнопки `RU` / `EN`.
fn draw_language(
    ui: &mut egui::Ui,
    palette: &Palette,
    view: &AboutView<'_>,
    window: Rect,
) -> Option<AboutAction> {
    let row = language_row_rect(window);
    let rects = language_rects(window);
    ui.painter().text(
        Pos2::new(row.left(), theme::snap(row.center().y)),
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
            ui.painter()
                .rect_filled(rect, radius, theme::to_color32(palette.surface_alt));
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.border)),
                StrokeKind::Inside,
            );
        }
        let color = if selected {
            palette.on_accent
        } else if response.hovered() {
            palette.text_primary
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

/// Строка «Энергосбережение» с капсульным переключателем.
fn draw_energy(
    ui: &mut egui::Ui,
    palette: &Palette,
    view: &AboutView<'_>,
    window: Rect,
) -> Option<AboutAction> {
    let row = energy_rect(window);
    let response = ui.interact(row, ui.id().with("about.energy"), Sense::click());
    let painter = ui.painter();
    painter.text(
        Pos2::new(row.left(), theme::snap(row.center().y)),
        Align2::LEFT_CENTER,
        i18n::t_for(view.language, "about.energy_saving"),
        body_font(TypeScale::body_small()),
        theme::to_color32(palette.text_primary),
    );
    let track = Rect::from_center_size(
        Pos2::new(row.right() - TOGGLE_W / 2.0, theme::snap(row.center().y)),
        Vec2::new(TOGGLE_W, TOGGLE_H),
    );
    let radius = CornerRadius::same((TOGGLE_H / 2.0) as u8);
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
    let knob_radius = TOGGLE_H / 2.0 - TOGGLE_PAD;
    let knob_x = if view.energy_saving {
        track.right() - TOGGLE_PAD - knob_radius
    } else {
        track.left() + TOGGLE_PAD + knob_radius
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

/// Футер: разделитель на всю ширину окна и кнопка «Закрыть» справа.
fn draw_footer(
    ui: &mut egui::Ui,
    palette: &Palette,
    view: &AboutView<'_>,
    window: Rect,
) -> Option<AboutAction> {
    let divider_y = footer_top(window);
    ui.painter().hline(
        egui::emath::Rangef::new(window.left(), window.right()),
        divider_y,
        Stroke::new(theme::stroke::HAIRLINE, theme::to_color32(palette.divider)),
    );
    let rect = close_rect(window);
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
