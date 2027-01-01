//! The Settings page.

use egui::{
    Align, CornerRadius, Frame, Layout, Margin, Rect, Sense, Stroke, UiBuilder, Vec2, pos2, vec2,
};

use crate::api::models::pick_image;
use crate::app::App;
use crate::i18n::{gettext, ngettext, pgettext};
use crate::model::{Action, Dialog, Page};
use crate::settings::{LanguageChoice, ProxyMode, ThemeChoice};
use crate::theme::{self, Icon, Palette};
use crate::winamp::SkinKind;

use super::widgets;

const PLAYBACK_DIRTY_ID: &str = "playback-settings-dirty";
pub(crate) const PERSONAL_APP_FOCUS_ID: &str = "focus-personal-app-setup";
const SETTINGS_FILTER_ID: &str = "settings-filter";
const SETTINGS_SECTION_ID: &str = "settings-section";

/// How wide the list of sections is beside the page, with its margins.
const SECTIONS_WIDTH: f32 = 232.0;
/// A page narrower than this has its sections as a row of chips on top.
const SECTIONS_BESIDE_MIN: f32 = 640.0;
/// The widest the chosen section gets.
const PANE_MAX_WIDTH: f32 = 740.0;
/// The space between a row's text and its control.
const ROW_GAP: f32 = 20.0;
/// The width an equalizer slider takes, its label included.
const EQ_SLIDER_WIDTH: f32 = 30.0;
/// The size of a theme's preview, and the space between two.
const THEME_TILE: Vec2 = vec2(130.0, 82.0);
const THEME_TILE_GAP: f32 = 12.0;
/// The narrowest a row's text gets beside its control, before the control
/// goes on a line of its own.
const ROW_TEXT_MIN_WIDTH: f32 = 140.0;
/// A row narrower than this always has its control below its text.
const ROW_STACKED_BELOW: f32 = 420.0;
/// The room a control may take beside the text when it asks for none.
const ROW_CONTROL_WIDTH: f32 = 260.0;

use super::skin_cards::{self, Card};
use crate::skin_previews::BUILT_IN;

/// Whether a settings row matches the filter query (case-insensitive).
/// An empty query matches everything, so the page reads exactly as
/// before when the search field is empty.
pub(crate) fn row_matches(needle: &str, title: &str, description: &str) -> bool {
    let needle = needle.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    title.to_lowercase().contains(&needle) || description.to_lowercase().contains(&needle)
}

/// The parts of the page, in the order the list shows them. One is open at
/// a time, and a search looks through all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Account,
    Playback,
    Equalizer,
    Appearance,
    Window,
    Visualiser,
    MiniPlayer,
    LocalFiles,
    Storage,
    Network,
    About,
}

impl Section {
    const ALL: [Self; 11] = [
        Self::Account,
        Self::Playback,
        Self::Equalizer,
        Self::Appearance,
        Self::Window,
        Self::Visualiser,
        Self::MiniPlayer,
        Self::LocalFiles,
        Self::Storage,
        Self::Network,
        Self::About,
    ];

    fn icon(self) -> Icon {
        match self {
            Self::Account => Icon::User,
            Self::Playback => Icon::CirclePlay,
            Self::Equalizer => Icon::Sliders,
            Self::Appearance => Icon::Palette,
            Self::Window => Icon::AppWindow,
            Self::Visualiser => Icon::AudioLines,
            Self::MiniPlayer => Icon::PictureInPicture,
            Self::LocalFiles => Icon::Folder,
            Self::Storage => Icon::HardDrive,
            Self::Network => Icon::Globe,
            Self::About => Icon::Info,
        }
    }

    fn title(self, locale: crate::i18n::Locale) -> std::borrow::Cow<'static, str> {
        match self {
            Self::Account => gettext(locale, "Account"),
            Self::Playback => gettext(locale, "Playback"),
            Self::Equalizer => gettext(locale, "Equalizer"),
            Self::Appearance => gettext(locale, "Appearance"),
            Self::Window => gettext(locale, "Window and startup"),
            Self::Visualiser => gettext(locale, "Visualiser"),
            Self::MiniPlayer => gettext(locale, "Mini player"),
            Self::LocalFiles => gettext(locale, "Local files"),
            Self::Storage => gettext(locale, "Storage"),
            // Translators: the settings section that holds the proxy.
            Self::Network => gettext(locale, "Network"),
            Self::About => gettext(locale, "Updates and about"),
        }
    }

    /// The line under the section's title.
    fn lead(self, locale: crate::i18n::Locale) -> std::borrow::Cow<'static, str> {
        match self {
            Self::Account => gettext(
                locale,
                "Who is signed in, and how Spotifast reaches Spotify.",
            ),
            Self::Playback => gettext(locale, "What plays, how good it sounds, and where."),
            Self::Equalizer => gettext(
                locale,
                "A ten-band equalizer for playback on this computer. It does not affect other devices.",
            ),
            Self::Appearance => gettext(locale, "Theme, colour and size."),
            Self::Window => gettext(locale, "How Spotifast sits on your desktop."),
            Self::Visualiser => gettext(locale, "Moving pictures for your music."),
            Self::MiniPlayer => gettext(locale, "A small player with skins."),
            Self::LocalFiles => gettext(locale, "Play music you already have on this computer."),
            Self::Storage => gettext(locale, "What Spotifast keeps on this computer."),
            Self::Network => gettext(locale, "Proxy for Spotifast's network requests."),
            Self::About => "".into(),
        }
    }

    /// Whether the section has anything to show now.
    fn available(self, app: &App) -> bool {
        match self {
            Self::Equalizer => app.audio_processing_available(),
            Self::Visualiser => app.visualizers_available(),
            Self::LocalFiles => !app.settings.soloist_enabled,
            _ => true,
        }
    }
}

/// Opens one section of the page, now or the next time the page shows.
pub(crate) fn open_section(ctx: &egui::Context, section: Section) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique(SETTINGS_SECTION_ID), section));
}

/// The open section: the last one chosen, while it has something to show.
fn current_section(app: &App, ctx: &egui::Context) -> Section {
    ctx.data(|data| data.get_temp::<Section>(egui::Id::unique(SETTINGS_SECTION_ID)))
        .filter(|section| section.available(app))
        .unwrap_or(Section::Playback)
}

/// Text shared by section selection and the rendered row. Conditional rows
/// participate only on the platforms and account states where they exist.
pub(super) struct RowText<'a> {
    title: std::borrow::Cow<'a, str>,
    description: std::borrow::Cow<'a, str>,
    available: bool,
}

impl<'a> RowText<'a> {
    pub(super) fn new(
        title: impl Into<std::borrow::Cow<'a, str>>,
        description: impl Into<std::borrow::Cow<'a, str>>,
    ) -> Self {
        Self {
            title: title.into(),
            description: description.into(),
            available: true,
        }
    }

    pub(super) fn when(mut self, available: bool) -> Self {
        self.available = available;
        self
    }

    fn matches(&self, needle: &str, section: &str) -> bool {
        self.available
            && (needle.is_empty()
                || section.to_lowercase().contains(needle)
                || row_matches(needle, &self.title, &self.description))
    }
}

/// The guide to writing a palette file for the themes folder.
const THEMES_GUIDE_URL: &str = "https://spotifast.rocks/settings-and-files/#custom-themes";
/// Saving the equalizer as a named preset, and deleting the saved preset
/// that is in use (#702).
fn eq_preset_controls(app: &mut App, ui: &mut egui::Ui, current: Option<&str>) {
    let palette = app.palette;
    let locale = app.locale;
    let name_id = ui.make_persistent_id("eq-preset-name");
    let mut name = ui.data(|data| data.get_temp::<String>(name_id).unwrap_or_default());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        let field = Frame::new()
            .fill(palette.surface_hover)
            .corner_radius(CornerRadius::same(theme::RADIUS))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                widgets::text_edit(
                    ui,
                    locale,
                    egui::TextEdit::singleline(&mut name)
                        .hint_text(gettext(locale, "Preset name"))
                        .font(theme::regular(14.0))
                        .frame(egui::Frame::NONE)
                        .desired_width(160.0),
                )
            })
            .inner;
        let entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let ready = !name.trim().is_empty();
        let saved = ui
            .add_enabled_ui(ready, |ui| {
                theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::Plus),
                    &gettext(locale, "Save preset"),
                    false,
                )
            })
            .inner
            .clicked();
        if ready && (saved || entered) {
            app.actions
                .push(Action::SaveEqPreset(name.trim().to_string()));
            name.clear();
        }
        if let Some(current) = current
            && theme::soft_button(
                ui,
                &palette,
                Some(Icon::Trash),
                // Translators: {name} is the name of an equalizer preset the user saved.
                &gettext(locale, "Delete “{name}”").replace("{name}", current),
                false,
            )
            .clicked()
        {
            app.actions
                .push(Action::DeleteEqPreset(current.to_string()));
        }
    });
    ui.data_mut(|data| data.insert_temp(name_id, name));
}

/// The GitHub release page of the running version, opened by About's
/// Release notes button. Every release is tagged `v` and its version.
const RELEASE_NOTES_URL: &str = concat!(
    env!("CARGO_PKG_REPOSITORY"),
    "/releases/tag/v",
    env!("CARGO_PKG_VERSION")
);

/// fastframe's site, opened by About's fastframe button. fastframe is the
/// shared desktop layer Spotifast is built on, so it is named there by name.
const FASTFRAME_URL: &str = "https://fastframe.dev";

fn section_matches(needle: &str, title: &str, rows: &[RowText<'_>]) -> bool {
    let needle = needle.trim().to_lowercase();
    rows.iter().any(|row| row.matches(&needle, title))
}

pub(super) fn filtered_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    needle: &str,
    section: &str,
    row: &RowText<'_>,
    control: impl FnOnce(&mut egui::Ui),
) {
    if row.matches(needle, section) {
        setting_line(
            ui,
            palette,
            &row.title,
            &row.description,
            0.0,
            Some(Box::new(control)),
        );
    }
}

/// `filtered_row` for a row with no control.
pub(super) fn filtered_note(
    ui: &mut egui::Ui,
    palette: &Palette,
    needle: &str,
    section: &str,
    row: &RowText<'_>,
) {
    if row.matches(needle, section) {
        setting_line(ui, palette, &row.title, &row.description, 0.0, None);
    }
}

/// `filtered_row` for a control that needs `control_width` points.
fn filtered_row_sized(
    ui: &mut egui::Ui,
    palette: &Palette,
    needle: &str,
    section: &str,
    row: &RowText<'_>,
    control_width: f32,
    control: impl FnOnce(&mut egui::Ui),
) {
    if row.matches(needle, section) {
        setting_line(
            ui,
            palette,
            &row.title,
            &row.description,
            control_width,
            Some(Box::new(control)),
        );
    }
}

/// Whether any of `rows` has something to show for the query.
fn any_matches(needle: &str, section: &str, rows: &[&RowText<'_>]) -> bool {
    rows.iter().any(|row| row.matches(needle, section))
}

/// Draws one row of a card: a hairline between it and the row above, and the
/// card's margins around `add_contents`.
pub(super) fn card_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let top = ui.cursor().top();
    if top > ui.max_rect().top() + 0.5 {
        let line = Stroke::new(1.0, palette.text.gamma_multiply(0.05));
        ui.painter().hline(ui.max_rect().x_range(), top, line);
    }
    Frame::new()
        .inner_margin(Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

pub(super) type Control<'a> = Box<dyn FnOnce(&mut egui::Ui) + 'a>;

/// A labelled row: the text on the left and the control on the right, each
/// centred in the row, or the control below the text where both do not fit.
/// The control is measured as drawn, and the row laid out again with its
/// size in the one frame that size changed.
pub(super) fn setting_line(
    ui: &mut egui::Ui,
    palette: &Palette,
    title: &str,
    description: &str,
    control_width: f32,
    control: Option<Control<'_>>,
) {
    card_row(ui, palette, |ui| {
        let id = ui.unique_id().with(("settings-line", title));
        let measured = ui
            .data(|data| data.get_temp::<Vec2>(id))
            .unwrap_or_default();
        let width = ui.available_width();
        let needed = measured.x.max(control_width);
        let beside = control.is_none()
            || (width >= ROW_STACKED_BELOW && width - needed - ROW_GAP >= ROW_TEXT_MIN_WIDTH);
        let text_width = match control {
            Some(_) if beside => width - needed - ROW_GAP,
            _ => width,
        };
        let line = |text: &str, font: egui::FontId, color: egui::Color32| {
            crate::bidi::layout(
                ui.painter(),
                text,
                font,
                color,
                text_width,
                usize::MAX,
                None,
            )
        };
        let title = line(title, theme::medium(14.5), palette.text);
        let description = (!description.is_empty())
            .then(|| line(description, theme::regular(12.5), palette.secondary));
        let text_height = title.size().y
            + description
                .as_ref()
                .map_or(0.0, |description| description.size().y + 3.0);
        let words = |ui: &mut egui::Ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.add(egui::Label::new(title));
            if let Some(description) = description {
                ui.add(egui::Label::new(description));
            }
        };
        let drawn = if beside {
            let height = text_height.max(measured.y).max(38.0);
            let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            let text_rect = Rect::from_min_size(
                pos2(rect.left(), rect.center().y - text_height / 2.0),
                vec2(text_width, text_height),
            );
            words(
                &mut ui.new_child(
                    UiBuilder::new()
                        .max_rect(text_rect)
                        .layout(Layout::top_down(Align::Min)),
                ),
            );
            let Some(control) = control else {
                return;
            };
            let room = (control_width + 16.0)
                .max(ROW_CONTROL_WIDTH)
                .max(measured.x)
                .min(width - ROW_TEXT_MIN_WIDTH - ROW_GAP);
            let control_height = if measured.y > 0.0 { measured.y } else { height };
            let control_rect = Rect::from_center_size(
                pos2(rect.right() - room / 2.0, rect.center().y),
                vec2(room, control_height),
            );
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(control_rect)
                    .layout(Layout::right_to_left(Align::Center)),
            );
            child.spacing_mut().item_spacing.x = 8.0;
            control(&mut child);
            child.min_size()
        } else {
            words(ui);
            let Some(control) = control else {
                return;
            };
            ui.add_space(10.0);
            ui.allocate_ui_with_layout(
                vec2(width, measured.y.max(1.0)),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    control(ui);
                },
            )
            .response
            .rect
            .size()
        };
        if (drawn - measured).abs().max_elem() > 0.5 {
            ui.data_mut(|data| data.insert_temp(id, drawn));
            ui.ctx().request_discard("a settings control changed size");
        }
    });
}

/// Fills a settings slider's rail up to the handle with the accent. The
/// rail keeps the theme's colours and rounding: egui carries that fill past
/// the handle's centre by the widgets' corner radius, so a pill radius here
/// would show the accent beyond the handle.
fn slider_rail_style(style: &mut egui::Style, palette: &Palette) {
    style.visuals.selection.bg_fill = palette.accent;
    style.visuals.slider_trailing_fill = true;
}

/// Shapes a settings slider's value box like the pill-shaped buttons in the
/// other settings rows.
fn slider_value_style(style: &mut egui::Style, palette: &Palette) {
    // The box sits on a card of `surface`, so it starts a step above it.
    style.visuals.widgets.inactive.bg_fill = palette.surface_hover;
    style.visuals.widgets.hovered.bg_fill = palette.surface_active;
    style.visuals.widgets.active.bg_fill = palette.surface_active;
    let pill = CornerRadius::same(14);
    for widget in [
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.open,
    ] {
        widget.corner_radius = pill;
    }
    style
        .text_styles
        .insert(egui::TextStyle::Button, theme::medium(13.0));
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
}

/// A settings slider with its value box beside it, where egui's own slider
/// would put it. The two are drawn apart so each keeps its own rounding;
/// `slider` and `value` set up each part for `number` over `range`.
fn setting_slider<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    palette: &Palette,
    number: &mut N,
    range: std::ops::RangeInclusive<N>,
    slider: impl FnOnce(egui::Slider<'_>) -> egui::Slider<'_>,
    value: impl FnOnce(egui::DragValue<'_>) -> egui::DragValue<'_>,
) -> egui::Response {
    ui.horizontal(|ui| {
        let moved = ui
            .scope(|ui| {
                slider_rail_style(ui.style_mut(), palette);
                ui.add(slider(egui::Slider::new(number, range.clone())).show_value(false))
            })
            .inner;
        let typed = ui
            .scope(|ui| {
                slider_value_style(ui.style_mut(), palette);
                ui.add(value(egui::DragValue::new(number).range(range)))
            })
            .inner;
        moved | typed
    })
    .inner
}

/// Forget the search text, so a flow that lands on a specific row (like
/// the Personal App setup) always finds that row visible and focusable.
pub(crate) fn clear_search(ctx: &egui::Context) {
    ctx.data_mut(|data| data.remove::<String>(egui::Id::unique(SETTINGS_FILTER_ID)));
}
const PROXY_DIRTY_ID: &str = "proxy-settings-dirty";

/// A frame-rate dial: 30, 60, the screen's rate once known, the current rate
/// and Uncapped. Returns the rate a move lands on.
fn frame_rate_dial(
    ui: &mut egui::Ui,
    palette: &Palette,
    locale: crate::i18n::Locale,
    screen_hz: u32,
    fps: u32,
) -> Option<u32> {
    // The dial stops at the rates worth having and passes
    // through nothing in between, the way a gear lever does.
    let stops = crate::milkdrop::fps_stops(screen_hz, fps);
    let last = stops.len().saturating_sub(1);
    let mut at = stops.iter().position(|rate| *rate == fps).unwrap_or(1);
    let labels: Vec<String> = stops
        .iter()
        .map(|rate| crate::milkdrop::fps_label(locale, *rate, screen_hz))
        .collect();
    let shown = labels.clone();
    let typed = stops.clone();
    let changed = setting_slider(
        ui,
        palette,
        &mut at,
        0..=last,
        |slider| slider.step_by(1.0),
        // A drag moves one stop every twenty points.
        |value| {
            value
                .speed(0.05)
                .custom_formatter(move |value, _| {
                    shown
                        .get((value.round().max(0.0) as usize).min(shown.len() - 1))
                        .cloned()
                        .unwrap_or_default()
                })
                .custom_parser(move |text| {
                    // A rate typed in lands on the nearest stop, since
                    // the stops are all this dial can hold.
                    let text = text.trim().to_lowercase();
                    if text.starts_with("un") {
                        return Some(typed.len().saturating_sub(1) as f64);
                    }
                    let wanted: u32 = text
                        .trim_end_matches("fps")
                        .trim()
                        .split(',')
                        .next()?
                        .trim()
                        .parse()
                        .ok()?;
                    typed
                        .iter()
                        .enumerate()
                        .filter(|(_, rate)| **rate > 0)
                        .min_by_key(|(_, rate)| rate.abs_diff(wanted))
                        .map(|(index, _)| index as f64)
                })
        },
    )
    .changed();
    if changed {
        stops.get(at).copied()
    } else {
        None
    }
}

/// A line of explanation in a card, wrapped to the width like a row's
/// description.
fn skin_note(ui: &mut egui::Ui, palette: &Palette, text: &str) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(text)
                .font(theme::regular(12.5))
                .color(palette.secondary),
        )
        .wrap(),
    );
}

/// One group of the page: its title, when it has one, and a card with its
/// rows under it.
pub(super) fn section(
    ui: &mut egui::Ui,
    palette: &Palette,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    ui.add_space(if title.is_empty() { 14.0 } else { 22.0 });
    if !title.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            theme::text(ui, title, theme::semibold(13.5), palette.secondary);
        });
        ui.add_space(8.0);
    }
    Frame::new()
        .fill(palette.surface)
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            add_contents(ui);
        });
}

/// One section in the list beside the page.
fn section_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: Icon,
    label: &str,
    on: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, label));
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    let hover = crate::motion::hover(ui.ctx(), response.id, response.hovered());
    let fill = if on { 0.10 } else { 0.05 * hover };
    ui.painter().rect_filled(
        rect,
        f32::from(theme::RADIUS),
        palette.text.gamma_multiply(fill),
    );
    let color = if on { palette.text } else { palette.secondary };
    let icon_rect =
        Rect::from_center_size(pos2(rect.left() + 19.0, rect.center().y), Vec2::splat(18.0));
    let icon_color = if on { palette.accent } else { color };
    theme::paint_icon(ui, icon, icon_rect, 18.0, icon_color);
    let galley = crate::bidi::layout(
        ui.painter(),
        label,
        theme::medium(14.0),
        color,
        rect.right() - 10.0 - icon_rect.right() - 12.0,
        1,
        Some('…'),
    );
    let at = pos2(
        icon_rect.right() + 12.0,
        rect.center().y - galley.size().y / 2.0,
    );
    ui.painter().galley(at, galley, color);
    theme::focus_ring(ui, &response);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The button that restarts local playback for what was changed, or the
/// line that says nothing waits for it.
fn apply_playback(app: &mut App, ui: &mut egui::Ui, dirty: &mut bool) {
    let palette = app.palette;
    let locale = app.locale;
    card_row(ui, &palette, |ui| {
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 38.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if *dirty {
                    let apply = gettext(locale, "Apply and restart playback");
                    if theme::pill_button(ui, &palette, &apply, true).clicked() {
                        app.actions.push(Action::RestartEngine);
                        *dirty = false;
                    }
                    let note = gettext(locale, "Restart local playback to apply these settings.");
                    skin_note(ui, &palette, &note);
                } else {
                    theme::subtle(ui, &palette, &gettext(locale, "Playback settings applied."));
                }
            },
        );
    });
}

/// What the local files row says: the folder and how many songs it holds,
/// or what a folder is for.
fn local_files_detail(app: &App) -> String {
    let locale = app.locale;
    let Some(folder) = app.settings.local_files_folder() else {
        return gettext(
            locale,
            "Play the local files your playlists list from a folder on this computer.",
        )
        .into_owned();
    };
    let folder = folder.display().to_string();
    match &app.local_files {
        Some((_, uris)) => ngettext(
            locale,
            // Translators: {count} is a number of songs, {folder} a folder on this computer.
            "{count} song in {folder}",
            "{count} songs in {folder}",
            uris.len() as u32,
        )
        .replace("{count}", &uris.len().to_string())
        .replace("{folder}", &folder),
        // Translators: {folder} is a folder on this computer.
        None => gettext(locale, "Looking for songs in {folder}…").replace("{folder}", &folder),
    }
}

/// Soloist supplies audio, while this separate Spotify approval supplies
/// library features. Reuse the existing grant without changing players.
pub(super) fn spotify_access_control(app: &mut App, ui: &mut egui::Ui) {
    use crate::backend::LocalPlayback;
    let locale = app.locale;
    let palette = app.palette;
    let (status, busy, action) = match &app.local_playback {
        LocalPlayback::Ready { .. } => (gettext(locale, "Connected"), false, None),
        LocalPlayback::Authorizing => (
            gettext(locale, "Finish authorizing in your browser."),
            true,
            None,
        ),
        LocalPlayback::Connecting => (gettext(locale, "Connecting to Spotify…"), true, None),
        LocalPlayback::WaitingForNetwork => (gettext(locale, "Waiting for network…"), true, None),
        LocalPlayback::Unavailable => ("".into(), false, Some(gettext(locale, "Authorize"))),
        LocalPlayback::Failed(_) => ("".into(), false, Some(gettext(locale, "Try again"))),
    };
    if let Some(action) = action {
        let mut response = theme::pill_button(ui, &palette, &action, true);
        if let LocalPlayback::Failed(error) = &app.local_playback {
            response = response.on_hover_text(error);
        }
        if response.clicked() {
            app.actions.push(Action::EnablePlayback);
        }
    } else {
        ui.horizontal_wrapped(|ui| {
            if busy {
                theme::spinner(ui, 14.0, palette.secondary);
            }
            let galley = crate::bidi::layout(
                ui.painter(),
                &status,
                theme::regular(13.0),
                palette.secondary,
                ui.available_width(),
                usize::MAX,
                None,
            );
            ui.add(egui::Label::new(galley));
        });
    }
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    #[cfg(feature = "demo")]
    if let Some(filter) = app.winamp.demo_settings_filter.take() {
        ui.data_mut(|data| data.insert_temp(egui::Id::unique(SETTINGS_FILTER_ID), filter));
    }
    // Setting up a personal app lands on its field, which is in Account.
    if ui
        .data(|data| data.get_temp::<bool>(egui::Id::unique(PERSONAL_APP_FOCUS_ID)))
        .unwrap_or(false)
    {
        open_section(ui.ctx(), Section::Account);
    }
    let mut filter = ui
        .data(|data| data.get_temp::<String>(egui::Id::unique(SETTINGS_FILTER_ID)))
        .unwrap_or_default();
    let before = filter.clone();
    let chosen = current_section(app, ui.ctx());
    let sections: Vec<(Section, std::borrow::Cow<'static, str>)> = Section::ALL
        .into_iter()
        .filter(|section| section.available(app))
        .map(|section| (section, section.title(locale)))
        .collect();
    let title = gettext(locale, "Settings");
    let hint = gettext(locale, "Search settings");
    let field_id = egui::Id::unique("settings-search-field");
    let full = ui.available_rect_before_wrap();
    let mut clicked = None;
    let pane = if full.width() >= SECTIONS_BESIDE_MIN {
        // The list stays where it is while the section beside it scrolls.
        let view = ui.clip_rect();
        let list = Rect::from_min_max(
            pos2(full.left(), view.top() + 24.0),
            pos2(full.left() + SECTIONS_WIDTH - 24.0, view.bottom()),
        );
        let line = full.left() + SECTIONS_WIDTH - 12.0;
        ui.painter().vline(
            line,
            view.y_range(),
            Stroke::new(1.0, palette.text.gamma_multiply(0.06)),
        );
        let mut ui = ui.new_child(
            UiBuilder::new()
                .id_salt("settings-sections")
                .max_rect(list)
                .layout(Layout::top_down(Align::Min)),
        );
        let ui = &mut ui;
        ui.spacing_mut().item_spacing.y = 0.0;
        theme::text(ui, title, theme::bold(24.0), palette.text);
        ui.add_space(14.0);
        let width = ui.available_width();
        widgets::search_field(ui, &palette, locale, field_id, &mut filter, &hint, width);
        ui.add_space(12.0);
        let sections_area = egui::ScrollArea::vertical()
            .id_salt("settings-section-list")
            .auto_shrink([false, true]);
        // Its bar runs along the line beside it, 12 points from the rows.
        widgets::EdgeList::new(ui, 12).show(ui, sections_area, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (section, label) in &sections {
                let on = filter.trim().is_empty() && *section == chosen;
                if section_button(ui, &palette, section.icon(), label, on).clicked() {
                    clicked = Some(*section);
                }
            }
            ui.add_space(12.0);
        });
        let left = full.left() + SECTIONS_WIDTH + 16.0;
        Rect::from_min_max(pos2(left, full.top() + 22.0), full.max)
    } else {
        ui.add_space(8.0);
        theme::text(ui, title, theme::bold(24.0), palette.text);
        ui.add_space(4.0);
        let width = ui.available_width();
        widgets::search_field(ui, &palette, locale, field_id, &mut filter, &hint, width);
        ui.add_space(4.0);
        let row = egui::Id::unique("settings-section-chips");
        widgets::chip_row(ui, row, palette.window, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (section, label) in &sections {
                let on = filter.trim().is_empty() && *section == chosen;
                if theme::soft_button(ui, &palette, Some(section.icon()), label, on).clicked() {
                    clicked = Some(*section);
                }
            }
        });
        ui.add_space(14.0);
        ui.available_rect_before_wrap()
    };
    let needle = filter.trim().to_lowercase();
    ui.scope_builder(
        UiBuilder::new()
            .id_salt("settings-pane")
            .max_rect(pane)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.set_max_width(ui.available_width().min(PANE_MAX_WIDTH));
            // A theme being made has the Appearance section to itself.
            if needle.is_empty() && chosen == Section::Appearance && app.theme_draft.is_some() {
                super::theme_maker::show(app, ui);
            } else {
                contents(app, ui, chosen, &needle);
            }
        },
    );
    // A new section, or a new search, starts at its top. It is drawn in the
    // next frame, which is also the first at the new offset.
    if let Some(section) = clicked {
        filter.clear();
        open_section(ui.ctx(), section);
        ui.ctx().request_repaint();
    }
    if clicked.is_some() || filter != before {
        app.restore_scroll = Some((Page::Settings.encode(), 0.0));
    }
    ui.data_mut(|data| data.insert_temp(egui::Id::unique(SETTINGS_FILTER_ID), filter));
}

/// The open section, or every row that answers the search.
fn contents(app: &mut App, ui: &mut egui::Ui, chosen: Section, needle: &str) {
    let palette = app.palette;
    let locale = app.locale;
    let searching = !needle.is_empty();
    let shows = |section: Section| searching || section == chosen;
    // A group without a title of its own goes by its section's in results.
    let heading = |section: Section| {
        if searching {
            section.title(locale)
        } else {
            "".into()
        }
    };
    ui.spacing_mut().item_spacing.y = 0.0;
    let title = if searching {
        // Translators: the heading over what a settings search found.
        gettext(locale, "Results")
    } else {
        chosen.title(locale)
    };
    theme::text(ui, title, theme::bold(26.0), palette.text);
    let lead = chosen.lead(locale);
    if !searching && !lead.is_empty() {
        ui.add_space(5.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(lead)
                    .font(theme::regular(14.0))
                    .color(palette.secondary),
            )
            .wrap(),
        );
        ui.add_space(6.0);
    }
    let dirty_id = egui::Id::unique(PLAYBACK_DIRTY_ID);
    let mut playback_dirty = ui
        .data(|data| data.get_temp::<bool>(dirty_id))
        .unwrap_or(false);
    let proxy_dirty_id = egui::Id::unique(PROXY_DIRTY_ID);
    let mut proxy_dirty = ui
        .data(|data| data.get_temp::<bool>(proxy_dirty_id))
        .unwrap_or(false);
    let mut changed = false;
    let mut any_visible = false;
    let soloist = gettext(locale, "Spotify Soloist");
    let soloist_rows = super::soloist::rows(app);
    let soloist_keywords = row_matches(
        needle,
        &soloist,
        &gettext(locale, "Playback lossless setup key download updates"),
    );
    if shows(Section::Playback)
        && (soloist_keywords || section_matches(needle, &soloist, &soloist_rows))
    {
        any_visible = true;
        // A word only the section knows shows it whole.
        let rows_needle = if soloist_keywords { "" } else { needle };
        section(ui, &palette, &soloist, |ui| {
            super::soloist::settings(app, ui, rows_needle, &soloist, &soloist_rows);
        });
    }

    let open_folder = gettext(locale, "Open folder");

    let wanted = app
        .settings
        .web_client_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string);
    let in_use = wanted
        .as_deref()
        .is_some_and(|wanted| app.web_app.as_deref() == Some(wanted));
    let account = gettext(locale, "Account");
    let sign_out = gettext(locale, "Sign out");
    let registration = gettext(locale, "Spotify registration");
    let registration_group = format!("{account} {registration}");
    let account_rows = [
        RowText::new(
            gettext(locale, "Client ID"),
            if app.shared_grant && !in_use {
                gettext(
                    locale,
                    "You're still on the shared sign-in Spotifast used before, which Spotify can stop accepting at any time. Register Spotifast to keep listening.",
                )
            } else {
                gettext(
                    locale,
                    "Spotifast connects with the Client ID you registered with Spotify.",
                )
            },
        ),
        RowText::new(
            gettext(locale, "Register Spotifast"),
            gettext(
                locale,
                "It takes about two minutes in Spotify's developer dashboard.",
            ),
        )
        .when(!in_use),
        RowText::new(
            gettext(locale, "Spotifast registered"),
            if app.shared_grant {
                gettext(
                    locale,
                    "Supported requests use your Client ID. Other requests use the shared sign-in.",
                )
            } else {
                gettext(
                    locale,
                    "Spotifast uses your Client ID for Spotify's Web API.",
                )
            },
        )
        .when(in_use),
        RowText::new(
            gettext(locale, "Authorize your Client ID"),
            gettext(
                locale,
                "Spotify opens in your browser to verify the account.",
            ),
        )
        .when(!in_use && wanted.is_some()),
    ];
    if shows(Section::Account) && row_matches(needle, &format!("{sign_out} {account}"), "") {
        any_visible = true;
        section(ui, &palette, &heading(Section::Account), |ui| {
            Frame::new().inner_margin(Margin::same(18)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    let avatar = app.user.as_ref().and_then(|user| {
                        pick_image(&user.images, app.art_px(64.0)).map(str::to_string)
                    });
                    widgets::cover(ui, &palette, avatar.as_deref(), 64.0, 32.0, Icon::User);
                    ui.vertical(|ui| {
                        let name = app
                            .user
                            .as_ref()
                            .map(|user| user.name().to_string())
                            .unwrap_or_default();
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.add_space(8.0);
                        theme::text(ui, name, theme::bold(19.0), palette.text);
                        let product = app
                            .user
                            .as_ref()
                            .and_then(|user| user.product.clone())
                            .map(|product| match product.as_str() {
                                "premium" => "Spotify Premium".to_string(),
                                "free" | "open" => {
                                    gettext(locale, "Spotify Free, local playback needs Premium")
                                        .into_owned()
                                }
                                other => other.to_string(),
                            })
                            .unwrap_or_default();
                        theme::text(ui, product, theme::regular(13.0), palette.secondary);
                        if let Some(username) =
                            app.local.connected.then(|| app.local.username.clone())
                            && !username.is_empty()
                        {
                            theme::text(
                                ui,
                                // Translators: {username} is the Spotify account's user name.
                                gettext(locale, "Connected as {username}")
                                    .replace("{username}", &username),
                                theme::regular(12.0),
                                palette.dim,
                            );
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::pill_button(ui, &palette, &sign_out, false).clicked() {
                            app.actions.push(Action::SignOut);
                        }
                    });
                });
            });
        });
    }
    if shows(Section::Account) && section_matches(needle, &registration_group, &account_rows) {
        any_visible = true;
        section(ui, &palette, &registration, |ui| {
            // What is typed stays a draft while it is empty: clearing the
            // field must not forget the app the session signs in with.
            let draft_id = egui::Id::unique("personal-web-client-id-draft");
            let mut client_id = ui
                .data(|data| data.get_temp::<String>(draft_id))
                .unwrap_or_else(|| app.settings.web_client_id.clone().unwrap_or_default());
            filtered_row(
                ui,
                &palette,
                needle,
                &registration_group,
                &account_rows[0],
                |ui| {
                    let response = Frame::new()
                        .fill(palette.surface_hover)
                        .corner_radius(CornerRadius::same(theme::RADIUS))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            widgets::text_edit(
                                ui,
                                app.locale,
                                egui::TextEdit::singleline(&mut client_id)
                                    .id(egui::Id::unique("personal-web-client-id"))
                                    .hint_text(
                                        egui::RichText::new(gettext(locale, "Client ID"))
                                            .color(palette.dim),
                                    )
                                    .font(theme::regular(13.0))
                                    .frame(egui::Frame::NONE)
                                    .desired_width(200.0),
                            )
                        })
                        .inner;
                    if ui
                        .data_mut(|data| {
                            data.remove_temp::<bool>(egui::Id::unique(PERSONAL_APP_FOCUS_ID))
                        })
                        .unwrap_or(false)
                    {
                        response.scroll_to_me(Some(Align::Center));
                        response.request_focus();
                    }
                    if response.changed() {
                        let trimmed = client_id.trim().to_string();
                        if trimmed.is_empty() {
                            ui.data_mut(|data| data.insert_temp(draft_id, client_id.clone()));
                        } else {
                            ui.data_mut(|data| data.remove_temp::<String>(draft_id));
                            app.settings.web_client_id = Some(trimmed);
                            changed = true;
                        }
                    }
                },
            );
            filtered_row(
                ui,
                &palette,
                needle,
                &registration_group,
                &account_rows[1],
                |ui| {
                    if theme::pill_button(ui, &palette, &gettext(locale, "Setup guide"), false)
                        .clicked()
                    {
                        app.actions.push(Action::OpenUrl(
                            "https://spotifast.rocks/getting-started/#make-a-spotify-app".into(),
                        ));
                    }
                },
            );
            if in_use {
                filtered_row(
                    ui,
                    &palette,
                    needle,
                    &registration_group,
                    &account_rows[2],
                    |_| {},
                );
            } else if wanted.is_some() {
                filtered_row(
                    ui,
                    &palette,
                    needle,
                    &registration_group,
                    &account_rows[3],
                    |ui| {
                        if theme::pill_button(ui, &palette, &gettext(locale, "Authorize"), true)
                            .clicked()
                        {
                            app.actions.push(Action::ConfigurePersonalWebApp);
                        }
                    },
                );
            }
        });
    }

    let (status, detail, action) = match &app.local_playback {
        crate::backend::LocalPlayback::Ready { .. } => (
            pgettext(locale, "playback status", "Ready"),
            gettext(locale, "This computer is a Spotify Connect device."),
            None,
        ),
        crate::backend::LocalPlayback::Authorizing => (
            pgettext(locale, "playback status", "Setting up"),
            gettext(locale, "Finish authorizing in your browser."),
            None,
        ),
        crate::backend::LocalPlayback::Connecting => (
            pgettext(locale, "playback status", "Connecting"),
            gettext(locale, "Connecting to Spotify…"),
            None,
        ),
        crate::backend::LocalPlayback::WaitingForNetwork => (
            pgettext(locale, "playback status", "Waiting for network"),
            gettext(
                locale,
                "Waiting for network connectivity to resume playback.",
            ),
            None,
        ),
        crate::backend::LocalPlayback::Failed(message) => (
            pgettext(locale, "playback status", "Unavailable"),
            message.clone().into(),
            Some(gettext(locale, "Try again")),
        ),
        crate::backend::LocalPlayback::Unavailable => (
            pgettext(locale, "playback status", "Not set up"),
            gettext(
                locale,
                "Requires Spotify Premium and a one-time browser sign-in.",
            ),
            Some(gettext(locale, "Enable playback here")),
        ),
    };
    let built_in = !app.settings.soloist_enabled;
    let audio_processing = app.audio_processing_available();
    let visualizers = app.visualizers_available();
    let playback = gettext(locale, "Playback on this computer");
    let normalize_volume = gettext(locale, "Normalize volume");
    let autoplay = gettext(locale, "Autoplay");
    let gapless = gettext(locale, "Gapless playback");
    let keep_playing = gettext(locale, "Keep music playing when the window closes");
    let audio_cache = gettext(locale, "Audio cache");
    let show_in_dock = gettext(locale, "Show in Dock");
    let start_with_computer = gettext(locale, "Start with your computer");
    let start_choice = app.start_with_computer();
    let start_detail = start_with_computer_detail(
        locale,
        app.autostart,
        start_choice,
        app.settings.keep_playing_in_background,
    );
    let start_available = app
        .autostart
        .is_some_and(|state| state != fastframe_autostart::State::Unsupported);
    let mut playback_rows = [
        RowText::new(
            // Translators: {status} is a playback state such as Ready or Not set up.
            gettext(locale, "Status: {status}").replace("{status}", &status),
            detail,
        ),
        RowText::new(
            gettext(locale, "Device name"),
            gettext(locale, "How this computer appears in Spotify Connect."),
        ),
        RowText::new(
            gettext(locale, "Audio quality"),
            gettext(locale, "Higher bitrates use more data and cache space."),
        ),
        RowText::new(
            normalize_volume.clone(),
            gettext(locale, "Keep loud and quiet tracks at a similar level."),
        ),
        RowText::new(
            autoplay.clone(),
            gettext(locale, "Keep playing similar songs when your music ends."),
        ),
        RowText::new(
            gapless.clone(),
            gettext(locale, "Play tracks without silence between them."),
        ),
        RowText::new(
            keep_playing.clone(),
            super::keys::platform_shortcut(
                &gettext(
                    locale,
                    "Spotifast hides to the system tray. Quit from the tray menu or with Ctrl+Q.",
                ),
                // macOS has a menu bar where the others have a tray (#1006).
                &gettext(
                    locale,
                    "Spotifast hides to the menu bar. Quit from its menu-bar icon or with Cmd+Q.",
                ),
            )
            .to_owned(),
        ),
        RowText::new(
            gettext(locale, "Output buffer"),
            gettext(
                locale,
                "More buffering can prevent clicks on busy computers. Less buffering makes controls respond sooner.",
            ),
        )
        .when(cfg!(windows)),
        RowText::new(
            audio_cache.clone(),
            gettext(locale, "Save downloaded audio for later playback."),
        ),
        RowText::new(
            gettext(locale, "Apply and restart playback"),
            gettext(locale, "Restart local playback to apply these settings."),
        )
        .when(playback_dirty),
        RowText::new(gettext(locale, "Playback settings applied"), "").when(!playback_dirty),
        RowText::new(
            gettext(locale, "MacBook notch widget"),
            gettext(
                locale,
                "Show interactive Now Playing widget when hovering over the notch.",
            ),
        )
        .when(cfg!(target_os = "macos")),
        RowText::new(gettext(locale, "Local files"), local_files_detail(app)),
        RowText::new(
            show_in_dock.clone(),
            gettext(
                locale,
                "When off, Spotifast lives in the menu bar and leaves Cmd+Tab. Open it from its menu-bar icon.",
            ),
        )
        .when(cfg!(target_os = "macos")),
        // The macOS menu bar already draws its icon black or white to match.
        RowText::new(
            gettext(locale, "Tray icon"),
            gettext(locale, "White or black can match your panel or taskbar."),
        )
        .when(!cfg!(target_os = "macos")),
        RowText::new(start_with_computer.clone(), start_detail).when(start_available),
    ];
    for index in [0, 1, 2, 3, 4, 5, 7, 8, 9, 10, 12] {
        playback_rows[index].available &= built_in;
    }
    let player_rows = [0, 1, 2, 3, 4, 5, 7, 9, 10].map(|index| &playback_rows[index]);
    if shows(Section::Playback) && any_matches(needle, &playback, &player_rows) {
        any_visible = true;
        section(ui, &palette, &playback, |ui| {
            filtered_row(ui, &palette, needle, &playback, &playback_rows[0], |ui| {
                if let Some(label) = action {
                    if theme::pill_button(ui, &palette, &label, true).clicked() {
                        app.actions.push(Action::EnablePlayback);
                    }
                } else if app.local_ready
                    && theme::soft_button(
                        ui,
                        &palette,
                        Some(Icon::Refresh),
                        &gettext(locale, "Reconnect"),
                        false,
                    )
                    .clicked()
                {
                    app.actions.push(Action::RestartEngine);
                }
            });
            filtered_row(ui, &palette, needle, &playback, &playback_rows[1], |ui| {
                let response = Frame::new()
                    .fill(palette.surface_hover)
                    .corner_radius(CornerRadius::same(theme::RADIUS))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        widgets::text_edit(
                            ui,
                            locale,
                            egui::TextEdit::singleline(&mut app.settings.device_name)
                                .font(theme::regular(14.0))
                                .frame(egui::Frame::NONE)
                                .desired_width(200.0),
                        )
                    })
                    .inner;
                if response.changed() {
                    changed = true;
                    playback_dirty = true;
                }
            });
            // Normal to Very high, left to right when side by side and top
            // to bottom in a column.
            let choices = [
                (96u16, gettext(locale, "Normal · 96 kbps")),
                (160, gettext(locale, "High · 160 kbps")),
                (320, gettext(locale, "Very high · 320 kbps")),
            ];
            let choice_gap = 6.0;
            let choices_width = choices
                .iter()
                .map(|(_, label)| theme::soft_button_width(ui, label))
                .sum::<f32>()
                + choice_gap * (choices.len() - 1) as f32;
            filtered_row_sized(
                ui,
                &palette,
                needle,
                &playback,
                &playback_rows[2],
                choices_width,
                |ui| {
                    let mut choose = |ui: &mut egui::Ui, kbps: u16, label: &str| {
                        if theme::soft_button(
                            ui,
                            &palette,
                            None,
                            label,
                            app.settings.bitrate == kbps,
                        )
                        .clicked()
                            && app.settings.bitrate != kbps
                        {
                            app.settings.bitrate = kbps;
                            changed = true;
                            playback_dirty = true;
                        }
                    };
                    if ui.available_width() >= choices_width {
                        // Laid right to left, so the last choice goes first.
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = choice_gap;
                            for (kbps, label) in choices.iter().rev() {
                                choose(ui, *kbps, label);
                            }
                        });
                    } else {
                        // Too narrow even for a line of their own: a column.
                        ui.with_layout(Layout::top_down(Align::Max), |ui| {
                            ui.spacing_mut().item_spacing.y = choice_gap;
                            for (kbps, label) in &choices {
                                choose(ui, *kbps, label);
                            }
                        });
                    }
                },
            );
            filtered_row(ui, &palette, needle, &playback, &playback_rows[3], |ui| {
                if widgets::switch(
                    ui,
                    &palette,
                    &normalize_volume,
                    &mut app.settings.normalisation,
                )
                .changed()
                {
                    changed = true;
                    playback_dirty = true;
                }
            });
            filtered_row(ui, &palette, needle, &playback, &playback_rows[4], |ui| {
                if widgets::switch(ui, &palette, &autoplay, &mut app.settings.autoplay).changed() {
                    changed = true;
                    playback_dirty = true;
                }
            });
            filtered_row(ui, &palette, needle, &playback, &playback_rows[5], |ui| {
                if widgets::switch(ui, &palette, &gapless, &mut app.settings.gapless).changed() {
                    changed = true;
                    playback_dirty = true;
                }
            });
            #[cfg(windows)]
            filtered_row(ui, &palette, needle, &playback, &playback_rows[7], |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let current = app.settings.audio_buffer_ms;
                    for ms in [50u32, 100, 200] {
                        let label = format!("{ms} ms");
                        if theme::soft_button(ui, &palette, None, &label, current == ms).clicked()
                            && current != ms
                        {
                            app.settings.audio_buffer_ms = ms;
                            changed = true;
                            playback_dirty = true;
                        }
                    }
                });
            });
            if playback_dirty
                || playback_rows[9].matches(needle, &playback)
                || playback_rows[10].matches(needle, &playback)
            {
                apply_playback(app, ui, &mut playback_dirty);
            }
        });
    }

    let appearance = gettext(locale, "Appearance");
    let theme_title = gettext(locale, "Theme");
    let theme_group = format!("{appearance} {theme_title}");
    let size_title = gettext(locale, "Size and language");
    let size_group = format!("{appearance} {size_title}");
    // Translators: the settings for how lists of songs and the library look.
    let lists_title = gettext(locale, "Lists");
    let lists_group = format!("{appearance} {lists_title}");
    let theme_guide = gettext(locale, "How to make a theme");
    let themes_folder = gettext(locale, "Open themes folder");
    let accent_from_art = gettext(locale, "Colour from album art");
    let sidebar_compact = gettext(locale, "Compact library sidebar");
    let tracklist_compact = gettext(locale, "Compact track list");
    let middle_click = gettext(locale, "Middle-click autoscroll");
    let custom_titlebar = gettext(locale, "Custom title bar");
    let show_custom_titlebar = cfg!(target_os = "linux") || app.windows_controls_visible();
    let player_bar_vis = gettext(locale, "Player bar visualiser");
    let player_bar_vis_click = gettext(locale, "Click player bar to change visualiser");
    // Follow system's own light and dark palettes. Omarchy's palette already
    // follows the desktop, so they are offered only without it.
    let show_pair = app.settings.custom_theme.is_none()
        && app.settings.theme == ThemeChoice::System
        && !app.custom_themes.follows_omarchy();
    let pair_row = |base: fastframe_theme::Base| {
        let (title, usage) = match base {
            fastframe_theme::Base::Light => (
                gettext(locale, "Light mode theme"),
                gettext(
                    locale,
                    "Used while your computer is in light mode. Only light themes are listed.",
                ),
            ),
            fastframe_theme::Base::Dark => (
                gettext(locale, "Dark mode theme"),
                gettext(
                    locale,
                    "Used while your computer is in dark mode. Only dark themes are listed.",
                ),
            ),
        };
        let detail = theme::pair_detail(&app.custom_themes, locale, &app.settings.theme_pair, base);
        RowText::new(title, if detail.is_empty() { usage } else { detail }).when(show_pair)
    };
    let mut appearance_rows = [
        RowText::new(theme_title.clone(), {
            let detail = theme::catalog_detail(
                &app.custom_themes,
                locale,
                app.settings.custom_theme.as_deref(),
            );
            if !detail.is_empty() {
                detail
            } else if app.custom_themes.follows_omarchy() {
                gettext(locale, "Follow system uses your Omarchy colours.")
            } else {
                gettext(
                    locale,
                    "Follow system uses your desktop's light or dark appearance.",
                )
            }
        }),
        RowText::new(
            gettext(locale, "Language"),
            gettext(
                locale,
                "System follows your computer's language. Untranslated text stays in English.",
            ),
        ),
        RowText::new(
            accent_from_art.clone(),
            gettext(
                locale,
                "Use the current cover's colour on the player bar.",
            ),
        ),
        RowText::new(
            sidebar_compact.clone(),
            gettext(locale, "Show names without covers in the sidebar."),
        ),
        RowText::new(
            tracklist_compact.clone(),
            gettext(locale, "Show each track on one line without a cover."),
        ),
        RowText::new(
            gettext(locale, "Interface zoom"),
            super::keys::platform_shortcut(
                &gettext(
                    locale,
                    "Ctrl+Plus and Ctrl+Minus work anywhere; Ctrl+0 resets.",
                ),
                &gettext(
                    locale,
                    "Cmd+Plus and Cmd+Minus work anywhere; Cmd+0 resets.",
                ),
            )
            .to_owned(),
        ),
        RowText::new(
            middle_click.clone(),
            gettext(
                locale,
                "Middle-click a list, then move the pointer to scroll it. Off by default, because a middle click usually pastes on Linux.",
            ),
        )
        .when(cfg!(target_os = "linux")),
        RowText::new(
            custom_titlebar.clone(),
            gettext(
                locale,
                "Draw Spotifast's own title bar and window buttons instead of the desktop's.",
            ),
        )
        .when(show_custom_titlebar),
        RowText::new(
            player_bar_vis.clone(),
            gettext(
                locale,
                "Show the song moving behind the player bar's controls. It shows only music playing on this computer, not on a speaker or another device.",
            ),
        ),
        RowText::new(
            player_bar_vis_click.clone(),
            gettext(locale, "Allow clicks on empty player bar space to cycle the visualiser."),
        ),
        RowText::new(
            gettext(locale, "Frame rate"),
            gettext(
                locale,
                "How often the player bar and mini player visualisers draw. Lower rates use fewer resources. MilkDrop has its own.",
            ),
        ),
        pair_row(fastframe_theme::Base::Light),
        pair_row(fastframe_theme::Base::Dark),
        RowText::new(
            gettext(locale, "Themes folder"),
            gettext(
                locale,
                "Every theme is a small file. Drop in one from someone else, or share yours.",
            ),
        ),
    ];
    for index in [8, 9, 10] {
        appearance_rows[index].available &= visualizers;
    }
    let equalizer = gettext(locale, "Equalizer");
    let equalizer_rows = [
        RowText::new(
            equalizer.clone(),
            gettext(
                locale,
                "A ten-band equalizer for playback on this computer. It does not affect other devices.",
            ),
        ),
        RowText::new(
            format!(
                "{} {} {} dB",
                gettext(locale, "Presets"),
                // Translators: a search keyword for the equalizer's preamplifier slider.
                gettext(locale, "Preamp"),
                // Translators: a search keyword for the equalizer's frequency band sliders.
                gettext(locale, "Bands"),
            ),
            crate::eq::PRESETS
                .iter()
                .map(|preset| preset.name)
                .chain(
                    app.settings
                        .eq_user_presets
                        .iter()
                        .map(|preset| preset.name.as_str()),
                )
                .chain([
                    // Translators: a search keyword for saving equalizer presets.
                    gettext(locale, "Save preset").as_ref(),
                ])
                .collect::<Vec<_>>()
                .join(" "),
        ),
    ];
    if audio_processing
        && shows(Section::Equalizer)
        && section_matches(needle, &equalizer, &equalizer_rows)
    {
        any_visible = true;
        if equalizer_rows[0].matches(needle, &equalizer) {
            section(ui, &palette, &heading(Section::Equalizer), |ui| {
                filtered_row(ui, &palette, needle, &equalizer, &equalizer_rows[0], |ui| {
                    let mut on = app.settings.eq_on;
                    if widgets::switch(ui, &palette, &equalizer, &mut on).changed() {
                        app.actions.push(Action::ToggleEq);
                    }
                });
            });
        }
        if equalizer_rows[1].matches(needle, &equalizer) {
            // The built-in presets, then the ones saved here (#702), which
            // carry their preamp too and are the current one when both match.
            let built_in = crate::eq::PRESETS.len();
            let user_presets = app.settings.eq_user_presets.clone();
            let names: Vec<(usize, &str)> = crate::eq::PRESETS
                .iter()
                .map(|preset| preset.name)
                .chain(user_presets.iter().map(|preset| preset.name.as_str()))
                .enumerate()
                .collect();
            let current_user = user_presets.iter().position(|preset| {
                preset.bands_db == app.settings.eq_bands_db
                    && preset.preamp_db == app.settings.eq_preamp_db
            });
            let current = current_user
                .map(|index| built_in + index)
                .or_else(|| {
                    crate::eq::PRESETS
                        .iter()
                        .position(|preset| preset.bands_db == app.settings.eq_bands_db)
                })
                .unwrap_or(usize::MAX);
            section(ui, &palette, &gettext(locale, "Presets"), |ui| {
                card_row(ui, &palette, |ui| {
                    ui.add_space(6.0);
                    ui.spacing_mut().item_spacing.y = 8.0;
                    if let Some(picked) = widgets::wrapped_chips(ui, &palette, &names, current) {
                        app.actions.push(match picked.checked_sub(built_in) {
                            Some(user) => {
                                Action::ApplyUserEqPreset(user_presets[user].name.clone())
                            }
                            None => Action::ApplyEqPreset(picked),
                        });
                    }
                    ui.add_space(4.0);
                    eq_preset_controls(
                        app,
                        ui,
                        current_user.map(|index| user_presets[index].name.as_str()),
                    );
                    ui.add_space(6.0);
                });
            });
            section(ui, &palette, &gettext(locale, "Bands"), |ui| {
                card_row(ui, &palette, |ui| {
                    ui.add_space(6.0);
                    eq_curve(ui, &palette, &crate::app::eq_settings(&app.settings));
                    ui.add_space(14.0);
                    let sliders = crate::eq::BANDS.len() + 1;
                    let spare = ui.available_width() - sliders as f32 * EQ_SLIDER_WIDTH;
                    let gap = (spare / (sliders - 1) as f32).max(2.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        let on = app.settings.eq_on;
                        let mut preamp = app.settings.eq_preamp_db;
                        if eq_slider(
                            ui,
                            &palette,
                            // Translators: short label under the equalizer's preamplifier slider.
                            &pgettext(locale, "equalizer", "Pre"),
                            &mut preamp,
                            on,
                        ) {
                            app.actions.push(Action::SetEqPreamp(preamp));
                        }
                        for (band, hz) in crate::eq::BANDS.iter().enumerate() {
                            let mut gain = app.settings.eq_bands_db[band];
                            if eq_slider(ui, &palette, &hertz(*hz), &mut gain, on) {
                                app.actions.push(Action::SetEqBand(band, gain));
                            }
                        }
                    });
                    ui.add_space(4.0);
                });
            });
        }
    }

    let theme_rows = [0, 11, 12, 13, 2].map(|index| &appearance_rows[index]);
    // Another theme cannot be chosen from a search while one is being made.
    if shows(Section::Appearance)
        && app.theme_draft.is_none()
        && any_matches(needle, &theme_group, &theme_rows)
    {
        any_visible = true;
        section(ui, &palette, &theme_title, |ui| {
            filtered_row_sized(
                ui,
                &palette,
                needle,
                &theme_group,
                &appearance_rows[0],
                200.0,
                |ui| {
                    let selected = app
                        .settings
                        .custom_theme
                        .as_deref()
                        .map(|filename| fastframe_theme::display_name(filename).into())
                        .unwrap_or_else(|| app.settings.theme.label(locale));
                    let response = egui::ComboBox::from_id_salt("appearance_theme")
                        .popup_style(theme::edge_bar_menu())
                        .selected_text(selected.as_ref())
                        .width(200.0_f32.min(ui.available_width()))
                        .show_ui(ui, |ui| {
                            for choice in ThemeChoice::ALL {
                                if ui
                                    .selectable_label(
                                        app.settings.custom_theme.is_none()
                                            && app.settings.theme == choice,
                                        choice.label(locale).as_ref(),
                                    )
                                    .clicked()
                                {
                                    app.actions.push(Action::SetTheme(choice));
                                }
                            }
                            if app.custom_themes.picker_themes().next().is_some() {
                                ui.separator();
                            }
                            for theme in app.custom_themes.picker_themes() {
                                if ui
                                    .selectable_label(
                                        app.settings.custom_theme.as_deref()
                                            == Some(theme.filename.as_str()),
                                        fastframe_theme::display_name(&theme.filename),
                                    )
                                    .clicked()
                                {
                                    app.actions
                                        .push(Action::SetCustomTheme(theme.filename.clone()));
                                }
                            }
                        });
                    response.response.widget_info(|| {
                        let mut info = egui::WidgetInfo::labeled(
                            egui::Role::ComboBox,
                            ui.is_enabled(),
                            theme_title.as_ref(),
                        );
                        info.current_text_value = Some(selected.to_string());
                        info
                    });
                },
            );
            // Follow system has a grid under each of its two rows instead.
            if !show_pair && appearance_rows[0].matches(needle, &theme_group) {
                theme_grid(app, ui, None);
            }
            for (row, base) in [
                (&appearance_rows[11], fastframe_theme::Base::Light),
                (&appearance_rows[12], fastframe_theme::Base::Dark),
            ] {
                filtered_row(ui, &palette, needle, &theme_group, row, |ui| {
                    pair_picker(app, ui, base, &row.title);
                });
                if row.matches(needle, &theme_group) {
                    theme_grid(app, ui, Some(base));
                }
            }
            // The guide to writing a theme sits beside the folder it goes in,
            // and above it when both do not fit.
            let gap = 6.0;
            let both = theme::soft_button_width(ui, &theme_guide)
                + theme::soft_button_width(ui, &themes_folder)
                + 2.0 * 21.0
                + gap;
            filtered_row_sized(
                ui,
                &palette,
                needle,
                &theme_group,
                &appearance_rows[13],
                both,
                |ui| {
                    let button = |ui: &mut egui::Ui, icon: Icon, label: &str| {
                        theme::soft_button(ui, &palette, Some(icon), label, false).clicked()
                    };
                    let (open_guide, open_folder) = if ui.available_width() >= both {
                        ui.spacing_mut().item_spacing.x = gap;
                        // Laid right to left, so the last button goes first.
                        let folder = button(ui, Icon::ExternalLink, &themes_folder);
                        (button(ui, Icon::Globe, &theme_guide), folder)
                    } else {
                        ui.with_layout(Layout::top_down(Align::Max), |ui| {
                            ui.spacing_mut().item_spacing.y = gap;
                            (
                                button(ui, Icon::Globe, &theme_guide),
                                button(ui, Icon::ExternalLink, &themes_folder),
                            )
                        })
                        .inner
                    };
                    if open_guide {
                        app.actions.push(Action::OpenUrl(THEMES_GUIDE_URL.into()));
                    }
                    if open_folder {
                        app.actions.push(Action::OpenThemesFolder);
                    }
                },
            );
            filtered_row(
                ui,
                &palette,
                needle,
                &theme_group,
                &appearance_rows[2],
                |ui| {
                    if widgets::switch(
                        ui,
                        &palette,
                        &accent_from_art,
                        &mut app.settings.accent_from_art,
                    )
                    .changed()
                    {
                        changed = true;
                    }
                },
            );
        });
    }
    let size_rows = [&appearance_rows[5], &appearance_rows[1]];
    if shows(Section::Appearance) && any_matches(needle, &size_group, &size_rows) {
        any_visible = true;
        section(ui, &palette, &size_title, |ui| {
            filtered_row(
                ui,
                &palette,
                needle,
                &size_group,
                &appearance_rows[5],
                |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let mut zoom = app.settings.zoom;
                        if theme::soft_button(ui, &palette, None, "+", false).clicked() {
                            zoom = (zoom + 0.1).min(2.5);
                        }
                        theme::text(
                            ui,
                            format!("{:.0}%", zoom * 100.0),
                            theme::medium(13.5),
                            palette.text,
                        );
                        if theme::soft_button(ui, &palette, None, "-", false).clicked() {
                            zoom = (zoom - 0.1).max(0.5);
                        }
                        if (zoom - app.settings.zoom).abs() > 0.001 {
                            app.settings.zoom = zoom;
                            ui.ctx().set_zoom_factor(zoom);
                            app.mark_settings_dirty();
                        }
                    });
                },
            );
            filtered_row(
                ui,
                &palette,
                needle,
                &size_group,
                &appearance_rows[1],
                |ui| language_picker(app, ui),
            );
        });
    }
    let list_rows = [&appearance_rows[3], &appearance_rows[4]];
    if shows(Section::Appearance) && any_matches(needle, &lists_group, &list_rows) {
        any_visible = true;
        section(ui, &palette, &lists_title, |ui| {
            filtered_row(
                ui,
                &palette,
                needle,
                &lists_group,
                &appearance_rows[3],
                |ui| {
                    if widgets::switch(
                        ui,
                        &palette,
                        &sidebar_compact,
                        &mut app.settings.sidebar_compact,
                    )
                    .changed()
                    {
                        changed = true;
                    }
                },
            );
            filtered_row(
                ui,
                &palette,
                needle,
                &lists_group,
                &appearance_rows[4],
                |ui| {
                    if widgets::switch(
                        ui,
                        &palette,
                        &tracklist_compact,
                        &mut app.settings.tracklist_compact,
                    )
                    .changed()
                    {
                        changed = true;
                    }
                },
            );
        });
    }

    let window = Section::Window.title(locale);
    let window_rows = [
        &playback_rows[6],
        &playback_rows[15],
        &playback_rows[14],
        &playback_rows[13],
        &playback_rows[11],
        &appearance_rows[7],
        &appearance_rows[6],
    ];
    if shows(Section::Window) && any_matches(needle, &window, &window_rows) {
        any_visible = true;
        section(ui, &palette, &heading(Section::Window), |ui| {
            filtered_row(ui, &palette, needle, &window, &playback_rows[6], |ui| {
                if widgets::switch(
                    ui,
                    &palette,
                    &keep_playing,
                    &mut app.settings.keep_playing_in_background,
                )
                .changed()
                {
                    changed = true;
                }
            });
            if start_available {
                start_with_computer_row(
                    app,
                    ui,
                    &palette,
                    needle,
                    &window,
                    &playback_rows[15],
                    start_choice,
                );
            }
            {
                use crate::settings::TrayIcon;
                let choices = [
                    (TrayIcon::Colour, pgettext(locale, "tray icon", "Colour")),
                    (TrayIcon::White, pgettext(locale, "tray icon", "White")),
                    (TrayIcon::Black, pgettext(locale, "tray icon", "Black")),
                ];
                let choice_gap = 6.0;
                let choices_width = choices
                    .iter()
                    .map(|(_, label)| theme::soft_button_width(ui, label))
                    .sum::<f32>()
                    + choice_gap * (choices.len() - 1) as f32;
                filtered_row_sized(
                    ui,
                    &palette,
                    needle,
                    &window,
                    &playback_rows[14],
                    choices_width,
                    |ui| {
                        let mut choose = |ui: &mut egui::Ui, icon: TrayIcon, label: &str| {
                            if theme::soft_button(
                                ui,
                                &palette,
                                None,
                                label,
                                app.settings.tray_icon == icon,
                            )
                            .clicked()
                                && app.settings.tray_icon != icon
                            {
                                app.settings.tray_icon = icon;
                                changed = true;
                            }
                        };
                        if ui.available_width() >= choices_width {
                            // Laid right to left, so the last choice goes first.
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = choice_gap;
                                for (icon, label) in choices.iter().rev() {
                                    choose(ui, *icon, label);
                                }
                            });
                        } else {
                            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                                ui.spacing_mut().item_spacing.y = choice_gap;
                                for (icon, label) in &choices {
                                    choose(ui, *icon, label);
                                }
                            });
                        }
                    },
                );
            }
            // Applied by the app's next pass (App::sync_dock_icon).
            #[cfg(target_os = "macos")]
            filtered_row(ui, &palette, needle, &window, &playback_rows[13], |ui| {
                if widgets::switch(
                    ui,
                    &palette,
                    &show_in_dock,
                    &mut app.settings.mac_show_in_dock,
                )
                .changed()
                {
                    changed = true;
                }
            });
            #[cfg(target_os = "macos")]
            filtered_row(ui, &palette, needle, &window, &playback_rows[11], |ui| {
                if widgets::switch(
                    ui,
                    &palette,
                    &gettext(locale, "MacBook notch widget"),
                    &mut app.settings.mac_notch_widget,
                )
                .changed()
                {
                    changed = true;
                }
            });
            if show_custom_titlebar {
                filtered_row(ui, &palette, needle, &window, &appearance_rows[7], |ui| {
                    let mut custom = app.settings.custom_titlebar;
                    if widgets::switch(ui, &palette, &custom_titlebar, &mut custom).changed() {
                        app.actions.push(Action::SetCustomTitlebar(custom));
                    }
                });
            }
            if cfg!(target_os = "linux") {
                filtered_row(ui, &palette, needle, &window, &appearance_rows[6], |ui| {
                    if widgets::switch(
                        ui,
                        &palette,
                        &middle_click,
                        &mut app.settings.middle_click_autoscroll,
                    )
                    .changed()
                    {
                        changed = true;
                    }
                });
            }
        });
    }

    let visualiser = Section::Visualiser.title(locale);
    let player_bar = gettext(locale, "Player bar");
    let player_bar_group = format!("{visualiser} {player_bar}");
    let player_bar_rows = [8, 9, 10].map(|index| &appearance_rows[index]);
    if shows(Section::Visualiser) && any_matches(needle, &player_bar_group, &player_bar_rows) {
        any_visible = true;
        section(ui, &palette, &player_bar, |ui| {
            {
                use crate::settings::PlayerBarVis;
                let choices = [
                    (PlayerBarVis::Off, gettext(locale, "Off")),
                    (PlayerBarVis::Spectrum, gettext(locale, "Spectrum")),
                    (PlayerBarVis::Waveform, gettext(locale, "Waveform")),
                ];
                let choice_gap = 6.0;
                let choices_width = choices
                    .iter()
                    .map(|(_, label)| theme::soft_button_width(ui, label))
                    .sum::<f32>()
                    + choice_gap * (choices.len() - 1) as f32;
                filtered_row_sized(
                    ui,
                    &palette,
                    needle,
                    &player_bar_group,
                    &appearance_rows[8],
                    choices_width,
                    |ui| {
                        let mut choose = |ui: &mut egui::Ui, mode: PlayerBarVis, label: &str| {
                            if theme::soft_button(
                                ui,
                                &palette,
                                None,
                                label,
                                app.settings.player_bar_vis == mode,
                            )
                            .clicked()
                                && app.settings.player_bar_vis != mode
                            {
                                app.settings.player_bar_vis = mode;
                                changed = true;
                            }
                        };
                        if ui.available_width() >= choices_width {
                            // Laid right to left, so the last choice goes first.
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = choice_gap;
                                for (mode, label) in choices.iter().rev() {
                                    choose(ui, *mode, label);
                                }
                            });
                        } else {
                            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                                ui.spacing_mut().item_spacing.y = choice_gap;
                                for (mode, label) in &choices {
                                    choose(ui, *mode, label);
                                }
                            });
                        }
                    },
                );
            }
            filtered_row(
                ui,
                &palette,
                needle,
                &player_bar_group,
                &appearance_rows[9],
                |ui| {
                    if widgets::switch(
                        ui,
                        &palette,
                        &player_bar_vis_click,
                        &mut app.settings.player_bar_vis_click,
                    )
                    .changed()
                    {
                        changed = true;
                    }
                },
            );
            filtered_row(
                ui,
                &palette,
                needle,
                &player_bar_group,
                &appearance_rows[10],
                |ui| {
                    if let Some(rate) = frame_rate_dial(
                        ui,
                        &palette,
                        locale,
                        app.visualiser_screen_hz(),
                        app.settings.visualizer_fps,
                    ) {
                        app.settings.visualizer_fps = rate;
                        changed = true;
                    }
                },
            );
        });
    }

    let presets_folder = app.dirs.milkdrop_dir();
    app.winamp
        .presets
        .refresh(&presets_folder, Some(ui.ctx().clone()));
    let count = app.winamp.presets.count();
    let screen_hz = app.settings.milkdrop_screen_hz;
    let milkdrop_window = gettext(locale, "MilkDrop window");
    let folder = presets_folder.display().to_string();
    let milkdrop_rows = [
        RowText::new(
            milkdrop_window.clone(),
            super::keys::platform_shortcut(
                &gettext(
                    locale,
                    "A projectM visualiser for local playback. Open it here, from the top bar, with Ctrl+Shift+K, or from the mini player's V menu. Press ? or F1 for its shortcuts.",
                ),
                &gettext(
                    locale,
                    "A projectM visualiser for local playback. Open it here, from the top bar, with Cmd+Shift+K, or from the mini player's V menu. Press ? or F1 for its shortcuts.",
                ),
            )
            .to_owned(),
        ),
        RowText::new(
            gettext(locale, "Presets"),
            match count {
                0 => gettext(
                    locale,
                    // Translators: {folder} is the path of the MilkDrop presets folder.
                    "None yet in {folder}. Add .milk files here. Spotifast downloads presets when MilkDrop first opens with an empty folder.",
                )
                .replace("{folder}", &folder),
                1 => gettext(
                    locale,
                    // Translators: {folder} is the path of the MilkDrop presets folder.
                    "One preset in {folder}. Add .milk files here. Spotifast downloads presets when MilkDrop first opens with an empty folder.",
                )
                .replace("{folder}", &folder),
                n => ngettext(
                    locale,
                    // Translators: {count} is the number of presets, {folder} the path of the MilkDrop presets folder.
                    "{count} preset in {folder}. Add .milk files here. Spotifast downloads presets when MilkDrop first opens with an empty folder.",
                    "{count} presets in {folder}. Add .milk files here. Spotifast downloads presets when MilkDrop first opens with an empty folder.",
                    u32::try_from(n).unwrap_or(u32::MAX),
                )
                .replace("{count}", &n.to_string())
                .replace("{folder}", &folder),
            },
        ),
        RowText::new(
            gettext(locale, "Time per preset"),
            gettext(
                locale,
                "How long each preset plays before the next fades in.",
            ),
        ),
        RowText::new(
            gettext(locale, "Frame rate"),
            match screen_hz {
                hz if !crate::milkdrop::is_screen_rate(hz) => gettext(
                    locale,
                    "Lower rates use fewer resources. Uncapped draws as fast as possible.",
                ),
                hz => gettext(
                    locale,
                    // Translators: {hz} is the screen's refresh rate in hertz.
                    "Your screen refreshes at {hz} Hz. Higher rates do not add visible frames. Uncapped draws as fast as possible.",
                )
                .replace("{hz}", &hz.to_string())
                .into(),
            },
        ),
        RowText::new(
            gettext(locale, "Resolution"),
            gettext(
                locale,
                "Half and Quarter use fewer resources and scale the image back up.",
            ),
        ),
        RowText::new(
            format!(
                "{} {}",
                // Translators: search keywords for the MilkDrop preset download buttons.
                gettext(locale, "Get presets"),
                open_folder
            ),
            crate::milkdrop::PACKS
                .iter()
                .map(|pack| pack.name)
                .collect::<Vec<_>>()
                .join(" "),
        ),
    ];
    let milkdrop = format!("{visualiser} MilkDrop");
    if visualizers
        && shows(Section::Visualiser)
        && section_matches(needle, &milkdrop, &milkdrop_rows)
    {
        any_visible = true;
        section(ui, &palette, "MilkDrop", |ui| {
            filtered_row(ui, &palette, needle, &milkdrop, &milkdrop_rows[0], |ui| {
                let mut open = app.settings.milkdrop_open;
                if widgets::switch(ui, &palette, &milkdrop_window, &mut open).changed() {
                    app.actions.push(Action::ToggleWinampMilkdrop);
                }
            });
            let downloading = app.winamp.presets.downloading();
            filtered_note(ui, &palette, needle, &milkdrop, &milkdrop_rows[1]);
            // Three buttons are wider than a row's control slot; they get a
            // line of their own under the words.
            if milkdrop_rows[1].matches(needle, &milkdrop)
                || milkdrop_rows[5].matches(needle, &milkdrop)
            {
                card_row(ui, &palette, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                        for (index, pack) in crate::milkdrop::PACKS.iter().enumerate() {
                            let label = match downloading {
                                Some(name) if name == pack.name => {
                                    gettext(locale, "Fetching...").into_owned()
                                }
                                // Translators: {pack} is the name of a MilkDrop preset pack.
                                _ => gettext(locale, "Get {pack}").replace("{pack}", pack.name),
                            };
                            if theme::soft_button(ui, &palette, Some(Icon::Globe), &label, false)
                                .on_hover_text(pack.note)
                                .clicked()
                                && downloading.is_none()
                            {
                                app.actions.push(Action::DownloadMilkdropPack(index));
                            }
                        }
                        if theme::soft_button(
                            ui,
                            &palette,
                            Some(Icon::ExternalLink),
                            &open_folder,
                            false,
                        )
                        .clicked()
                        {
                            app.actions.push(Action::OpenMilkdropFolder);
                        }
                    });
                });
            }
            filtered_row(ui, &palette, needle, &milkdrop, &milkdrop_rows[2], |ui| {
                let mut seconds = app.settings.milkdrop_seconds.clamp(2, 300);
                let changed = setting_slider(
                    ui,
                    &palette,
                    &mut seconds,
                    2..=300,
                    |slider| slider.logarithmic(true),
                    |value| value.suffix(" s"),
                )
                .changed();
                if changed {
                    app.actions.push(Action::SetMilkdropSeconds(seconds));
                }
            });
            filtered_row(ui, &palette, needle, &milkdrop, &milkdrop_rows[3], |ui| {
                if let Some(rate) =
                    frame_rate_dial(ui, &palette, locale, screen_hz, app.settings.milkdrop_fps)
                {
                    app.actions.push(Action::SetMilkdropFps(rate));
                }
            });
            filtered_row(ui, &palette, needle, &milkdrop, &milkdrop_rows[4], |ui| {
                let current = app.settings.milkdrop_scale.max(1);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (scale, label) in [
                        (1u32, pgettext(locale, "resolution", "Full")),
                        (2, pgettext(locale, "resolution", "Half")),
                        (4, pgettext(locale, "resolution", "Quarter")),
                    ] {
                        if theme::soft_button(ui, &palette, None, &label, scale == current)
                            .clicked()
                            && scale != current
                        {
                            app.actions.push(Action::SetMilkdropScale(scale));
                        }
                    }
                });
            });
        });
    }

    let skins_folder = app.dirs.skins_dir();
    app.winamp.poll_choices();
    app.winamp.refresh_choices(&skins_folder, ui.ctx());
    let mini_player = gettext(locale, "Mini player");
    let always_on_top = gettext(locale, "Always on top");
    let show_in_taskbar = gettext(locale, "Show the mini player in taskbar");
    let random_skin = gettext(locale, "Random skin");
    let winamp_title = gettext(locale, "Winamp");
    let player_title = gettext(locale, "Windows Media Player");
    let names_of = |kind: SkinKind| {
        app.winamp
            .choices
            .iter()
            .filter(|choice| choice.kind == kind)
            .map(|choice| choice.name.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mini_rows = [
        RowText::new(
            gettext(locale, "Show the mini player"),
            super::keys::platform_shortcut(
                &gettext(
                    locale,
                    "Use a Winamp or Windows Media Player skin. Press Ctrl+M to return. Drop a skin on either window to add it.",
                ),
                &gettext(
                    locale,
                    "Use a Winamp or Windows Media Player skin. Press Cmd+Shift+M to return. Drop a skin on either window to add it.",
                ),
            )
            .to_owned(),
        ),
        RowText::new(
            winamp_title.clone(),
            format!(
                "{} {}",
                gettext(
                    locale,
                    "Classic .wsz skins. Find more at the Winamp Skin Museum.",
                ),
                names_of(SkinKind::Winamp)
            ),
        ),
        RowText::new(
            player_title.clone(),
            format!(
                "{} {}",
                gettext(
                    locale,
                    "Windows Media Player .wmz skins. Find more in the Internet Archive's collection.",
                ),
                names_of(SkinKind::WindowsMediaPlayer)
            ),
        ),
        RowText::new(
            random_skin.clone(),
            gettext(locale, "Pick another skin each time the mini player opens."),
        ),
        RowText::new(
            gettext(locale, "Size"),
            gettext(locale, "Whole-number scaling keeps skin pixels sharp."),
        ),
        RowText::new(
            always_on_top.clone(),
            if app.window_level_supported {
                gettext(locale, "Keep the mini player above everything else.")
            } else {
                crate::window::on_top_unavailable(locale)
            },
        ),
        RowText::new(
            gettext(locale, "Show in taskbar"),
            gettext(
                locale,
                "Keep a taskbar button for the mini player. The tray icon stays available when hidden.",
            ),
        )
        .when(app.taskbar_setting_visible()),
        RowText::new(
            gettext(locale, "Skins folder"),
            gettext(
                locale,
                "Winamp and Windows Media Player skins are both kept here.",
            ),
        ),
    ];
    if shows(Section::MiniPlayer) && section_matches(needle, &mini_player, &mini_rows) {
        any_visible = true;
        let player_rows = [0, 4, 5, 6].map(|index| &mini_rows[index]);
        if any_matches(needle, &mini_player, &player_rows) {
            section(ui, &palette, &heading(Section::MiniPlayer), |ui| {
                filtered_row(ui, &palette, needle, &mini_player, &mini_rows[0], |ui| {
                    if theme::pill_button(ui, &palette, &gettext(locale, "Switch to it"), true)
                        .clicked()
                    {
                        app.actions.push(Action::ToggleWinampWindow);
                    }
                });
                filtered_row(ui, &palette, needle, &mini_player, &mini_rows[4], |ui| {
                    let scale = crate::winamp::WinampState::scale(
                        &app.settings,
                        ui.ctx().pixels_per_point(),
                        &app.winamp.skin,
                    );
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for candidate in 1..=crate::winamp::MAX_SCALE {
                            let label = format!("{candidate}x");
                            if theme::soft_button(ui, &palette, None, &label, candidate == scale)
                                .clicked()
                                && candidate != scale
                            {
                                app.actions.push(Action::SetSkinScale(candidate as u8));
                            }
                        }
                    });
                });
                filtered_row(ui, &palette, needle, &mini_player, &mini_rows[5], |ui| {
                    ui.add_enabled_ui(app.window_level_supported, |ui| {
                        let mut on_top = app.settings.winamp_on_top && app.window_level_supported;
                        if widgets::switch(ui, &palette, &always_on_top, &mut on_top).changed() {
                            app.actions.push(Action::ToggleWinampOnTop);
                        }
                    });
                });
                if app.taskbar_setting_visible() {
                    filtered_row(ui, &palette, needle, &mini_player, &mini_rows[6], |ui| {
                        let mut visible = app.settings.winamp_show_taskbar;
                        let response =
                            widgets::switch(ui, &palette, &show_in_taskbar, &mut visible);
                        if response.changed() {
                            app.actions.push(Action::SetWinampTaskbar(visible));
                        }
                        #[cfg(any(test, feature = "demo"))]
                        if app.demo_windows_controls {
                            let id = egui::Id::unique("demo-winamp-taskbar-focus");
                            if !ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false) {
                                response.scroll_to_me(Some(Align::Center));
                                ui.data_mut(|data| data.insert_temp(id, true));
                            }
                        }
                    });
                }
            });
        }
        let choices = app.winamp.choices.clone();
        let generation = app.winamp.choices_generation();
        let listed = app.winamp.choices_known();
        app.winamp.previews.begin(
            ui.ctx(),
            &app.dirs.skin_preview_dir(),
            &choices,
            generation,
            listed,
        );
        let showing = app
            .settings
            .skin
            .as_deref()
            .and_then(|name| choices.iter().position(|choice| choice.name == name));
        if mini_rows[1].matches(needle, &mini_player) {
            section(ui, &palette, &winamp_title, |ui| {
                card_row(ui, &palette, |ui| {
                    skin_note(
                        ui,
                        &palette,
                        &gettext(
                            locale,
                            "Classic .wsz skins. Find more at the Winamp Skin Museum.",
                        ),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if theme::soft_button(
                            ui,
                            &palette,
                            Some(Icon::Globe),
                            &gettext(locale, "Skin Museum"),
                            false,
                        )
                        .clicked()
                        {
                            app.actions
                                .push(Action::OpenUrl("https://skins.webamp.org/".into()));
                        }
                    });
                    ui.add_space(6.0);
                    let kept: Vec<usize> = (0..choices.len())
                        .filter(|index| choices[*index].kind == SkinKind::Winamp)
                        .collect();
                    let mut cards = vec![Card {
                        key: BUILT_IN,
                        label: "Spotifast",
                    }];
                    cards.extend(kept.iter().map(|index| Card {
                        key: &choices[*index].name,
                        label: choices[*index].label(),
                    }));
                    // With a Windows Media Player skin on, nothing here is.
                    let current = match showing {
                        None => Some(0),
                        Some(index) => kept.iter().position(|kept| *kept == index).map(|at| at + 1),
                    };
                    let picked =
                        skin_cards::grid(ui, &palette, &mut app.winamp.previews, &cards, current);
                    if let Some(picked) = picked {
                        app.actions.push(Action::SetSkin(
                            picked
                                .checked_sub(1)
                                .map(|at| choices[kept[at]].name.clone()),
                        ));
                    }
                });
            });
        }
        if mini_rows[2].matches(needle, &mini_player) {
            section(ui, &palette, &player_title, |ui| {
                card_row(ui, &palette, |ui| {
                    skin_note(
                        ui,
                        &palette,
                        &gettext(
                            locale,
                            "Windows Media Player .wmz skins. Find more in the Internet Archive's collection.",
                        ),
                    );
                    ui.add_space(6.0);
                    if theme::soft_button(
                        ui,
                        &palette,
                        Some(Icon::Globe),
                        &gettext(locale, "Windows Media Player Skins Collection"),
                        false,
                    )
                    .clicked()
                    {
                        app.actions.push(Action::OpenUrl(
                            "https://archive.org/details/windowsmediaplayerskinscollection".into(),
                        ));
                    }
                    let kept: Vec<usize> = (0..choices.len())
                        .filter(|index| choices[*index].kind == SkinKind::WindowsMediaPlayer)
                        .collect();
                    ui.add_space(6.0);
                    // What comes with the app is not an installed skin.
                    if kept
                        .iter()
                        .all(|index| crate::skin::SHIPPED.contains(&choices[*index].name.as_str()))
                    {
                        skin_note(
                            ui,
                            &palette,
                            &gettext(
                                locale,
                                "Installed skins are in {folder}. None of this kind yet.",
                            )
                            .replace("{folder}", &skins_folder.display().to_string()),
                        );
                    }
                    if !kept.is_empty() {
                        let cards: Vec<Card> = kept
                            .iter()
                            .map(|index| Card {
                                key: &choices[*index].name,
                                label: choices[*index].label(),
                            })
                            .collect();
                        let current =
                            showing.and_then(|index| kept.iter().position(|kept| *kept == index));
                        let picked = skin_cards::grid(
                            ui,
                            &palette,
                            &mut app.winamp.previews,
                            &cards,
                            current,
                        );
                        if let Some(picked) = picked {
                            app.actions
                                .push(Action::SetSkin(Some(choices[kept[picked]].name.clone())));
                        }
                    }
                });
            });
        }
        app.winamp.previews.finish();
        // Translators: the settings that go for every mini player skin.
        let all_skins = gettext(locale, "All skins");
        let all_group = format!("{mini_player} {all_skins}");
        if any_matches(needle, &all_group, &[&mini_rows[3], &mini_rows[7]]) {
            section(ui, &palette, &all_skins, |ui| {
                filtered_row(ui, &palette, needle, &all_group, &mini_rows[3], |ui| {
                    let mut random = app.settings.random_skin;
                    if widgets::switch(ui, &palette, &random_skin, &mut random).changed() {
                        app.actions.push(Action::SetRandomSkin(random));
                    }
                });
                filtered_row(ui, &palette, needle, &all_group, &mini_rows[7], |ui| {
                    if theme::soft_button(
                        ui,
                        &palette,
                        Some(Icon::ExternalLink),
                        &open_folder,
                        false,
                    )
                    .clicked()
                    {
                        app.actions.push(Action::OpenSkinsFolder);
                    }
                });
            });
        }
    }

    let local_files = Section::LocalFiles.title(locale);
    if shows(Section::LocalFiles) && playback_rows[12].matches(needle, &local_files) {
        any_visible = true;
        section(ui, &palette, &heading(Section::LocalFiles), |ui| {
            let choose_folder = gettext(locale, "Choose folder");
            let remove_folder = gettext(locale, "Remove");
            let has_folder = app.settings.local_files_folder().is_some();
            // Pill buttons are a little wider than soft ones; the open
            // button carries an icon. Narrow windows put them under the text.
            let pill_width = |label: &str| theme::soft_button_width(ui, label) + 16.0;
            let folder_controls_width = pill_width(&choose_folder)
                + if has_folder {
                    pill_width(&remove_folder)
                        + theme::soft_button_width(ui, &open_folder)
                        + 22.0
                        + 12.0
                } else {
                    0.0
                };
            filtered_row_sized(
                ui,
                &palette,
                needle,
                &local_files,
                &playback_rows[12],
                folder_controls_width,
                |ui| {
                    // The control area lays out right-to-left: add the rightmost item first.
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if has_folder {
                        if theme::pill_button(ui, &palette, &remove_folder, false).clicked() {
                            app.actions.push(Action::ForgetLocalFilesFolder);
                        }
                        if theme::soft_button(
                            ui,
                            &palette,
                            Some(Icon::ExternalLink),
                            &open_folder,
                            false,
                        )
                        .clicked()
                        {
                            app.actions.push(Action::OpenLocalFilesFolder);
                        }
                    }
                    if theme::pill_button(ui, &palette, &choose_folder, false).clicked() {
                        app.actions.push(Action::ChooseLocalFilesFolder);
                    }
                },
            );
        });
    }

    let storage = gettext(locale, "Storage");
    let mut storage_rows = [
        RowText::new(
            gettext(locale, "Artwork cache"),
            // Translators: {folder} is the path of a cache folder.
            gettext(locale, "Stored in {folder}")
                .replace("{folder}", &app.dirs.art_cache_dir().display().to_string()),
        ),
        RowText::new(
            audio_cache.clone(),
            // Translators: {folder} is the path of a cache folder.
            gettext(locale, "Stored in {folder}").replace(
                "{folder}",
                &app.dirs.audio_cache_dir().display().to_string(),
            ),
        )
        .when(built_in),
        RowText::new(
            gettext(locale, "Play history"),
            gettext(
                locale,
                // Translators: {file} is the path of the play history file.
                "Tracks played here are stored in {file}. This file is never uploaded.",
            )
            .replace("{file}", &app.dirs.history_file().display().to_string()),
        ),
        RowText::new(
            gettext(locale, "Sign-in"),
            gettext(
                locale,
                "Sign-ins are saved in the system credential store when available.",
            ),
        ),
    ];
    if shows(Section::Storage)
        && (section_matches(needle, &storage, &storage_rows)
            || playback_rows[8].matches(needle, &storage))
    {
        any_visible = true;
        app.storage_usage.update(&app.dirs, ui.ctx());
        for (row, size) in storage_rows.iter_mut().zip(app.storage_usage.sizes) {
            let size = match size {
                crate::storage::Size::Checking => gettext(locale, "Checking…").into_owned(),
                crate::storage::Size::Bytes(bytes) => crate::storage::format_bytes(bytes),
                crate::storage::Size::Unavailable => gettext(locale, "Unavailable").into_owned(),
            };
            row.title = format!("{} · {size}", row.title).into();
        }
        section(ui, &palette, &heading(Section::Storage), |ui| {
            filtered_row(ui, &palette, needle, &storage, &playback_rows[8], |ui| {
                // The control area lays out right-to-left: add the rightmost item first.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if widgets::switch(ui, &palette, &audio_cache, &mut app.settings.audio_cache)
                        .changed()
                    {
                        changed = true;
                        playback_dirty = true;
                    }
                    if app.settings.audio_cache {
                        ui.add_space(6.0);
                        for (mb, label) in [(4096u64, "4 GB"), (1024, "1 GB"), (512, "512 MB")] {
                            if theme::soft_button(
                                ui,
                                &palette,
                                None,
                                label,
                                app.settings.audio_cache_mb == mb,
                            )
                            .clicked()
                                && app.settings.audio_cache_mb != mb
                            {
                                app.settings.audio_cache_mb = mb;
                                changed = true;
                                playback_dirty = true;
                            }
                        }
                    }
                });
            });
            // The cache is part of the player, which restarts to change it.
            if built_in && playback_dirty && playback_rows[8].matches(needle, &storage) {
                apply_playback(app, ui, &mut playback_dirty);
            }
            filtered_row(ui, &palette, needle, &storage, &storage_rows[0], |ui| {
                if theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::Trash),
                    &gettext(locale, "Clear artwork"),
                    false,
                )
                .clicked()
                {
                    app.actions.push(Action::ClearArtCache);
                }
            });
            filtered_row(ui, &palette, needle, &storage, &storage_rows[1], |ui| {
                let label = if app.clearing_audio_cache {
                    gettext(locale, "Clearing…")
                } else {
                    gettext(locale, "Clear audio")
                };
                if ui
                    .add_enabled_ui(!app.clearing_audio_cache, |ui| {
                        theme::soft_button(ui, &palette, Some(Icon::Trash), &label, false)
                    })
                    .inner
                    .clicked()
                {
                    app.actions.push(Action::ClearAudioCache);
                }
            });
            filtered_row(ui, &palette, needle, &storage, &storage_rows[2], |ui| {
                if theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::Trash),
                    &gettext(locale, "Clear history"),
                    false,
                )
                .clicked()
                {
                    app.actions.push(Action::ClearPlayHistory);
                }
            });
            filtered_note(ui, &palette, needle, &storage, &storage_rows[3]);
        });
    }

    let proxy = gettext(locale, "Proxy");
    let proxy_rows = [RowText::new(
        gettext(locale, "Mode, host, port, username and password"),
        gettext(
            locale,
            "Off, System, HTTP or SOCKS5 proxy for network requests.",
        ),
    )];
    let network = format!("{} {proxy}", Section::Network.title(locale));
    if shows(Section::Network) && section_matches(needle, &network, &proxy_rows) {
        any_visible = true;
        ui.push_id("proxy-settings", |ui| {
            section(ui, &palette, &proxy, |ui| {
                let choices = ProxyMode::ALL.map(|mode| (mode, mode.label(locale)));
                let gap = 6.0;
                let width = choices
                    .iter()
                    .map(|(_, label)| theme::soft_button_width(ui, label))
                    .sum::<f32>()
                    + gap * (choices.len() - 1) as f32;
                let mut choose = |ui: &mut egui::Ui, mode: ProxyMode, label: &str| {
                    let on = app.settings.proxy_mode == mode;
                    if theme::soft_button(ui, &palette, None, label, on).clicked() && !on {
                        app.settings.proxy_mode = mode;
                        changed = true;
                        app.actions.push(Action::ProxyEdited);
                        if mode.is_manual() {
                            proxy_dirty = true;
                        } else {
                            proxy_dirty = false;
                            app.actions.push(Action::ApplyProxy);
                        }
                    }
                };
                setting_line(
                    ui,
                    &palette,
                    &pgettext(locale, "proxy", "Mode"),
                    &gettext(
                        locale,
                        "Off ignores environment variables. System uses them, and the OS proxy on macOS and Windows.",
                    ),
                    width,
                    Some(Box::new(|ui: &mut egui::Ui| {
                        if ui.available_width() >= width {
                            // Laid right to left, so the last choice goes first.
                            ui.spacing_mut().item_spacing.x = gap;
                            for (mode, label) in choices.iter().rev() {
                                choose(ui, *mode, label);
                            }
                        } else {
                            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                                ui.spacing_mut().item_spacing.y = gap;
                                for (mode, label) in &choices {
                                    choose(ui, *mode, label);
                                }
                            });
                        }
                    })),
                );
                let mode = app.settings.proxy_mode;
                if !mode.is_manual() {
                    let state = match mode {
                        ProxyMode::Off => gettext(locale, "Not using a proxy."),
                        ProxyMode::System => gettext(locale, "Using the system proxy."),
                        ProxyMode::Http | ProxyMode::Socks => "".into(),
                    };
                    setting_line(ui, &palette, &state, "", 0.0, None);
                    return;
                }
                card_row(ui, &palette, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    // The form's fields are as dark as a card, so they stand
                    // on the page's colour here.
                    Frame::new()
                        .fill(palette.window)
                        .corner_radius(CornerRadius::same(theme::RADIUS))
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if widgets::proxy_manual_form(
                                ui,
                                &palette,
                                app.locale,
                                &mut app.settings.proxy_host,
                                &mut app.settings.proxy_port,
                                &mut app.settings.proxy_username,
                                &mut app.settings.proxy_password,
                            ) {
                                changed = true;
                                app.actions.push(Action::ProxyEdited);
                                proxy_dirty = true;
                            }
                        });
                    ui.add_space(4.0);
                    widgets::proxy_scope_note(ui, &palette, app.locale, mode);
                    ui.add_space(4.0);
                    if theme::pill_button(ui, &palette, &gettext(locale, "Apply settings"), true)
                        .clicked()
                    {
                        app.actions.push(Action::ApplyProxy);
                        if app.settings.proxy_config().is_ok() {
                            proxy_dirty = false;
                        }
                    }
                });
            });
        });
    }

    let updates = gettext(locale, "Updates");
    let update_checks = gettext(locale, "Automatic update checks");
    let update_automatically_label = gettext(locale, "Update automatically");
    let update_rows = [
        RowText::new(
            update_checks.clone(),
            gettext(
                locale,
                "Checks GitHub once a day. No personal data is sent.",
            ),
        ),
        RowText::new(
            update_automatically_label.clone(),
            gettext(
                locale,
                "Downloads new releases in the background and installs them the next time Spotifast starts.",
            ),
        ),
    ];
    let updates_and_about = Section::About.title(locale);
    let updates_group = format!("{updates_and_about} {updates}");
    if shows(Section::About) && section_matches(needle, &updates_group, &update_rows) {
        any_visible = true;
        section(ui, &palette, &updates, |ui| {
            filtered_row(
                ui,
                &palette,
                needle,
                &updates_group,
                &update_rows[0],
                |ui| {
                    if widgets::switch(
                        ui,
                        &palette,
                        &update_checks,
                        &mut app.settings.check_for_updates,
                    )
                    .changed()
                    {
                        changed = true;
                    }
                },
            );
            filtered_row(
                ui,
                &palette,
                needle,
                &updates_group,
                &update_rows[1],
                |ui| {
                    if widgets::switch(
                        ui,
                        &palette,
                        &update_automatically_label,
                        &mut app.settings.update_automatically,
                    )
                    .changed()
                    {
                        changed = true;
                    }
                },
            );
        });
    }

    let about = gettext(locale, "About");
    let built_with = gettext(
        locale,
        "Built with Rust, egui, fastframe, and librespot. Not affiliated with Spotify.",
    );
    let check_for_updates = gettext(locale, "Check for updates");
    let checking = gettext(locale, "Checking…");
    let keyboard_shortcuts = gettext(locale, "Keyboard shortcuts");
    let release_notes = gettext(locale, "Release notes");
    let source_code = gettext(locale, "Source code");
    let about_rows = [
        RowText::new(
            format!("Spotifast {}", env!("CARGO_PKG_VERSION")),
            built_with.clone(),
        ),
        RowText::new(
            format!("{check_for_updates} {checking} {release_notes}"),
            format!("{keyboard_shortcuts} {source_code} fastframe"),
        ),
    ];
    let about_group = format!("{updates_and_about} {about}");
    if shows(Section::About) && section_matches(needle, &about_group, &about_rows) {
        any_visible = true;
        section(ui, &palette, &about, |ui| {
            card_row(ui, &palette, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(12.0, 3.0);
                    let (logo, _) = ui.allocate_exact_size(Vec2::splat(40.0), egui::Sense::hover());
                    theme::logo(ui, logo.center(), 40.0);
                    ui.vertical(|ui| {
                        theme::text(
                            ui,
                            format!("Spotifast {}", env!("CARGO_PKG_VERSION")),
                            theme::medium(14.5),
                            palette.text,
                        );
                        theme::text(
                            ui,
                            built_with.as_ref(),
                            theme::regular(12.5),
                            palette.secondary,
                        );
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(8.0);
                    let check_label = if app.update_checking {
                        &checking
                    } else {
                        &check_for_updates
                    };
                    if theme::soft_button(ui, &palette, Some(Icon::Refresh), check_label, false)
                        .clicked()
                        && !app.update_checking
                    {
                        app.actions.push(Action::CheckForUpdates);
                    }
                    if theme::soft_button(
                        ui,
                        &palette,
                        Some(Icon::ExternalLink),
                        &release_notes,
                        false,
                    )
                    .clicked()
                    {
                        app.actions
                            .push(Action::OpenUrl(RELEASE_NOTES_URL.to_owned()));
                    }
                    if theme::soft_button(
                        ui,
                        &palette,
                        Some(Icon::Info),
                        &keyboard_shortcuts,
                        false,
                    )
                    .clicked()
                    {
                        app.actions.push(Action::ShowDialog(Dialog::Shortcuts));
                    }
                    if theme::soft_button(
                        ui,
                        &palette,
                        Some(Icon::ExternalLink),
                        &source_code,
                        false,
                    )
                    .clicked()
                    {
                        ui.ctx()
                            .open_url(egui::OpenUrl::new_tab(env!("CARGO_PKG_REPOSITORY")));
                    }
                    // fastframe is a name, so the label stays untranslated.
                    if theme::soft_button(
                        ui,
                        &palette,
                        Some(Icon::ExternalLink),
                        "fastframe",
                        false,
                    )
                    .clicked()
                    {
                        app.actions.push(Action::OpenUrl(FASTFRAME_URL.to_owned()));
                    }
                });
                ui.add_space(14.0);
                if widgets::credit(ui, &palette, locale) {
                    app.actions
                        .push(Action::OpenUrl(widgets::AUTHOR_URL.to_owned()));
                }
            });
        });
    }

    if searching && !any_visible {
        widgets::empty_state(
            ui,
            &palette,
            Icon::Search,
            // Translators: {query} is the text typed into the settings search field.
            &gettext(locale, "No settings for “{query}”").replace("{query}", needle),
            &gettext(locale, "Try fewer words, or check the spelling."),
        );
    }

    ui.data_mut(|data| data.insert_temp(dirty_id, playback_dirty));
    ui.data_mut(|data| data.insert_temp(proxy_dirty_id, proxy_dirty));
    if changed {
        app.actions.push(Action::SettingsChanged);
    }
}

/// The choices for starting with the computer, left to right when side by
/// side and top to bottom in a column.
fn start_with_computer_choices(
    locale: crate::i18n::Locale,
) -> [(
    Option<fastframe_autostart::Start>,
    std::borrow::Cow<'static, str>,
); 3] {
    use fastframe_autostart::Start;
    [
        (None, pgettext(locale, "start with your computer", "Off")),
        (Some(Start::Window), gettext(locale, "With the window")),
        (
            Some(Start::Hidden),
            if cfg!(target_os = "macos") {
                gettext(locale, "In the menu bar")
            } else {
                gettext(locale, "In the tray")
            },
        ),
    ]
}

/// What the row says under its title: how to finish a registration the
/// system holds for approval, why a start in the tray opens the window
/// while nothing keeps Spotifast there, or what the choices do.
fn start_with_computer_detail(
    locale: crate::i18n::Locale,
    state: Option<fastframe_autostart::State>,
    choice: Option<fastframe_autostart::Start>,
    keeps_running: bool,
) -> std::borrow::Cow<'static, str> {
    use fastframe_autostart::{Start, State};
    if matches!(state, Some(State::NeedsApproval(_))) && choice.is_some() {
        gettext(
            locale,
            "Allow Spotifast in System Settings, General, Login Items.",
        )
    } else if choice == Some(Start::Hidden) && !keeps_running {
        if cfg!(target_os = "macos") {
            gettext(
                locale,
                "Starting in the menu bar needs Keep music playing when the window closes. Until then, the window opens.",
            )
        } else {
            gettext(
                locale,
                "Starting in the tray needs Keep music playing when the window closes. Until then, the window opens.",
            )
        }
    } else if cfg!(target_os = "macos") {
        gettext(
            locale,
            "Open Spotifast when you log in, with its window or in the menu bar.",
        )
    } else {
        gettext(
            locale,
            "Open Spotifast when you log in, with its window or in the tray.",
        )
    }
}

fn start_with_computer_row(
    app: &mut App,
    ui: &mut egui::Ui,
    palette: &Palette,
    needle: &str,
    section: &str,
    row: &RowText<'_>,
    current: Option<fastframe_autostart::Start>,
) {
    let choices = start_with_computer_choices(app.locale);
    let gap = 6.0;
    let width = choices
        .iter()
        .map(|(_, label)| theme::soft_button_width(ui, label))
        .sum::<f32>()
        + gap * (choices.len() - 1) as f32;
    filtered_row_sized(ui, palette, needle, section, row, width, |ui| {
        let mut choose =
            |ui: &mut egui::Ui, start: Option<fastframe_autostart::Start>, label: &str| {
                if theme::soft_button(ui, palette, None, label, current == start).clicked()
                    && current != start
                {
                    app.actions.push(Action::SetStartWithComputer(start));
                }
            };
        if ui.available_width() >= width {
            // Laid right to left, so the last choice goes first.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (start, label) in choices.iter().rev() {
                    choose(ui, *start, label);
                }
            });
        } else {
            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                ui.spacing_mut().item_spacing.y = gap;
                for (start, label) in &choices {
                    choose(ui, *start, label);
                }
            });
        }
    });
}

/// One theme to choose by its picture.
struct ThemeTile {
    label: String,
    palette: Palette,
    chosen: bool,
    action: Action,
}

/// The themes of one base for Follow system, or every theme for a fixed
/// choice, Spotifast's own first.
fn theme_tiles(app: &App, base: Option<fastframe_theme::Base>) -> Vec<ThemeTile> {
    let locale = app.locale;
    let own = |choice: ThemeChoice, palette: Palette| ThemeTile {
        label: choice.label(locale).into_owned(),
        palette,
        chosen: match base {
            Some(base) => app.settings.theme_pair.filename(base).is_none(),
            None => app.settings.custom_theme.is_none() && app.settings.theme == choice,
        },
        action: match base {
            Some(base) => Action::SetPairTheme(base, None),
            None => Action::SetTheme(choice),
        },
    };
    let mut tiles = Vec::new();
    if base != Some(fastframe_theme::Base::Dark) {
        tiles.push(own(ThemeChoice::Light, Palette::light()));
    }
    if base != Some(fastframe_theme::Base::Light) {
        tiles.push(own(ThemeChoice::Dark, Palette::dark()));
    }
    let custom = |theme: &theme::CustomTheme| {
        let filename = theme.filename.clone();
        let current = match base {
            Some(base) => app.settings.theme_pair.filename(base),
            None => app.settings.custom_theme.as_deref(),
        };
        ThemeTile {
            label: fastframe_theme::display_name(&filename).to_owned(),
            palette: theme.palette,
            chosen: current == Some(filename.as_str()),
            action: match base {
                Some(base) => Action::SetPairTheme(base, Some(filename)),
                None => Action::SetCustomTheme(filename),
            },
        }
    };
    match base {
        Some(base) => tiles.extend(app.custom_themes.pair_themes(base).map(custom)),
        None => tiles.extend(app.custom_themes.picker_themes().map(custom)),
    }
    tiles
}

/// A grid of theme previews, as many in a row as fit. A click chooses one.
/// The first grid starts with the way to the theme maker, and a chosen
/// theme of the person's own can be changed from the row under its grid.
fn theme_grid(app: &mut App, ui: &mut egui::Ui, base: Option<fastframe_theme::Base>) {
    let palette = app.palette;
    let locale = app.locale;
    let make = (base != Some(fastframe_theme::Base::Light)).then_some(None);
    let tiles: Vec<Option<ThemeTile>> = make
        .into_iter()
        .chain(theme_tiles(app, base).into_iter().map(Some))
        .collect();
    let mut opened = false;
    card_row(ui, &palette, |ui| {
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing = Vec2::splat(THEME_TILE_GAP);
        let width = ui.available_width();
        let columns = ((width + THEME_TILE_GAP) / (THEME_TILE.x + THEME_TILE_GAP))
            .floor()
            .max(1.0);
        let tile_width = (width - (columns - 1.0) * THEME_TILE_GAP) / columns;
        for row in tiles.chunks(columns as usize) {
            ui.horizontal(|ui| {
                for tile in row {
                    let Some(tile) = tile else {
                        let label = gettext(locale, "Make your own");
                        let size = vec2(tile_width, THEME_TILE.y);
                        if super::theme_maker::new_tile(ui, &palette, &label, size).clicked() {
                            app.actions.push(Action::StartThemeDraft);
                            opened = true;
                        }
                        continue;
                    };
                    if theme_tile(ui, &palette, tile, tile_width).clicked() && !tile.chosen {
                        app.actions.push(tile.action.clone());
                    }
                }
            });
        }
        ui.add_space(6.0);
    });
    let chosen = match base {
        Some(base) => app.settings.theme_pair.filename(base),
        None => app.settings.custom_theme.as_deref(),
    };
    // A file that is not listed cannot be read, so it cannot be changed.
    let own = chosen
        .filter(|filename| theme::is_own_theme(filename))
        .filter(|filename| app.custom_themes.find(filename).is_some())
        .map(str::to_owned);
    if let Some(filename) = own {
        // Translators: a button that opens the chosen theme in the theme maker.
        let edit = gettext(locale, "Edit");
        let width = theme::soft_button_width(ui, &edit);
        setting_line(
            ui,
            &palette,
            fastframe_theme::display_name(&filename),
            &gettext(locale, "From your themes folder"),
            width,
            Some(Box::new(|ui: &mut egui::Ui| {
                if theme::soft_button(ui, &palette, None, &edit, false).clicked() {
                    app.actions.push(Action::EditTheme(filename.clone()));
                    opened = true;
                }
            })),
        );
    }
    if opened {
        app.restore_scroll = Some((Page::Settings.encode(), 0.0));
    }
}

/// A theme drawn small in its own colours: the panel colour around the two
/// columns of the window, and the player bar with its accent.
fn theme_tile(
    ui: &mut egui::Ui,
    palette: &Palette,
    tile: &ThemeTile,
    width: f32,
) -> egui::Response {
    let (cell, response) =
        ui.allocate_exact_size(vec2(width, THEME_TILE.y + 7.0 + 18.0), Sense::click());
    response.widget_info(|| {
        let role = egui::Role::RadioButton;
        egui::WidgetInfo::selected(role, ui.is_enabled(), tile.chosen, &tile.label)
    });
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if ui.is_rect_visible(cell) {
        let picture = Rect::from_min_size(cell.min, vec2(width, THEME_TILE.y));
        let radius = f32::from(theme::RADIUS);
        let painter = ui.painter();
        painter.rect_filled(picture, radius, tile.palette.panel);
        let inside = picture.shrink(5.0);
        let (gap, bar) = (3.0, 14.0);
        let rows = inside.bottom() - bar - gap;
        let side = inside.left() + 26.0;
        let window = tile.palette.window;
        painter.rect_filled(
            Rect::from_min_max(inside.min, pos2(side, rows)),
            3.0,
            window,
        );
        painter.rect_filled(
            Rect::from_min_max(pos2(side + gap, inside.top()), pos2(inside.right(), rows)),
            3.0,
            window,
        );
        let player = Rect::from_min_max(pos2(inside.left(), rows + gap), inside.max);
        painter.rect_filled(player, 3.0, window);
        let played = player.with_max_x(player.left() + player.width() * 0.4);
        let corners = CornerRadius {
            nw: 3,
            sw: 3,
            ne: 0,
            se: 0,
        };
        painter.rect_filled(played, corners, tile.palette.accent);
        let hover = crate::motion::hover(ui.ctx(), response.id, response.hovered());
        let edge = if tile.chosen {
            Stroke::new(2.0, palette.accent)
        } else {
            Stroke::new(1.0, palette.text.gamma_multiply(0.13 + 0.22 * hover))
        };
        painter.rect_stroke(picture, radius, edge, egui::StrokeKind::Outside);
        let galley = crate::bidi::layout(
            painter,
            &tile.label,
            theme::regular(13.0),
            palette.text,
            width,
            1,
            Some('…'),
        );
        let at = pos2(
            cell.center().x - galley.size().x / 2.0,
            picture.bottom() + 7.0,
        );
        painter.galley(at, galley, palette.text);
        theme::focus_ring(ui, &response);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Follow system's palette for light or dark mode: Spotifast's own, or a
/// palette file of that base.
fn pair_picker(app: &mut App, ui: &mut egui::Ui, base: fastframe_theme::Base, name: &str) {
    let locale = app.locale;
    let own = match base {
        fastframe_theme::Base::Light => ThemeChoice::Light,
        fastframe_theme::Base::Dark => ThemeChoice::Dark,
    }
    .label(locale);
    let current = app.settings.theme_pair.filename(base).map(str::to_owned);
    let selected = current.as_deref().map_or_else(
        || own.clone(),
        |filename| fastframe_theme::display_name(filename).to_owned().into(),
    );
    let salt = match base {
        fastframe_theme::Base::Light => "appearance_light_theme",
        fastframe_theme::Base::Dark => "appearance_dark_theme",
    };
    let response = egui::ComboBox::from_id_salt(salt)
        .popup_style(theme::edge_bar_menu())
        .selected_text(selected.as_ref())
        .width(200.0_f32.min(ui.available_width()))
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(current.is_none(), own.as_ref())
                .clicked()
                && current.is_some()
            {
                app.actions.push(Action::SetPairTheme(base, None));
            }
            let mut themes = app.custom_themes.pair_themes(base).peekable();
            if themes.peek().is_some() {
                ui.separator();
            }
            for theme in themes {
                let chosen = current.as_deref() == Some(theme.filename.as_str());
                if ui
                    .selectable_label(chosen, fastframe_theme::display_name(&theme.filename))
                    .clicked()
                    && !chosen
                {
                    app.actions
                        .push(Action::SetPairTheme(base, Some(theme.filename.clone())));
                }
            }
        });
    response.response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, ui.is_enabled(), name);
        info.current_text_value = Some(selected.to_string());
        info
    });
}

/// The interface language: System first, then each language by its own name,
/// so a reader can find theirs whatever language the app is showing.
fn language_picker(app: &mut App, ui: &mut egui::Ui) {
    let locale = app.locale;
    let system = pgettext(locale, "language", "System");
    let current = app.settings.language;
    let selected = match current {
        LanguageChoice::System => system.clone(),
        LanguageChoice::Locale(chosen) => chosen.native_name().into(),
    };
    let response = egui::ComboBox::from_id_salt("interface_language")
        .popup_style(theme::edge_bar_menu())
        .selected_text(selected.as_ref())
        .width(200.0_f32.min(ui.available_width()))
        // As many languages as a menu holds before it scrolls, not five.
        .height(1000.0)
        .show_ui(ui, |ui| {
            let choices = std::iter::once((LanguageChoice::System, system.clone())).chain(
                crate::i18n::LOCALES
                    .iter()
                    .map(|&each| (LanguageChoice::Locale(each), each.native_name().into())),
            );
            for (choice, label) in choices {
                if ui
                    .selectable_label(current == choice, label.as_ref())
                    .clicked()
                    && current != choice
                {
                    app.actions.push(Action::SetLanguage(choice));
                }
            }
        });
    let name = gettext(locale, "Language");
    response.response.widget_info(|| {
        let mut info =
            egui::WidgetInfo::labeled(egui::Role::ComboBox, ui.is_enabled(), name.as_ref());
        info.current_text_value = Some(selected.to_string());
        info
    });
}

/// A band's frequency the short way: 60, 170, 1K, 16K.
fn hertz(hz: f32) -> String {
    if hz >= 1000.0 {
        format!("{}K", (hz / 1000.0).round() as u32)
    } else {
        format!("{}", hz.round() as u32)
    }
}

/// One vertical slider in the app's own style: the track filled from
/// 0 dB, the handle in the middle when flat, a double-click to put it
/// back there. Returns whether it moved.
fn eq_slider(ui: &mut egui::Ui, palette: &Palette, label: &str, value: &mut f32, on: bool) -> bool {
    let range = crate::eq::RANGE_DB;
    let column = Layout::top_down(Align::Center);
    ui.allocate_ui_with_layout(vec2(EQ_SLIDER_WIDTH, 0.0), column, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let size = vec2(EQ_SLIDER_WIDTH, 150.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let track = Rect::from_center_size(rect.center(), vec2(4.0, rect.height() - 20.0));
        let y_of = |db: f32| track.bottom() - (db + range) / (2.0 * range) * track.height();
        let mut changed = false;
        if response.double_clicked() {
            *value = 0.0;
            changed = true;
        } else if (response.dragged() || response.clicked())
            && let Some(pos) = response.interact_pointer_pos()
        {
            let db = (track.bottom() - pos.y) / track.height() * 2.0 * range - range;
            let db = (db.clamp(-range, range) * 10.0).round() / 10.0;
            if db != *value {
                *value = db;
                changed = true;
            }
        }
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            painter.rect_filled(track, 2.0, palette.surface_active);
            let fill = if on { palette.accent } else { palette.dim };
            let (top, bottom) = (y_of(value.max(0.0)), y_of(value.min(0.0)));
            painter.rect_filled(
                Rect::from_min_max(pos2(track.left(), top), pos2(track.right(), bottom)),
                2.0,
                fill,
            );
            painter.hline(
                (track.left() - 3.0)..=(track.right() + 3.0),
                y_of(0.0),
                Stroke::new(1.0, palette.dim),
            );
            let handle = pos2(track.center().x, y_of(*value));
            painter.circle_filled(handle, 7.0, palette.text);
            if response.hovered() || response.dragged() {
                painter.text(
                    pos2(track.center().x, rect.top() + 2.0),
                    egui::Align2::CENTER_TOP,
                    format!("{value:+.1}"),
                    theme::regular(11.0),
                    palette.secondary,
                );
            }
        }
        theme::text(ui, label, theme::regular(11.5), palette.secondary);
        changed
    })
    .inner
}

/// The equalizer's response over the audible range, the bands marked on
/// it: the shape says what a row of numbers cannot.
fn eq_curve(ui: &mut egui::Ui, palette: &Palette, settings: &crate::eq::EqSettings) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 120.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, f32::from(theme::RADIUS), palette.window);
    let plot = rect.shrink2(vec2(10.0, 12.0));
    let (low, high) = (20f32.log10(), 20_000f32.log10());
    let x_of = |hz: f32| plot.left() + (hz.log10() - low) / (high - low) * plot.width();
    let y_of = |db: f32| {
        plot.center().y
            - db.clamp(-crate::eq::RANGE_DB, crate::eq::RANGE_DB) / crate::eq::RANGE_DB
                * plot.height()
                / 2.0
    };
    for db in [-12.0, -6.0, 0.0, 6.0, 12.0] {
        let color = if db == 0.0 {
            palette.dim
        } else {
            palette.outline
        };
        painter.hline(plot.x_range(), y_of(db), Stroke::new(1.0, color));
    }
    for hz in crate::eq::BANDS {
        painter.vline(x_of(hz), plot.y_range(), Stroke::new(1.0, palette.outline));
    }
    let curve = settings.curve();
    let points: Vec<egui::Pos2> = (0..=240)
        .map(|step| {
            let t = step as f32 / 240.0;
            let hz = 10f32.powf(low + t * (high - low));
            pos2(plot.left() + t * plot.width(), y_of(curve.db_at(hz)))
        })
        .collect();
    let color = if settings.on {
        palette.accent
    } else {
        palette.dim
    };
    painter.add(egui::Shape::line(points, Stroke::new(2.5, color)));
    for (hz, db) in crate::eq::BANDS.iter().zip(settings.bands_db) {
        painter.circle_filled(pos2(x_of(*hz), y_of(db + settings.preamp_db)), 3.0, color);
    }
}

#[cfg(test)]
mod tests {
    use super::{RELEASE_NOTES_URL, RowText, row_matches, section_matches};

    /// macOS has a menu bar where Linux and Windows have a tray, and the
    /// start-up choices say so (#1006).
    #[test]
    fn starting_hidden_names_the_menu_bar_on_macos_and_the_tray_elsewhere() {
        use fastframe_autostart::{Start, State};
        let locale = crate::i18n::Locale::English;
        let [_, _, (_, hidden)] = super::start_with_computer_choices(locale);
        let texts = [
            hidden.into_owned(),
            super::start_with_computer_detail(
                locale,
                Some(State::On(Start::Hidden)),
                Some(Start::Hidden),
                false,
            )
            .into_owned(),
            super::start_with_computer_detail(locale, Some(State::Off), None, true).into_owned(),
        ];
        for text in texts {
            if cfg!(target_os = "macos") {
                assert!(
                    text.contains("menu bar") && !text.contains("tray"),
                    "{text}"
                );
            } else {
                assert!(
                    text.contains("tray") && !text.contains("menu bar"),
                    "{text}"
                );
            }
        }
    }

    /// Save preset saves the typed name, and the saved preset in use offers
    /// its Delete (#702).
    #[test]
    fn equalizer_preset_controls_save_and_delete_by_name() {
        use crate::model::Action;
        use egui::accesskit::{Action as AccessibleAction, ActionRequest, TreeId};
        let root = std::env::temp_dir().join(format!(
            "spotifast-eq-presets-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let mut app = crate::app::App::new(
            &crate::backend::Waker::default(),
            crate::paths::AppDirs {
                config: root.join("config"),
                state: root.join("state"),
                cache: root.join("cache"),
            },
            crate::settings::Settings::default(),
            crate::app::AppOptions {
                media_controls: false,
                restore_sign_in: false,
                tray: false,
                autostart: false,
            },
        );
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        crate::theme::install(&ctx);
        let frame = |app: &mut crate::app::App, current: Option<&str>, events| {
            app.actions.clear();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 400.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| super::eq_preset_controls(app, ui, current),
            );
            output.textures_delta.clear();
            output.platform_output.accesskit_update.unwrap()
        };
        let click = |tree: &egui::accesskit::TreeUpdate, label: &str| {
            let (id, node) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .unwrap_or_else(|| panic!("missing {label}"));
            assert!(!node.is_disabled(), "{label} is enabled");
            vec![egui::Event::AccessKitActionRequest(ActionRequest {
                target_tree: TreeId::ROOT,
                target_node: *id,
                action: AccessibleAction::Click,
                data: None,
            })]
        };
        let tree = frame(&mut app, None, vec![]);
        assert!(
            tree.nodes
                .iter()
                .any(|(_, node)| node.label() == Some("Save preset") && node.is_disabled()),
            "nothing to save without a name"
        );
        assert!(
            !tree.nodes.iter().any(|(_, node)| node
                .label()
                .is_some_and(|label| label.starts_with("Delete"))),
            "a built-in preset cannot be deleted"
        );
        // Type into the field: focus it first, then send the text.
        let field = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == egui::accesskit::Role::TextInput)
            .map(|(id, _)| *id)
            .expect("the name field");
        frame(
            &mut app,
            None,
            vec![egui::Event::AccessKitActionRequest(ActionRequest {
                target_tree: TreeId::ROOT,
                target_node: field,
                action: AccessibleAction::Focus,
                data: None,
            })],
        );
        frame(&mut app, None, vec![egui::Event::Text("AirPods".into())]);
        let tree = frame(&mut app, None, vec![]);
        frame(&mut app, None, click(&tree, "Save preset"));
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::SaveEqPreset(name) if name == "AirPods")),
            "{:?}",
            app.actions
        );
        let tree = frame(&mut app, Some("AirPods"), vec![]);
        frame(&mut app, Some("AirPods"), click(&tree, "Delete “AirPods”"));
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::DeleteEqPreset(name) if name == "AirPods"))
        );
        app.backend.shutdown();
    }

    /// About names fastframe, and a search for it finds the button that
    /// opens fastframe.dev.
    #[test]
    fn about_links_to_fastframe() {
        use crate::model::Action;
        use egui::accesskit::{Action as AccessibleAction, ActionRequest, TreeId};
        let root = std::env::temp_dir().join(format!(
            "spotifast-about-fastframe-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let mut app = crate::app::App::new(
            &crate::backend::Waker::default(),
            crate::paths::AppDirs {
                config: root.join("config"),
                state: root.join("state"),
                cache: root.join("cache"),
            },
            crate::settings::Settings::default(),
            crate::app::AppOptions {
                media_controls: false,
                restore_sign_in: false,
                tray: false,
                autostart: false,
            },
        );
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        crate::theme::install(&ctx);
        ctx.data_mut(|data| {
            data.insert_temp(
                egui::Id::unique(super::SETTINGS_FILTER_ID),
                "fastframe".to_owned(),
            );
        });
        let frame = |app: &mut crate::app::App, events| {
            app.actions.clear();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 800.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| super::show(app, ui),
            );
            output.textures_delta.clear();
            output.platform_output.accesskit_update.unwrap()
        };
        frame(&mut app, vec![]);
        let tree = frame(&mut app, vec![]);
        let (id, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("fastframe"))
            .expect("a fastframe button in About");
        frame(
            &mut app,
            vec![egui::Event::AccessKitActionRequest(ActionRequest {
                target_tree: TreeId::ROOT,
                target_node: *id,
                action: AccessibleAction::Click,
                data: None,
            })],
        );
        assert!(
            app.actions.iter().any(
                |action| matches!(action, Action::OpenUrl(url) if url == "https://fastframe.dev")
            ),
            "{:?}",
            app.actions
        );
        app.backend.shutdown();
    }

    #[test]
    fn release_notes_open_the_running_version_release_page() {
        assert_eq!(
            RELEASE_NOTES_URL,
            format!(
                "https://github.com/crmne/spotifast/releases/tag/v{}",
                env!("CARGO_PKG_VERSION")
            )
        );
    }

    #[test]
    fn empty_filter_matches_everything() {
        assert!(row_matches(
            "",
            "Normalize volume",
            "Keep loud tracks level"
        ));
        assert!(section_matches(
            "",
            "Playback on this computer",
            &[RowText::new("Status", "Spotify")]
        ));
    }

    #[test]
    fn row_matches_title_or_description_case_insensitively() {
        assert!(row_matches(
            "volume",
            "Normalize volume",
            "Keep loud tracks level"
        ));
        assert!(row_matches(
            "VOLUME",
            "Normalize volume",
            "Keep loud tracks level"
        ));
        assert!(row_matches(
            "quiet",
            "Normalize volume",
            "Keep loud and quiet tracks level"
        ));
        assert!(!row_matches(
            "theme",
            "Normalize volume",
            "Keep loud tracks level"
        ));
    }

    #[test]
    fn section_matches_title_or_any_row() {
        let rows = [
            RowText::new("Normalize volume", "Keep loud and quiet tracks level"),
            RowText::new("Autoplay", "Keep playing similar songs"),
        ];
        assert!(section_matches(
            "playback",
            "Playback on this computer",
            &rows
        ));
        assert!(section_matches(
            "autoplay",
            "Playback on this computer",
            &rows
        ));
        assert!(section_matches("quiet", "Playback on this computer", &rows));
        assert!(!section_matches(
            "theme",
            "Playback on this computer",
            &rows
        ));
    }

    #[test]
    fn the_slider_fill_stops_under_its_handle() {
        let ctx = egui::Context::default();
        let palette = crate::theme::Palette::dark();
        crate::theme::install(&ctx);
        crate::theme::apply(&ctx, &palette);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let mut style = (**ui.style()).clone();
            super::slider_rail_style(&mut style, &palette);
            // egui paints the accent fill this far past the handle's centre,
            // and the handle's radius is at least this for a slider of the
            // settings' height.
            let overshoot = f32::from(style.visuals.widgets.inactive.corner_radius.nw);
            let handle = style.spacing.interact_size.y / 2.5;
            assert!(overshoot < handle, "{overshoot} >= {handle}");

            super::slider_value_style(&mut style, &palette);
            assert_eq!(
                style.visuals.widgets.inactive.corner_radius,
                egui::CornerRadius::same(14)
            );
        });
        output.textures_delta.clear();
    }

    #[test]
    fn a_setting_slider_draws_its_rail_and_value_box() {
        let ctx = egui::Context::default();
        let palette = crate::theme::Palette::dark();
        crate::theme::install(&ctx);
        crate::theme::apply(&ctx, &palette);
        let mut value = 42u32;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let response =
                super::setting_slider(ui, &palette, &mut value, 2..=300, |s| s, |v| v.suffix(" s"));
            // The rail and the box sit side by side, so together they are
            // wider than the rail alone.
            assert!(response.rect.width() > ui.spacing().slider_width);
        });
        output.textures_delta.clear();
    }
}
