//! The Spotify Connect device picker.

use egui::{Align, Layout, Rect, Sense, pos2, vec2};
use fastframe_audio::DeviceInfo;

use crate::api::models::Device;
use crate::app::{App, PlayOutput};
use crate::i18n::gettext;
use crate::model::Action;
use crate::theme::{self, Icon};

pub const BUTTON_RECT_ID: &str = "devices-button-rect";

enum OutputRow {
    Device(Device),
    Receiver(crate::zeroconf::Receiver),
}

impl OutputRow {
    /// Spotify's transfer identity, used to keep the active output first.
    fn identity(&self) -> Option<&str> {
        match self {
            Self::Device(device) => device.id.as_deref(),
            Self::Receiver(receiver) => receiver.device_id.as_deref(),
        }
    }

    /// The display label used only after selection history ties.
    fn name(&self) -> &str {
        match self {
            Self::Device(device) => &device.name,
            Self::Receiver(receiver) => &receiver.name,
        }
    }

    /// A stable UI identity even while nearby rows are inserted or reordered.
    fn widget_key(&self) -> String {
        match self {
            Self::Device(device) => format!("connect:{:?}:{}", device.id, device.name),
            Self::Receiver(receiver) => format!(
                "receiver:{}:{}:{}",
                receiver.cast, receiver.address, receiver.port
            ),
        }
    }

    /// Cast preference identity is distinct from its name-derived transfer ID.
    fn preference_key(&self) -> Option<String> {
        match self {
            Self::Device(device) => device.id.clone(),
            Self::Receiver(receiver) => receiver.preference_key(),
        }
    }
}

/// Active output first, then account-scoped frequency, recency and stable ties.
fn rank_outputs(
    rows: &mut [OutputRow],
    history: &crate::device_history::DeviceHistory,
    account: Option<&str>,
    active: Option<&str>,
) {
    rows.sort_by_cached_key(|row| {
        (
            row.identity().is_none_or(|id| Some(id) != active),
            history.rank(account, row.preference_key().as_deref()),
            row.name().to_lowercase(),
            row.widget_key(),
        )
    });
}

// A restricted speaker can be missing its id in playback, or absent
// from the device list altogether. Match only a unique speaker name
// for display. Never route a command by name.
fn include_output(devices: &mut Vec<Device>, output: &Device) -> Option<String> {
    if let Some(id) = &output.id {
        if !devices.iter().any(|device| device.id == output.id) {
            devices.push(output.clone());
        }
        return Some(id.clone());
    }
    if !output.is_restricted || output.name.is_empty() {
        return None;
    }
    let mut matching = devices.iter().filter(|device| {
        device.id.is_some()
            && (device.is_restricted || device.kind.eq_ignore_ascii_case("speaker"))
            && device.name == output.name
    });
    let first = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    first.id.clone()
}

fn receiver_is_listed(receiver: &crate::zeroconf::Receiver, devices: &[Device]) -> bool {
    devices
        .iter()
        .any(|device| match receiver.device_id.as_deref() {
            Some(id) => device.id.as_deref() == Some(id),
            None => device.name == receiver.name,
        })
}

fn apply_receiver_info(devices: &mut [Device], receivers: &[crate::zeroconf::Receiver]) {
    for device in devices {
        if device.id.is_some()
            && let Some(receiver) = receivers
                .iter()
                .find(|receiver| receiver.device_id == device.id)
        {
            device.name.clone_from(&receiver.name);
            if device.kind.is_empty() {
                device.kind.clone_from(&receiver.kind);
            }
        }
    }
}

pub fn device_icon(kind: &str) -> Icon {
    // The same console can arrive as GAMECONSOLE from getInfo,
    // GameConsole from the Web API and GAME_CONSOLE from Connect.
    let mut kind = kind.to_ascii_lowercase();
    kind.retain(|c| !matches!(c, '_' | ' ' | '-'));
    match kind.as_str() {
        "computer" | "chromebook" => Icon::Laptop,
        "smartphone" => Icon::Smartphone,
        "tablet" => Icon::Tablet,
        "tv" | "stb" => Icon::Tv,
        "gameconsole" => Icon::Gamepad,
        "automobile" | "carthing" => Icon::Car,
        "castaudio" | "castvideo" => Icon::Cast,
        "smartwatch" => Icon::Watch,
        "avr" => Icon::Stereo,
        "audiodongle" => Icon::AudioPlug,
        "homething" => Icon::House,
        _ => Icon::Speaker,
    }
}

/// The destination decides the icon. Starting or pausing a song never
/// turns this computer (including its own Soloist) into a speaker.
pub(super) fn output_icon(output: &PlayOutput) -> Icon {
    match output {
        PlayOutput::Local(_) => Icon::Laptop,
        PlayOutput::Remote { device, .. } => device_icon(&device.kind),
        PlayOutput::Checking | PlayOutput::Unavailable => Icon::Speaker,
    }
}

pub(super) fn output_badge(app: &App) -> Option<(Icon, String)> {
    let locale = app.locale;
    let output = app.play_output();
    let label = match &output {
        PlayOutput::Checking => gettext(locale, "Checking…").into_owned(),
        PlayOutput::Local(_) => gettext(locale, "Playback on this computer").into_owned(),
        PlayOutput::Unavailable => return None,
        PlayOutput::Remote { device, playing } => match (*playing, device.name.is_empty()) {
            (true, false) => {
                // Translators: {device} is the name of the device playing the music.
                gettext(locale, "Playing on {device}").replace("{device}", &device.name)
            }
            (false, false) => {
                // Translators: {device} is where the next song will play.
                gettext(locale, "Play on {device}").replace("{device}", &device.name)
            }
            (true, true) => gettext(locale, "Playing on another device").into_owned(),
            (false, true) => gettext(locale, "Play on another device").into_owned(),
        },
    };
    Some((output_icon(&output), label))
}

/// The ground a row takes under the pointer. It keeps its own clock, apart
/// from the one that grows the row's icon.
fn paint_row_hover(ui: &egui::Ui, response: &egui::Response, fill: egui::Color32, hovered: bool) {
    let id = response.id.with("row");
    super::widgets::paint_hover_fill(ui, id, response.rect, fill, hovered);
}

/// A row offering to authorize local playback on this computer.
fn enable_playback_row(app: &mut App, ui: &mut egui::Ui) {
    use egui::{Rect, Sense, Vec2, pos2, vec2};
    let palette = app.palette;
    let authorizing = matches!(
        app.local_playback,
        crate::backend::LocalPlayback::Authorizing
            | crate::backend::LocalPlayback::Connecting
            | crate::backend::LocalPlayback::WaitingForNetwork
    );
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
    // Translators: {name} is the name this computer uses in Spotify Connect.
    let name =
        gettext(app.locale, "{name} (this computer)").replace("{name}", &app.settings.device_name);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !authorizing, &name));
    let hovered = response.hovered() && !authorizing;
    paint_row_hover(ui, &response, palette.surface_hover, hovered);
    let icon_rect =
        Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), Vec2::splat(22.0));
    let size = theme::hover_size(ui.ctx(), response.id, 22.0, hovered);
    theme::paint_icon(ui, Icon::Laptop, icon_rect, size, palette.text);
    let painter = ui.painter().with_clip_rect(rect);
    painter.text(
        pos2(rect.left() + 48.0, rect.center().y - 9.0),
        egui::Align2::LEFT_CENTER,
        &name,
        theme::medium(14.0),
        palette.text,
    );
    painter.text(
        pos2(rect.left() + 48.0, rect.center().y + 10.0),
        egui::Align2::LEFT_CENTER,
        if authorizing {
            gettext(app.locale, "Setting up…")
        } else {
            gettext(app.locale, "Set up playback here")
        },
        theme::regular(12.0),
        palette.accent,
    );
    if authorizing {
        let mut spin = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_center_size(
                    pos2(rect.right() - 18.0, rect.center().y),
                    Vec2::splat(20.0),
                ))
                .layout(egui::Layout::centered_and_justified(
                    egui::Direction::LeftToRight,
                )),
        );
        theme::spinner(&mut spin, 16.0, palette.accent);
    }
    if response.clicked() && !authorizing {
        app.actions.push(Action::EnablePlayback);
    }
    ui.painter().hline(
        rect.x_range().shrink(6.0),
        rect.bottom(),
        egui::Stroke::new(1.0, palette.outline),
    );
    ui.add_space(4.0);
}

/// A receiver announced on the local network but not yet in the account.
/// Choosing it hands over the account, after which it behaves like any other
/// Spotify Connect device.
fn receiver_row(app: &mut App, ui: &mut egui::Ui, receiver: &crate::zeroconf::Receiver) {
    use egui::{Rect, Sense, Vec2, pos2, vec2};
    let palette = app.palette;
    let activating = app.activating_receiver.as_deref() == Some(receiver.name.as_str());
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !activating, &receiver.name));
    let hovered = response.hovered() && !activating;
    paint_row_hover(ui, &response, palette.surface_hover, hovered);
    let icon_rect =
        Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), Vec2::splat(22.0));
    let icon = if receiver.cast {
        Icon::Cast
    } else {
        device_icon(&receiver.kind)
    };
    let size = theme::hover_size(ui.ctx(), response.id, 22.0, hovered);
    theme::paint_icon(ui, icon, icon_rect, size, palette.text);
    let painter = ui.painter().with_clip_rect(rect);
    crate::bidi::paint_line(
        &painter,
        rect.left() + 48.0,
        rect.right() - if activating { 36.0 } else { 12.0 },
        rect.center().y - 9.0,
        &receiver.name,
        theme::medium(14.0),
        palette.text,
    );
    painter.text(
        pos2(rect.left() + 48.0, rect.center().y + 10.0),
        egui::Align2::LEFT_CENTER,
        if activating {
            gettext(app.locale, "Connecting…")
        } else {
            gettext(app.locale, "On your network, click to connect")
        },
        theme::regular(12.0),
        palette.secondary,
    );
    if activating {
        let mut spin = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_center_size(
                    pos2(rect.right() - 18.0, rect.center().y),
                    Vec2::splat(20.0),
                ))
                .layout(egui::Layout::centered_and_justified(
                    egui::Direction::LeftToRight,
                )),
        );
        theme::spinner(&mut spin, 16.0, palette.accent);
    }
    if response.clicked() && !activating {
        app.actions
            .push(Action::ActivateReceiver(Box::new(receiver.clone())));
    }
}

/// The name to show for the saved output: the listed device whose id it
/// is, or whose name an older build saved; otherwise what was saved.
fn saved_output_name<'a>(saved: &'a str, devices: &'a [DeviceInfo]) -> &'a str {
    devices
        .iter()
        .find(|device| device.id.as_str() == saved)
        .or_else(|| devices.iter().find(|device| device.name == saved))
        .map_or(saved, |device| device.name.as_str())
}

/// Where this computer plays: the system's default output or a device,
/// shown by name and saved by its id in `audio_device` (#963). Choosing one
/// restarts local playback on it. Listed only when asked, so the popup
/// opens at once; a saved device lists them once, for its name.
/// The room between the lists and the edge of the panel or menu they are in.
fn edge_padding(docked: bool) -> i8 {
    if docked {
        theme::SIDE_PANEL_PADDING
    } else {
        theme::MENU_PADDING
    }
}

fn output_picker(app: &mut App, ui: &mut egui::Ui, docked: bool) {
    let palette = app.palette;
    let locale = app.locale;
    let open_id = ui.make_persistent_id("audio-output-open");
    let mut open = ui.data(|data| data.get_temp::<bool>(open_id).unwrap_or(false));
    super::widgets::picker_separator(ui, &palette);
    let system_default = gettext(locale, "System default").into_owned();
    let label = gettext(locale, "Audio output");
    let current = app.settings.audio_device.clone();
    if current.is_some() && matches!(app.output_devices, crate::model::Loadable::NotLoaded) {
        app.actions.push(Action::ListOutputDevices);
    }
    let listed = app.output_devices.get().map_or(&[][..], Vec::as_slice);
    let current_name = current
        .as_deref()
        .map(|saved| saved_output_name(saved, listed).to_string());
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.as_ref()));
    paint_row_hover(ui, &response, palette.surface_hover, response.hovered());
    let paint = |icon, x, size| {
        let size = theme::hover_size(ui.ctx(), response.id, size, response.hovered());
        let center = pos2(x, rect.center().y);
        let bounds = Rect::from_center_size(center, egui::Vec2::splat(size));
        theme::paint_icon(ui, icon, bounds, size, palette.secondary);
    };
    paint(Icon::Volume2, rect.left() + 24.0, 18.0);
    let painter = ui.painter().with_clip_rect(rect);
    painter.text(
        pos2(rect.left() + 48.0, rect.center().y - 8.0),
        egui::Align2::LEFT_CENTER,
        label.as_ref(),
        theme::medium(14.0),
        palette.secondary,
    );
    crate::bidi::paint_line(
        &painter,
        rect.left() + 48.0,
        rect.right() - 36.0,
        rect.center().y + 9.0,
        current_name.as_deref().unwrap_or(&system_default),
        theme::regular(12.0),
        palette.secondary,
    );
    let chevron = if open {
        Icon::ChevronUp
    } else {
        Icon::ChevronDown
    };
    paint(chevron, rect.right() - 18.0, 16.0);
    if response.clicked() {
        open = !open;
        if open {
            app.actions.push(Action::ListOutputDevices);
        }
    }
    ui.data_mut(|data| data.insert_temp(open_id, open));
    if !open {
        return;
    }
    match &app.output_devices {
        crate::model::Loadable::Loaded(devices) => {
            // The saved device's row: by its id, or by the name an older
            // build saved.
            let chosen = current.as_deref().and_then(|saved| {
                devices
                    .iter()
                    .position(|device| device.id.as_str() == saved)
                    .or_else(|| devices.iter().position(|device| device.name == saved))
            });
            let mut choices: Vec<(Option<String>, String, bool)> =
                vec![(None, system_default.clone(), current.is_none())];
            choices.extend(devices.iter().enumerate().map(|(index, device)| {
                (
                    Some(device.id.as_str().to_string()),
                    device.name.clone(),
                    chosen == Some(index),
                )
            }));
            // A saved device that is unplugged stays listed, so the choice
            // shows and can be changed.
            if let Some(saved) = current.as_ref().filter(|_| chosen.is_none()) {
                choices.push((Some(saved.clone()), saved.clone(), true));
            }
            // As tall as its rows, up to six; the popup grows upwards from
            // the button, so the list asks for its height rather than taking
            // what last frame's popup left below it.
            let height = (choices.len() as f32 * 34.0).min(204.0);
            let height = if docked {
                height.min(ui.available_height().max(34.0))
            } else {
                height
            };
            let outputs = egui::ScrollArea::vertical()
                .id_salt("audio-outputs")
                .max_height(height)
                .min_scrolled_height(height);
            let edge = super::widgets::EdgeList::new(ui, edge_padding(docked)).height(height);
            edge.show(ui, outputs, |ui| {
                for (choice, name, selected) in choices {
                    if super::widgets::picker_item(
                        ui,
                        &palette,
                        Some(if selected { Icon::Check } else { Icon::Speaker }),
                        &name,
                    ) && !selected
                    {
                        app.actions.push(Action::SetAudioDevice(choice));
                    }
                }
            });
        }
        crate::model::Loadable::Failed(_) => {
            theme::subtle(
                ui,
                &palette,
                &gettext(locale, "Couldn't list this computer's audio outputs."),
            );
        }
        _ => {
            theme::subtle(ui, &palette, &gettext(locale, "Finding audio outputs…"));
        }
    }
}

pub fn popup(app: &mut App, ctx: &egui::Context) {
    if !app.show_devices {
        return;
    }
    let palette = app.palette;
    let button = ctx
        .data(|data| data.get_temp::<Rect>(egui::Id::unique(BUTTON_RECT_ID)))
        .unwrap_or_else(|| Rect::from_min_size(pos2(400.0, 400.0), vec2(0.0, 0.0)));
    let width = 320.0;
    let position = pos2(
        (button.right() - width).max(8.0),
        (button.top() - 12.0).max(8.0),
    );
    let area = egui::Area::new(egui::Id::unique("devices-popup"))
        .order(egui::Order::Foreground)
        .fixed_pos(position)
        .pivot(egui::Align2::LEFT_BOTTOM)
        .show(ctx, |ui| {
            super::widgets::menu_frame(&palette).show(ui, |ui| {
                ui.set_width(width);
                contents(
                    app,
                    ui,
                    Some((position.y - ctx.content_rect().top() - 62.0).clamp(52.0, 416.0)),
                );
            });
        });
    let popup_rect = area.response.rect;
    let clicked_outside = ctx.input(|input| {
        input.pointer.any_pressed()
            && input
                .pointer
                .interact_pos()
                .is_some_and(|pos| !popup_rect.contains(pos) && !button.contains(pos))
    });
    if clicked_outside {
        app.show_devices = false;
    }
}

pub(super) fn contents(app: &mut App, ui: &mut egui::Ui, popup_limit: Option<f32>) {
    let palette = app.palette;
    let locale = app.locale;
    let title = gettext(locale, "Connect to a device");
    let controls = |ui: &mut egui::Ui| {
        if app.devices_loading {
            theme::spinner(ui, 16.0, palette.accent);
        } else if theme::icon_button(
            ui,
            Icon::Refresh,
            if popup_limit.is_some() { 15.0 } else { 18.0 },
            palette.secondary,
            palette.text,
            &gettext(locale, "Refresh"),
        )
        .clicked()
        {
            app.actions.push(Action::RefreshDevices);
        }
    };
    if popup_limit.is_some() {
        // The floating picker must shrink back around a single device.
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            theme::text(ui, title.as_ref(), theme::bold(16.0), palette.text);
            ui.with_layout(Layout::right_to_left(Align::Center), controls);
        });
        ui.add_space(4.0);
    } else {
        if super::widgets::panel_title(ui, &palette, locale, &title, controls) {
            app.actions.push(Action::CloseSidePanel);
        }
    }
    let local_id = app.local_device_id.clone();
    let soloist_id = app.soloist_device_id.clone();
    // Offer one local destination once the managed player is
    // ready. Keep an actually playing built-in engine visible;
    // switching Soloist off in Settings restores its idle row.
    let hide_builtin = soloist_id.is_some() && !app.local.is_active();
    let mut devices: Vec<Device> = app.devices.clone();
    if app.local_ready
        && let Some(local_id) = &local_id
        && !devices
            .iter()
            .any(|device| device.id.as_deref() == Some(local_id.as_str()))
    {
        devices.insert(
            0,
            Device {
                id: Some(local_id.clone()),
                // Named without its suffix; the row below adds it.
                name: app.settings.device_name.clone(),
                is_active: app.local.is_active(),
                is_restricted: false,
                volume_percent: Some(crate::app::volume_to_percent(app.local.volume)),
                supports_volume: Some(true),
                kind: "computer".into(),
            },
        );
    }
    let output = app.play_output();
    let active_icon = output_icon(&output);
    let playing = match &output {
        PlayOutput::Remote { playing, .. } => *playing,
        PlayOutput::Local(_) => app.believed_playing(),
        _ => false,
    };
    let active_id = match &output {
        PlayOutput::Local(id) => id.clone(),
        PlayOutput::Remote { device, .. } => device.id.clone(),
        PlayOutput::Checking | PlayOutput::Unavailable => None,
    };
    // Spotify leaves a Sonos out of its list; it is offered from
    // the network instead and driven over Connect.
    for receiver in &app.receivers {
        let listed = devices
            .iter()
            .any(|device| device.id.is_some() && device.id == receiver.device_id);
        if !listed
            && let Some(row) = crate::sonos::device_row(receiver, receiver.device_id == active_id)
        {
            devices.push(row);
        }
    }
    apply_receiver_info(&mut devices, &app.receivers);
    let mut seen = std::collections::HashSet::new();
    devices.retain(|device| device.id.as_ref().is_none_or(|id| seen.insert(id.clone())));

    let active_id = match &output {
        PlayOutput::Remote { device, .. }
            if !device.name.is_empty() && (soloist_id.is_some() || device.is_restricted) =>
        {
            include_output(&mut devices, device)
        }
        _ => active_id,
    };

    // Receivers on the network that Spotify has not listed yet.
    // They are real speakers the user can see in the official
    // client, so offering them here is the whole point.
    let waiting: Vec<crate::zeroconf::Receiver> = app
        .receivers
        .iter()
        .filter(|receiver| !receiver_is_listed(receiver, &devices))
        .cloned()
        .collect();

    let mut rows: Vec<_> = devices
        .into_iter()
        .map(OutputRow::Device)
        .chain(waiting.into_iter().map(OutputRow::Receiver))
        .collect();
    if hide_builtin {
        rows.retain(|row| {
            row.identity()
                .is_none_or(|id| Some(id) != local_id.as_deref())
        });
    }
    rank_outputs(
        &mut rows,
        &app.device_history,
        app.user_id(),
        active_id.as_deref(),
    );

    // Keep room for the expanded local output list even with many receivers.
    let output = app.local_ready && !hide_builtin;
    let open_id = ui.make_persistent_id("audio-output-open");
    let extra = if output && ui.data(|d| d.get_temp::<bool>(open_id).unwrap_or(false)) {
        210.0
    } else {
        0.0
    };
    let reserved = if output { 112.0 + extra } else { 44.0 };
    let max_height =
        popup_limit.unwrap_or_else(|| (ui.available_height() - reserved + 36.0).max(52.0));
    let edge = super::widgets::EdgeList::new(ui, edge_padding(popup_limit.is_none()));
    edge.height(max_height).autoscroll(
        ui,
        "connect-device-list",
        egui::ScrollArea::vertical()
            // Grow past the Area's remembered height when discovery
            // adds devices. Short lists still shrink to their contents.
            .min_scrolled_height(max_height)
            .max_height(max_height),
        egui::Vec2b::new(false, true),
        |ui| {
            if !app.local_ready && soloist_id.is_none() {
                enable_playback_row(app, ui);
            }
            if rows.is_empty() && app.local_ready {
                ui.add_space(8.0);
                theme::subtle(
                    ui,
                    &palette,
                    &gettext(
                        locale,
                        "No devices found. Open Spotify on another device, then refresh.",
                    ),
                );
                ui.add_space(8.0);
            }

            for row in &rows {
                ui.push_id(row.widget_key(), |ui| {
                    let OutputRow::Device(device) = row else {
                        if let OutputRow::Receiver(receiver) = row {
                            receiver_row(app, ui, receiver);
                        }
                        return;
                    };
                    let is_local = device.id.is_some() && device.id == local_id;
                    let is_soloist = device.id.is_some() && device.id == soloist_id;
                    let active = device.id.is_some() && device.id == active_id;
                    let name = if is_soloist {
                        gettext(locale, "This computer").into_owned()
                    } else if is_local {
                        // Translators: {name} is the name this computer uses in Spotify Connect.
                        gettext(locale, "{name} (this computer)").replace("{name}", &device.name)
                    } else {
                        device.name.clone()
                    };
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
                    response
                        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                    let hovered = response.hovered();
                    paint_row_hover(ui, &response, palette.surface_hover, hovered);
                    let color = if active { palette.accent } else { palette.text };
                    let icon_rect = Rect::from_center_size(
                        pos2(rect.left() + 24.0, rect.center().y),
                        egui::Vec2::splat(22.0),
                    );
                    let icon = if active {
                        active_icon
                    } else if is_soloist || is_local {
                        Icon::Laptop
                    } else {
                        device_icon(&device.kind)
                    };
                    let size = theme::hover_size(ui.ctx(), response.id, 22.0, hovered);
                    theme::paint_icon(ui, icon, icon_rect, size, color);
                    let painter = ui.painter().with_clip_rect(rect);
                    crate::bidi::paint_line(
                        &painter,
                        rect.left() + 48.0,
                        rect.right() - if active { 36.0 } else { 12.0 },
                        rect.center().y - 9.0,
                        &name,
                        theme::medium(14.0),
                        color,
                    );
                    let status = if is_soloist {
                        "Soloist".to_owned()
                    } else if active && playing {
                        gettext(locale, "Listening on this device").into_owned()
                    } else if active {
                        gettext(locale, "Play here").into_owned()
                    } else if device.is_restricted {
                        gettext(locale, "Restricted").into_owned()
                    } else if is_local {
                        gettext(locale, "Play here").into_owned()
                    } else {
                        device.kind.replace('_', " ")
                    };
                    painter.text(
                        pos2(rect.left() + 48.0, rect.center().y + 10.0),
                        egui::Align2::LEFT_CENTER,
                        status,
                        theme::regular(12.0),
                        if active {
                            palette.accent
                        } else {
                            palette.secondary
                        },
                    );
                    if active {
                        let dot = pos2(rect.right() - 20.0, rect.center().y);
                        ui.painter().circle_filled(dot, 4.0, palette.accent);
                    }
                    // While a speaker connects, this computer still
                    // plays, and choosing it keeps playback here.
                    if response.clicked()
                        && (!active || (is_local && app.leaving_this_computer()))
                        && let Some(id) = &device.id
                    {
                        app.actions.push(Action::Transfer(id.clone()));
                    }
                });
            }
        },
    );
    if app.local_ready && !hide_builtin {
        output_picker(app, ui, popup_limit.is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_icons_match_across_discovery_and_spotify() {
        for (kind, expected) in [
            ("GAMECONSOLE", Icon::Gamepad),
            ("GameConsole", Icon::Gamepad),
            ("GAME_CONSOLE", Icon::Gamepad),
            ("Game Console", Icon::Gamepad),
            ("Chromebook", Icon::Laptop),
            ("CarThing", Icon::Car),
            ("CAR_THING", Icon::Car),
            ("AudioDongle", Icon::AudioPlug),
            ("AUDIO_DONGLE", Icon::AudioPlug),
            ("AVR", Icon::Stereo),
            ("STB", Icon::Tv),
            ("HOME_THING", Icon::House),
            ("CastVideo", Icon::Cast),
            ("CAST_AUDIO", Icon::Cast),
            ("SPEAKER", Icon::Speaker),
            ("Unknown", Icon::Speaker),
            ("", Icon::Speaker),
        ] {
            assert_eq!(device_icon(kind), expected, "{kind}");
        }
    }

    #[test]
    fn picker_includes_an_unlisted_phone_and_only_matches_unique_speakers() {
        let mut devices = Vec::new();
        let mut output = Device {
            name: "S23".into(),
            id: Some("phone".into()),
            ..Default::default()
        };
        assert_eq!(super::include_output(&mut devices, &output), output.id);
        assert_eq!(devices.len(), 1);
        output.name = "Kitchen".into();
        output.is_restricted = true;
        let receiver = crate::zeroconf::Receiver {
            name: output.name.clone(),
            device_id: Some("speaker".into()),
            address: "127.0.0.1".parse().unwrap(),
            port: 1400,
            path: "/spotifyzc".into(),
            kind: String::new(),
            cast: false,
        };
        devices.push(crate::sonos::device_row(&receiver, false).unwrap());
        output.id = None;
        let active = super::include_output(&mut devices, &output);
        assert_eq!(active.as_deref(), Some("speaker"));
        devices.push(devices[1].clone());
        assert_eq!(super::include_output(&mut devices, &output), None);
    }

    #[test]
    fn active_then_frequent_outputs_rank_across_both_kinds_of_row() {
        let mut history = crate::device_history::DeviceHistory::default();
        let cast = crate::zeroconf::Receiver {
            name: "Z speaker".into(),
            device_id: Some("cast-id".into()),
            address: "192.0.2.1".parse().unwrap(),
            port: 8009,
            path: "/".into(),
            kind: String::new(),
            cast: true,
        };
        history.record("alice", &cast.preference_key().unwrap());
        let mut rows = vec![
            OutputRow::Device(Device {
                id: Some("unknown".into()),
                name: "A phone".into(),
                ..Default::default()
            }),
            OutputRow::Receiver(cast),
            OutputRow::Device(Device {
                id: Some("active".into()),
                name: "Current output".into(),
                ..Default::default()
            }),
        ];
        rank_outputs(&mut rows, &history, Some("alice"), Some("active"));
        assert_eq!(
            rows.iter().map(OutputRow::identity).collect::<Vec<_>>(),
            [Some("active"), Some("cast-id"), Some("unknown")]
        );
        rank_outputs(&mut rows, &history, Some("bob"), Some("active"));
        assert_eq!(
            rows.iter().map(OutputRow::identity).collect::<Vec<_>>(),
            [Some("active"), Some("unknown"), Some("cast-id")]
        );
    }

    #[test]
    fn a_same_named_cast_at_another_address_cannot_inherit_a_preference() {
        let speaker = crate::zeroconf::Receiver {
            name: "Z room".into(),
            device_id: Some("same-name-id".into()),
            address: "192.0.2.1".parse().unwrap(),
            port: 8009,
            path: "/".into(),
            kind: String::new(),
            cast: true,
        };
        let other = crate::zeroconf::Receiver {
            address: "192.0.2.2".parse().unwrap(),
            ..speaker.clone()
        };
        let mut history = crate::device_history::DeviceHistory::default();
        history.record("alice", &speaker.preference_key().unwrap());
        history.record("alice", "same-name-id");
        let mut rows = vec![
            OutputRow::Receiver(other),
            OutputRow::Device(Device {
                id: Some("phone".into()),
                name: "A phone".into(),
                ..Default::default()
            }),
            OutputRow::Receiver(speaker),
        ];
        rank_outputs(&mut rows, &history, Some("alice"), None);
        assert!(
            matches!(&rows[0], OutputRow::Receiver(row) if row.address == "192.0.2.1".parse::<std::net::IpAddr>().unwrap())
        );
        assert_eq!(rows[1].identity(), Some("phone"));
    }

    #[test]
    fn a_receivers_identity_matches_even_when_its_advertised_name_differs() {
        let receiver = crate::zeroconf::Receiver {
            name: "SpotifyConnect".into(),
            device_id: Some("living-room".into()),
            address: "127.0.0.1".parse().unwrap(),
            port: 80,
            path: "/".into(),
            kind: "GAMECONSOLE".into(),
            cast: false,
        };
        let mut device = Device {
            id: Some("living-room".into()),
            name: "Living Room".into(),
            ..Default::default()
        };
        assert!(receiver_is_listed(&receiver, &[device.clone()]));
        let mut named = [Device {
            name: "unnamed".into(),
            ..device.clone()
        }];
        apply_receiver_info(&mut named, std::slice::from_ref(&receiver));
        assert_eq!(named[0].name, receiver.name);
        assert_eq!(named[0].kind, receiver.kind);
        assert_eq!(
            named[0].id, device.id,
            "renaming preserves the transfer target"
        );
        device.id = Some("other-room".into());
        device.name = receiver.name.clone();
        assert!(
            !receiver_is_listed(&receiver, &[device]),
            "two identities may have the same name"
        );
    }
}
