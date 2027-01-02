//! The theme maker in Settings, and the bar that leads back to it. The whole
//! window wears the draft, so the app itself is the preview.

use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Rect, Sense, Stroke, UiBuilder,
    Vec2, pos2, vec2,
};

use crate::app::App;
use crate::i18n::{Locale, gettext};
use crate::model::{Action, Page};
use crate::settings::ThemeChoice;
use crate::theme::{self, Icon, Palette, ThemeDraft, ThemeSource, ThemeWarning};

use super::{settings, widgets};

const SWATCH: Vec2 = vec2(44.0, 32.0);
/// The width of a colour's code field, with its margins.
const CODE_WIDTH: f32 = 86.0;
const DOT: f32 = 22.0;
const PICKER_WIDTH: f32 = 220.0;
/// A page narrower than this has the buttons under the theme's name.
const HEAD_BESIDE_MIN: f32 = 440.0;

const ACCENTS: [Color32; 5] = [
    Color32::from_rgb(0x1e, 0xd7, 0x60),
    Color32::from_rgb(0x4c, 0xc2, 0xff),
    Color32::from_rgb(0xa7, 0x8b, 0xfa),
    Color32::from_rgb(0xff, 0x6f, 0xa5),
    Color32::from_rgb(0xff, 0x9f, 0x45),
];
const BACKGROUNDS: [Color32; 5] = [
    Color32::from_rgb(0x18, 0x18, 0x18),
    Color32::from_rgb(0x0f, 0x16, 0x26),
    Color32::from_rgb(0x1d, 0x14, 0x28),
    Color32::from_rgb(0x10, 0x20, 0x1a),
    Color32::from_rgb(0xf6, 0xf3, 0xee),
];

/// The colours that follow from the main ones, under "All colours".
const MORE: [&str; 11] = [
    "surface",
    "surface_hover",
    "surface_active",
    "outline",
    "secondary",
    "dim",
    "accent_hover",
    "on_accent",
    "tint",
    "danger",
    "warning",
];

/// What a colour is called, in words for what it paints.
fn color_name(locale: Locale, key: &str) -> std::borrow::Cow<'static, str> {
    match key {
        "window" => gettext(locale, "Background"),
        // Translators: the colour of the frame around the panels: the top
        // bar and the player bar.
        "panel" => gettext(locale, "Bars"),
        // Translators: the colour of cards and groups of rows.
        "surface" => gettext(locale, "Cards"),
        // Translators: the colour of something the mouse is over.
        "surface_hover" => gettext(locale, "Under the pointer"),
        // Translators: the colour of the chosen row or button.
        "surface_active" => gettext(locale, "Selected"),
        // Translators: the colour of thin lines between things.
        "outline" => gettext(locale, "Lines"),
        // Translators: the colour of text.
        "text" => gettext(locale, "Text"),
        "secondary" => gettext(locale, "Quiet text"),
        "dim" => gettext(locale, "Faint text"),
        // Translators: the theme's one bright colour.
        "accent" => gettext(locale, "Accent"),
        "accent_hover" => gettext(locale, "Accent under the pointer"),
        "on_accent" => gettext(locale, "Icons on the accent"),
        "danger" => gettext(locale, "Errors"),
        "warning" => gettext(locale, "Warnings"),
        _ => gettext(locale, "Glow at the top"),
    }
}

/// A colour as its field shows it.
fn code(color: Color32) -> String {
    let [r, g, b, _] = color.to_array();
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Reads a typed or pasted code, with or without its `#`.
fn parse_code(text: &str) -> Option<Color32> {
    let digits = text.trim().trim_start_matches('#');
    if digits.len() != 6 {
        return None;
    }
    fastframe_theme::parse_color(&format!("#{digits}"))
}

/// The maker, in place of the Appearance section while a draft is open.
pub(super) fn show(app: &mut App, ui: &mut egui::Ui) {
    let Some(before) = app.theme_draft.clone() else {
        return;
    };
    let mut draft = before.clone();
    let palette = app.palette;
    let locale = app.locale;
    ui.spacing_mut().item_spacing.y = 0.0;
    let ending = head(ui, &palette, locale, &mut draft);
    ui.add_space(18.0);
    ui.add(
        egui::Label::new(
            egui::RichText::new(gettext(
                locale,
                "The whole app shows your theme while you make it. Have a look around and come back: nothing is lost.",
            ))
            .font(theme::regular(14.0))
            .color(palette.secondary),
        )
        .wrap(),
    );
    ui.add_space(6.0);
    let mut restart = None;
    settings::section(ui, &palette, "", |ui| {
        let title = gettext(locale, "Start from");
        settings::setting_line(
            ui,
            &palette,
            &title,
            &gettext(locale, "Replaces the colours below."),
            200.0,
            Some(Box::new(|ui: &mut egui::Ui| {
                restart = source_picker(app, ui, &draft.source, &title);
            })),
        );
        let about = gettext(locale, "Play button, switches and what's on.");
        color_row(ui, &palette, locale, &mut draft, "accent", &about, &ACCENTS);
        let about = gettext(locale, "The other shades follow along.");
        let dots = &BACKGROUNDS;
        color_row(ui, &palette, locale, &mut draft, "window", &about, dots);
        let about = gettext(locale, "The frame around the panels.");
        color_row(ui, &palette, locale, &mut draft, "panel", &about, &[]);
        color_row(ui, &palette, locale, &mut draft, "text", "", &[]);
    });
    if let Some(warning) = draft.warning() {
        ui.add_space(12.0);
        if warning_bar(ui, &palette, locale, warning) {
            draft.fix(warning);
        }
    }
    ui.add_space(18.0);
    let open_id = egui::Id::unique("theme-maker-all-colours");
    let mut open = ui
        .data(|data| data.get_temp::<bool>(open_id))
        .unwrap_or(false);
    if expander(ui, &palette, &gettext(locale, "All colours"), open).clicked() {
        open = !open;
        ui.data_mut(|data| data.insert_temp(open_id, open));
    }
    if open {
        settings::section(ui, &palette, "", |ui| {
            for key in MORE {
                color_row(ui, &palette, locale, &mut draft, key, "", &[]);
            }
        });
    }
    // The change goes first: saving takes the draft as it is on screen.
    if draft != before {
        app.actions.push(Action::UpdateThemeDraft(Box::new(draft)));
    }
    app.actions.extend(
        restart
            .map(Action::RestartThemeDraft)
            .into_iter()
            .chain(ending),
    );
}

/// The theme's name to type over, and the two ways out.
fn head(
    ui: &mut egui::Ui,
    palette: &Palette,
    locale: Locale,
    draft: &mut ThemeDraft,
) -> Option<Action> {
    let mut ending = None;
    let mut buttons = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if theme::pill_button(ui, palette, &gettext(locale, "Save theme"), true).clicked() {
            ending = Some(Action::SaveThemeDraft);
        }
        if theme::soft_button(ui, palette, None, &gettext(locale, "Cancel"), false).clicked() {
            ending = Some(Action::DiscardThemeDraft);
        }
    };
    let width = ui.available_width();
    if width < HEAD_BESIDE_MIN {
        name_field(ui, palette, locale, draft);
        ui.add_space(10.0);
        ui.horizontal(buttons);
    } else {
        ui.allocate_ui_with_layout(
            vec2(width, 40.0),
            Layout::right_to_left(Align::Center),
            |ui| {
                buttons(ui);
                name_field(ui, palette, locale, draft);
            },
        );
    }
    ending
}

fn name_field(ui: &mut egui::Ui, palette: &Palette, locale: Locale, draft: &mut ThemeDraft) {
    let label = gettext(locale, "Theme name");
    let width = ui.available_width();
    let response = widgets::text_edit(
        ui,
        locale,
        egui::TextEdit::singleline(&mut draft.name)
            .id(egui::Id::unique("theme-maker-name"))
            .char_limit(theme::THEME_NAME_MAX)
            .hint_text(egui::RichText::new(gettext(locale, "My theme")).color(palette.dim))
            .font(theme::bold(26.0))
            .frame(Frame::NONE)
            .desired_width(width),
    );
    if response.hovered() || response.has_focus() {
        let under = response.rect.bottom() + 2.0;
        let line = Stroke::new(1.0, palette.outline);
        ui.painter().hline(response.rect.x_range(), under, line);
    }
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label(label.as_ref()));
}

/// The themes a draft can take its colours from.
fn source_picker(
    app: &App,
    ui: &mut egui::Ui,
    current: &ThemeSource,
    title: &str,
) -> Option<ThemeSource> {
    use fastframe_theme::Base;
    let locale = app.locale;
    let label = |source: &ThemeSource| match source {
        ThemeSource::Own(Base::Light) => ThemeChoice::Light.label(locale).into_owned(),
        ThemeSource::Own(Base::Dark) => ThemeChoice::Dark.label(locale).into_owned(),
        ThemeSource::File(filename) => fastframe_theme::display_name(filename).to_owned(),
    };
    let selected = label(current);
    let mut chosen = None;
    let response = egui::ComboBox::from_id_salt("theme_maker_source")
        .popup_style(theme::edge_bar_menu())
        .selected_text(&selected)
        .width(200.0_f32.min(ui.available_width()))
        .show_ui(ui, |ui| {
            let own = [Base::Light, Base::Dark].map(ThemeSource::Own);
            let files = app.custom_themes.picker_themes();
            let files = files.map(|theme| ThemeSource::File(theme.filename.clone()));
            for source in own.into_iter().chain(files) {
                let on = source == *current;
                if ui.selectable_label(on, label(&source)).clicked() {
                    chosen = Some(source);
                }
            }
        });
    response.response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, ui.is_enabled(), title);
        info.current_text_value = Some(selected.clone());
        info
    });
    chosen
}

/// One colour: its name, a few ready choices, a swatch that opens the
/// picker, and its code.
fn color_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    locale: Locale,
    draft: &mut ThemeDraft,
    key: &'static str,
    about: &str,
    dots: &[Color32],
) {
    let name = color_name(locale, key);
    let mut width = SWATCH.x + 10.0 + CODE_WIDTH;
    if !dots.is_empty() {
        width += dots.len() as f32 * (DOT + 8.0) + 10.0;
    }
    settings::setting_line(
        ui,
        palette,
        &name,
        about,
        width,
        // Laid right to left, so the code goes first.
        Some(Box::new(|ui: &mut egui::Ui| {
            code_field(ui, palette, locale, draft, key, &name);
            ui.add_space(2.0);
            swatch(ui, palette, draft, key, &name);
            if !dots.is_empty() {
                ui.add_space(10.0);
            }
            for color in dots.iter().rev() {
                if dot(ui, palette, *color).clicked() {
                    draft.change(key, *color);
                }
            }
        })),
    );
}

fn code_field(
    ui: &mut egui::Ui,
    palette: &Palette,
    locale: Locale,
    draft: &mut ThemeDraft,
    key: &'static str,
    name: &str,
) {
    let id = egui::Id::unique(("theme-maker-code", key));
    let typed_id = id.with("typed");
    // A half typed code stays in the field; otherwise it shows the colour.
    let typed = ui
        .data(|data| data.get_temp::<String>(typed_id))
        .filter(|_| ui.memory(|memory| memory.has_focus(id)));
    let mut text = typed.unwrap_or_else(|| code(draft.color(key)));
    let response = Frame::new()
        .fill(palette.surface_hover)
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| {
            widgets::text_edit(
                ui,
                locale,
                egui::TextEdit::singleline(&mut text)
                    .id(id)
                    .char_limit(7)
                    .font(theme::regular(13.0))
                    .frame(Frame::NONE)
                    .desired_width(CODE_WIDTH - 20.0),
            )
        })
        .inner;
    // Translators: {name} is a colour, such as "Background". The field holds
    // its code, such as #1ED760.
    let label = gettext(locale, "{name} code").replace("{name}", name);
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label(label));
    if response.changed()
        && let Some(color) = parse_code(&text)
        && color != draft.color(key)
    {
        draft.change(key, color);
    }
    // Asked first: the closure below holds the context's lock.
    let editing = response.has_focus();
    ui.data_mut(|data| {
        if editing {
            data.insert_temp(typed_id, text);
        } else {
            data.remove_temp::<String>(typed_id);
        }
    });
}

/// The colour itself. A click opens the picker.
fn swatch(
    ui: &mut egui::Ui,
    palette: &Palette,
    draft: &mut ThemeDraft,
    key: &'static str,
    name: &str,
) {
    let color = draft.color(key);
    let (rect, response) = ui.allocate_exact_size(SWATCH, Sense::click());
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name);
        info.current_text_value = Some(code(color));
        info
    });
    let hover = crate::motion::hover(ui.ctx(), response.id, response.hovered());
    let edge = crate::motion::blend(palette.outline, palette.secondary, hover);
    ui.painter().rect(
        rect,
        f32::from(theme::RADIUS),
        color,
        Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    theme::focus_ring(ui, &response);
    egui::Popup::menu(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .frame(widgets::menu_frame(palette))
        .show(|ui| {
            ui.spacing_mut().slider_width = PICKER_WIDTH;
            let mut picked = color;
            let alpha = egui::color_picker::Alpha::Opaque;
            egui::color_picker::color_picker_color32(ui, &mut picked, alpha);
            // The picker rounds on its way back, so compare what it shows.
            if picked != color {
                draft.change(key, picked);
            }
        });
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
}

/// A ready choice.
fn dot(ui: &mut egui::Ui, palette: &Palette, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(DOT), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), code(color))
    });
    let hover = crate::motion::hover(ui.ctx(), response.id, response.hovered());
    let radius = DOT / 2.0 * (1.0 + 0.15 * hover);
    let edge = Stroke::new(1.0, palette.outline);
    ui.painter().circle(rect.center(), radius, color, edge);
    theme::focus_ring(ui, &response);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What is hard to see in the draft. Returns whether "Fix it" was clicked.
fn warning_bar(
    ui: &mut egui::Ui,
    palette: &Palette,
    locale: Locale,
    warning: ThemeWarning,
) -> bool {
    let text = match warning {
        ThemeWarning::TextOnWindow => gettext(locale, "Text is hard to read on this background."),
        ThemeWarning::TextOnBars => gettext(locale, "Text is hard to read on the bars."),
        ThemeWarning::QuietText => {
            gettext(locale, "Quiet text is hard to read on this background.")
        }
        ThemeWarning::Accent => {
            gettext(locale, "The accent hardly stands out from the background.")
        }
    };
    // The bar warns about unreadable colours, so its own never are.
    let on_black = theme::contrast(palette.warning, Color32::BLACK);
    let ink = if on_black > theme::contrast(palette.warning, Color32::WHITE) {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    // The accent follows no other colour, so there is nothing to put back.
    let fix = (warning != ThemeWarning::Accent).then(|| gettext(locale, "Fix it"));
    let button_width = fix
        .as_ref()
        .map_or(0.0, |fix| theme::soft_button_width(ui, fix));
    let width = ui.available_width();
    let text_width = width
        - 32.0
        - if fix.is_some() {
            button_width + 14.0
        } else {
            0.0
        };
    let galley = crate::bidi::layout(
        ui.painter(),
        &text,
        theme::medium(13.5),
        ink,
        text_width,
        usize::MAX,
        None,
    );
    let size = galley.size();
    let (rect, _) = ui.allocate_exact_size(vec2(width, size.y.max(28.0) + 20.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, f32::from(theme::RADIUS), palette.warning);
    let at = pos2(rect.left() + 16.0, rect.center().y - size.y / 2.0);
    ui.put(Rect::from_min_size(at, size), egui::Label::new(galley));
    let Some(fix) = fix else {
        return false;
    };
    let button = Rect::from_center_size(
        pos2(rect.right() - 16.0 - button_width / 2.0, rect.center().y),
        vec2(button_width, 28.0),
    );
    let label = egui::RichText::new(fix)
        .font(theme::medium(13.0))
        .color(palette.warning);
    let response = ui.put(
        button,
        egui::Button::new(label)
            .fill(ink)
            .stroke(Stroke::NONE)
            .wrap_mode(egui::TextWrapMode::Extend)
            .corner_radius(CornerRadius::same(theme::RADIUS)),
    );
    theme::focus_ring(ui, &response);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// The line that shows or hides the rest of the colours.
fn expander(ui: &mut egui::Ui, palette: &Palette, label: &str, open: bool) -> egui::Response {
    let font = theme::semibold(13.5);
    let galley = crate::bidi::layout_line(ui.painter(), label, font, palette.secondary);
    let size = vec2(
        2.0 + 16.0 + 6.0 + galley.size().x,
        galley.size().y.max(24.0),
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), open, label)
    });
    let hover = crate::motion::hover(ui.ctx(), response.id, response.hovered());
    let color = crate::motion::blend(palette.secondary, palette.text, hover);
    let icon = if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let center = pos2(rect.left() + 10.0, rect.center().y);
    let icon_rect = Rect::from_center_size(center, Vec2::splat(16.0));
    theme::paint_icon(ui, icon, icon_rect, 16.0, color);
    let at = pos2(rect.left() + 24.0, rect.center().y - galley.size().y / 2.0);
    ui.painter()
        .galley_with_override_text_color(at, galley, color);
    theme::focus_ring(ui, &response);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The dashed tile that opens the maker, first among the theme previews.
pub(super) fn new_tile(
    ui: &mut egui::Ui,
    palette: &Palette,
    label: &str,
    size: Vec2,
) -> egui::Response {
    let (cell, response) =
        ui.allocate_exact_size(vec2(size.x, size.y + 7.0 + 18.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if ui.is_rect_visible(cell) {
        let picture = Rect::from_min_size(cell.min, size);
        let radius = f32::from(theme::RADIUS);
        let hover = crate::motion::hover(ui.ctx(), response.id, response.hovered());
        let fill = palette.surface_hover.gamma_multiply(hover);
        ui.painter().rect_filled(picture, radius, fill);
        let edge = Stroke::new(1.0, palette.text.gamma_multiply(0.13 + 0.22 * hover));
        let outline = rounded_outline(picture.expand(0.5), radius);
        ui.painter()
            .extend(egui::Shape::dashed_line(&outline, edge, 4.0, 3.0));
        let color = crate::motion::blend(palette.secondary, palette.text, hover);
        let plus = Rect::from_center_size(picture.center(), Vec2::splat(22.0));
        theme::paint_icon(ui, Icon::Plus, plus, 22.0, color);
        let galley = crate::bidi::layout(
            ui.painter(),
            label,
            theme::regular(13.0),
            palette.text,
            size.x,
            1,
            Some('…'),
        );
        let at = pos2(
            cell.center().x - galley.size().x / 2.0,
            picture.bottom() + 7.0,
        );
        ui.painter().galley(at, galley, palette.text);
        theme::focus_ring(ui, &response);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A closed path along a rounded rectangle, for a dashed line.
fn rounded_outline(rect: Rect, radius: f32) -> Vec<egui::Pos2> {
    const STEPS: usize = 6;
    let inner = rect.shrink(radius);
    let corners = [
        (inner.right_top(), -90.0_f32),
        (inner.right_bottom(), 0.0),
        (inner.left_bottom(), 90.0),
        (inner.left_top(), 180.0),
    ];
    let mut path: Vec<egui::Pos2> = corners
        .into_iter()
        .flat_map(|(center, from)| {
            (0..=STEPS).map(move |step| {
                let angle = (from + 90.0 * step as f32 / STEPS as f32).to_radians();
                center + radius * Vec2::angled(angle)
            })
        })
        .collect();
    path.push(path[0]);
    path
}

/// The bar over every other page while a draft is open: what the window is
/// wearing, and the way back.
///
/// Returns the height it takes above the player bar, 0 when it is not there.
pub(super) fn trying_bar(app: &mut App, ctx: &egui::Context) -> f32 {
    let Some(draft) = &app.theme_draft else {
        return 0.0;
    };
    if *app.page() == Page::Settings {
        return 0.0;
    }
    let palette = app.palette;
    let locale = app.locale;
    let name = draft.name.trim();
    let name = if name.is_empty() {
        gettext(locale, "My theme").into_owned()
    } else {
        name.to_owned()
    };
    // Translators: {name} is the name of the theme being made.
    let text = gettext(locale, "Trying out “{name}”").replace("{name}", &name);
    let back = gettext(locale, "Back to the theme maker");
    let mut clicked = false;
    let bar = egui::Area::new(egui::Id::unique("trying-theme"))
        .anchor(
            Align2::CENTER_BOTTOM,
            vec2(0.0, -(theme::PLAYER_BAR_HEIGHT + 16.0)),
        )
        .order(egui::Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            Frame::new()
                .fill(palette.surface_hover)
                .corner_radius(CornerRadius::same(theme::RADIUS))
                .inner_margin(Margin {
                    left: 16,
                    right: 8,
                    top: 8,
                    bottom: 8,
                })
                .shadow(egui::epaint::Shadow {
                    offset: [0, 8],
                    blur: 30,
                    spread: 0,
                    color: palette.shadow,
                })
                .show(ui, |ui| {
                    // Laid out at their own widths: the area remembers its
                    // size, so a short name must not wrap a later long one.
                    let font = theme::medium(13.5);
                    let galley = crate::bidi::layout_line(ui.painter(), &text, font, palette.text);
                    let width = galley.size().x + 10.0 + theme::soft_button_width(ui, &back);
                    let size = vec2(width + 2.0, 30.0);
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    let mut row = ui.new_child(
                        UiBuilder::new()
                            .max_rect(rect)
                            .layout(Layout::left_to_right(Align::Center)),
                    );
                    row.spacing_mut().item_spacing.x = 10.0;
                    row.add(egui::Label::new(galley));
                    clicked = theme::soft_button(&mut row, &palette, None, &back, true).clicked();
                });
        });
    if clicked {
        settings::clear_search(ctx);
        settings::open_section(ctx, settings::Section::Appearance);
        app.actions.push(Action::Open(Page::Settings));
    }
    bar.response.rect.height()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_code_reads_back_with_or_without_its_sign() {
        let color = Color32::from_rgb(0x1e, 0xd7, 0x60);
        assert_eq!(code(color), "#1ED760");
        for text in ["#1ED760", "1ed760", " #1ed760"] {
            assert_eq!(parse_code(text), Some(color), "{text:?}");
        }
        for text in ["", "#1ed7", "#1ed7600", "#zzzzzz"] {
            assert_eq!(parse_code(text), None, "{text:?}");
        }
    }
}
