//! A song's samples: the recordings it uses, the ones that use it, and the
//! people behind it.

use egui::{Align, CornerRadius, Layout, Rect, Sense, Stroke, UiBuilder, Vec2, pos2, vec2};

use super::line::Line;
use super::widgets::ellipsized;
use crate::app::App;
use crate::i18n::{Locale, gettext, ngettext};
use crate::model::{Action, Loadable};
use crate::sample_connections::images::{Picture, Target};
use crate::sample_connections::{
    ArtistLink, Connections, Contributor, Found, Query, Recording, View,
};
use crate::theme::{self, Icon, Palette};

const WIDTH: f32 = 760.0;
const PADDING: f32 = 24.0;
/// The strip above the song, with Back and Close.
const BAR: f32 = 44.0;
const COVER: f32 = 96.0;
/// The strip below the list, with where the answer comes from.
const FOOTER: f32 = 44.0;
/// How much shorter than the window the box stays. The dialog keeps 16 points
/// clear above and below, and sets aside 104 more for a header of its own,
/// even without one. What is taller than the rest it cuts off.
const SPARE: f32 = 136.0;
/// A window shorter than this gets a smaller header, so the list keeps most
/// of the box.
const SHORT: f32 = 640.0;
const GAP: f32 = 8.0;
/// A related recording's card, and the least width two share a row at.
const CARD_HEIGHT: f32 = 72.0;
const CARD_MIN: f32 = 270.0;
/// A list left with less than this takes in the last line rather than have
/// it stay below.
const TIGHT_BODY: f32 = 100.0;
/// The least the list takes while an answer comes in.
const LEAST_BODY: f32 = 380.0;
/// A contributor's tile.
const CREDIT_HEIGHT: f32 = 60.0;
const CREDIT_MIN: f32 = 210.0;
const PORTRAIT: f32 = 44.0;

pub(super) fn show(app: &mut App, ctx: &egui::Context, view: &View) {
    let screen = ctx.content_rect();
    let cover = if screen.height() < SHORT || screen.width() < 540.0 {
        64.0
    } else {
        COVER
    };
    let hero_height = BAR + cover + if cover < COVER { 12.0 } else { 24.0 };
    let room = (screen.height() - SPARE - hero_height).max(0.0);
    let answered = matches!(&view.result, Loadable::Loaded(Found::Connections(_)));
    let footer_below = answered && room - FOOTER >= TIGHT_BODY;
    let footer_height = if footer_below { FOOTER } else { 0.0 };
    // The box is as tall as what it holds, as far as the window allows, and
    // the list scrolls in what is left. Its height is known before it is
    // placed: placed by the last frame's, a box that grew as its answer came
    // in would hang out of the window until the next repaint.
    let content_id = egui::Id::unique("sample-connections-content");
    let content = ctx
        .data(|data| data.get_temp::<f32>(content_id))
        .unwrap_or(LEAST_BODY);
    let least = match view.result {
        Loadable::Failed(_) | Loadable::Loaded(Found::Missing) => 0.0,
        // The same at every stage of the answer, so the box does not jump
        // while the samples, then the credits, come in.
        _ => LEAST_BODY,
    };
    let body_height = content.max(least).min(room - footer_height);
    let height = hero_height + body_height + footer_height;
    let top = (screen.height() - height) / 2.0;
    let mut open = true;
    let response = fastframe_ui::Dialog::new("sample-connections")
        .width(WIDTH)
        .padding(0.0)
        .close_button(false)
        .margin_top(top)
        .entrance(fastframe_ui::DialogEntrance::Fade)
        .show(ctx, &mut open, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let width = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            let (hero_rect, rest) = rect.split_top_bottom_at_y(rect.top() + hero_height);
            let (body_rect, footer_rect) = rest.split_top_bottom_at_y(rest.top() + body_height);
            hero(app, ui, view, hero_rect, cover);
            let mut list = ui.new_child(UiBuilder::new().max_rect(body_rect));
            let scrolled = egui::ScrollArea::vertical()
                // Each recording opens at its top, not where the last was left.
                .id_salt(("sample-relationships", view.request))
                .auto_shrink(false)
                .min_scrolled_height(0.0)
                .max_height(body_height)
                .show(&mut list, |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(PADDING as i8, 20))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                            body(app, ui, view);
                            if !footer_below
                                && let Loadable::Loaded(Found::Connections(connections)) =
                                    &view.result
                            {
                                ui.add_space(20.0);
                                let size = vec2(ui.available_width(), FOOTER);
                                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                                footer(app, ui, connections, rect);
                            }
                        });
                });
            let now = scrolled.content_size.y;
            if (now - content).abs() > 0.5 {
                ctx.data_mut(|data| data.insert_temp(content_id, now));
                ctx.request_discard("the sample view's content changed height");
            }
            let above = scrolled.state.clamped_offset().y;
            fade_edges(
                ui,
                &app.palette,
                body_rect,
                above,
                now - body_height - above,
            );
            if footer_below && let Loadable::Loaded(Found::Connections(connections)) = &view.result
            {
                ui.painter().hline(
                    footer_rect.x_range(),
                    footer_rect.top(),
                    Stroke::new(1.0, app.palette.outline),
                );
                footer(
                    app,
                    ui,
                    connections,
                    footer_rect.shrink2(vec2(PADDING, 0.0)),
                );
            }
        });
    app.dialog_rect = response.response.map(|response| response.rect);
    // The dialog keeps clear of the bottom by the height it had last frame,
    // so one that just shrank rests too high until it is drawn again.
    if app
        .dialog_rect
        .is_some_and(|rect| (rect.top() - screen.top() - top).abs() > 1.0)
    {
        ctx.request_repaint();
    }
    if !open {
        app.actions.push(Action::CloseDialog);
    }
}

/// Fades the list into the box where more of it is scrolled out of view, so
/// a row passing under an edge does not look cut off.
fn fade_edges(ui: &egui::Ui, palette: &Palette, rect: Rect, above: f32, below: f32) {
    const REACH: f32 = 28.0;
    let solid = palette.overlay;
    let clear = egui::Color32::TRANSPARENT;
    // It comes in with the distance left, rather than all at once.
    let edge = |hidden: f32| solid.gamma_multiply((hidden / REACH).clamp(0.0, 1.0));
    if above > 0.5 {
        let strip = Rect::from_min_size(rect.min, vec2(rect.width(), REACH));
        super::widgets::paint_vertical_gradient(ui, strip, edge(above), clear);
    }
    if below > 0.5 {
        let strip = Rect::from_min_max(pos2(rect.left(), rect.bottom() - REACH), rect.max);
        super::widgets::paint_vertical_gradient(ui, strip, clear, edge(below));
    }
}

/// Where the answer comes from.
fn footer(app: &mut App, ui: &mut egui::Ui, connections: &Connections, rect: Rect) {
    let palette = app.palette;
    let locale = app.locale;
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    if let Some(uri) = &connections.recording.spotify
        && theme::link(
            &mut row,
            gettext(locale, "Open in Spotify"),
            theme::semibold(12.5),
            palette.text,
        )
        .clicked()
        && let Some(id) = uri.strip_prefix("spotify:track:")
    {
        app.actions.push(Action::OpenUrl(format!(
            "https://open.spotify.com/track/{id}"
        )));
    }
    let left = rect.left();
    let note = ellipsized(
        ui,
        "Spotify · SongDNA",
        theme::regular(12.5),
        palette.secondary,
        (rect.width() - 150.0).max(0.0),
        1,
    );
    let at = Rect::from_min_size(
        pos2(left, rect.center().y - note.size().y / 2.0),
        vec2((rect.width() - 150.0).max(0.0), note.size().y),
    );
    ui.painter()
        .galley(crate::bidi::galley_pos(at, &note), note, palette.secondary);
}

/// The song the view is about over its cover's colour, with what is known
/// of its samples so far.
fn hero(app: &mut App, ui: &mut egui::Ui, view: &View, rect: Rect, cover: f32) {
    let palette = app.palette;
    let locale = app.locale;
    let connections = match &view.result {
        Loadable::Loaded(Found::Connections(connections)) => Some(connections),
        _ => None,
    };
    let art = match &view.query {
        Query::Song { cover, .. } => cover.clone(),
        Query::Recording(recording) => cover_url(view, recording),
    }
    .or_else(|| cover_url(view, &connections?.recording));
    if art.is_none()
        && let Some(connections) = connections
    {
        request_cover(app, view, &connections.recording);
    }

    let tint = if app.neutral_black() {
        palette.surface_active
    } else {
        app.tint_for(art.as_deref())
            .unwrap_or(palette.surface_active)
    };
    let strength = if palette.dark { 0.75 } else { 0.45 };
    let top = palette.overlay.lerp_to_gamma(tint, strength);
    let round = CornerRadius {
        nw: theme::RADIUS,
        ne: theme::RADIUS,
        sw: 0,
        se: 0,
    };
    let edge = f32::from(theme::RADIUS);
    let (cap, rest) = rect.split_top_bottom_at_y(rect.top() + edge);
    ui.painter().rect_filled(cap, round, top);
    super::widgets::paint_vertical_gradient(ui, rest, top, palette.overlay);

    let bar = Rect::from_min_size(rect.min, vec2(rect.width(), BAR)).shrink2(vec2(12.0, 4.0));
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(bar)
            .layout(Layout::right_to_left(Align::Center)),
    );
    bar_buttons(app, &mut child, view);

    let cover_rect = Rect::from_min_size(
        rect.min + vec2(PADDING, BAR + if cover < COVER { 0.0 } else { 4.0 }),
        Vec2::splat(cover),
    );
    super::widgets::paint_shadow(ui, &palette, cover_rect, 6.0);
    super::widgets::paint_cover(
        ui,
        &palette,
        art.as_deref(),
        cover_rect,
        6.0,
        Icon::Music,
        Some(app.backend.art()),
    );

    let left = cover_rect.right() + 20.0;
    let room = (rect.right() - PADDING - left).max(0.0);
    let title = ellipsized(
        ui,
        view.query.title(),
        theme::bold(if cover < COVER { 19.0 } else { 24.0 }),
        palette.text,
        room,
        if cover < COVER { 1 } else { 2 },
    );
    let year = connections.and_then(|c| c.recording.year.as_deref());
    let artist = ellipsized(
        ui,
        &joined([Some(view.query.artist()), year]),
        theme::regular(14.0),
        palette.text,
        room,
        1,
    );
    let pending = view.result.is_loading() || connections.is_some_and(|c| c.searching);
    let status = if pending {
        gettext(locale, "Looking up sample information…").into_owned()
    } else {
        connections
            .and_then(|c| summary(locale, c.samples_from.len(), c.sampled_by.len()))
            .unwrap_or_default()
    };
    let indent = if pending { 22.0 } else { 0.0 };
    let status = ellipsized(
        ui,
        &status,
        theme::semibold(13.0),
        palette.secondary,
        room - indent,
        1,
    );
    let words = title.size().y + 4.0 + artist.size().y + 8.0 + status.size().y;
    let top = cover_rect.center().y - words / 2.0;
    let id = ui.scope_id().with(("sample-heading", view.request));
    let title_rect = Rect::from_min_size(pos2(left, top), vec2(room, title.size().y));
    let artist_rect = Rect::from_min_size(
        pos2(left, title_rect.bottom() + 4.0),
        vec2(room, artist.size().y),
    );
    let track = title_link(ui, id, title_rect, title, palette.text, view.query.uri());
    let artist = artist_links(
        ui,
        id,
        artist_rect,
        view.query.artists(),
        view.query.artist(),
        (theme::regular(14.0), palette.text),
        year,
    );
    if let Some(action) = track.or(artist) {
        app.actions.push(Action::CloseDialog);
        app.actions.push(action);
    }
    let at = Rect::from_min_size(
        pos2(left + indent, artist_rect.bottom() + 8.0),
        vec2(room - indent, status.size().y),
    );
    let centre = at.center().y;
    ui.painter().galley(
        crate::bidi::galley_pos(at, &status),
        status,
        palette.secondary,
    );
    if pending {
        let at = Rect::from_center_size(pos2(left + 7.0, centre), Vec2::splat(14.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(at));
        theme::spinner(&mut child, 14.0, palette.accent);
    }
}

/// Close, and Back once another recording has been explored.
fn bar_buttons(app: &mut App, ui: &mut egui::Ui, view: &View) {
    let palette = app.palette;
    let locale = app.locale;
    let button = |ui: &mut egui::Ui, icon, label: &str| {
        theme::icon_button(ui, icon, 18.0, palette.secondary, palette.text, label).clicked()
    };
    if button(ui, Icon::X, &gettext(locale, "Close")) {
        app.actions.push(Action::CloseDialog);
    }
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        if view.history.is_empty() {
            ui.add_space(PADDING - 12.0);
        } else {
            if button(ui, Icon::ChevronLeft, &gettext(locale, "Back")) {
                app.actions.push(Action::SampleBack);
            }
            ui.add_space(4.0);
        }
        theme::text(
            ui,
            gettext(locale, "Sample connections"),
            theme::semibold(13.0),
            palette.secondary,
        );
    });
}

fn body(app: &mut App, ui: &mut egui::Ui, view: &View) {
    let palette = app.palette;
    let locale = app.locale;
    match &view.result {
        Loadable::NotLoaded | Loadable::Loading => {
            skeletons(ui, &palette, 4, CARD_MIN, 2, CARD_HEIGHT, 56.0, 6.0);
            ui.add_space(28.0);
            skeletons(
                ui,
                &palette,
                6,
                CREDIT_MIN,
                3,
                CREDIT_HEIGHT,
                PORTRAIT,
                22.0,
            );
        }
        Loadable::Failed(_) => unread(app, ui, view),
        Loadable::Loaded(Found::Missing) => {
            note(
                ui,
                &palette,
                &gettext(locale, "No samples are listed for this song yet."),
            );
        }
        Loadable::Loaded(Found::Connections(connections)) => {
            samples(app, ui, view, connections);
            if connections.incomplete
                && (connections.has_samples() || !connections.covers.is_empty())
            {
                unread(app, ui, view);
            }
            contributors(app, ui, view, &connections.contributors);
        }
    }
}

/// Says that the lookup, or part of it, failed, with a way to try again.
fn unread(app: &mut App, ui: &mut egui::Ui, view: &View) {
    let palette = app.palette;
    let locale = app.locale;
    note(
        ui,
        &palette,
        &gettext(locale, "Couldn't load sample information."),
    );
    ui.add_space(14.0);
    if theme::pill_button(ui, &palette, &gettext(locale, "Try again"), false).clicked() {
        app.actions
            .push(Action::SampleConnections(view.query.clone()));
    }
}

fn samples(app: &mut App, ui: &mut egui::Ui, view: &View, connections: &Connections) {
    let palette = app.palette;
    let locale = app.locale;
    if !connections.has_samples() && connections.covers.is_empty() {
        if connections.searching {
            skeletons(ui, &palette, 2, CARD_MIN, 2, CARD_HEIGHT, 56.0, 6.0);
        } else if connections.incomplete {
            // Not that there are none: nobody knows yet.
            unread(app, ui, view);
        } else {
            note(
                ui,
                &palette,
                &gettext(locale, "No samples are listed for this song yet."),
            );
        }
        ui.add_space(28.0);
        return;
    }
    let playing = app
        .now_playing()
        .map(|now| (now.uri, now.playing))
        .unwrap_or_default();
    for (heading, list) in [
        (gettext(locale, "Samples used"), &connections.samples_from),
        (gettext(locale, "Sampled by"), &connections.sampled_by),
        (gettext(locale, "Covers"), &connections.covers),
    ] {
        // A direction with nothing in it says nothing: the header counts both.
        if list.is_empty() {
            continue;
        }
        section(ui, &palette, &heading, list.len());
        grid(ui, list, CARD_MIN, 2, CARD_HEIGHT, |ui, rect, recording| {
            if !ui.is_rect_visible(rect) {
                if !app.metered()
                    && let Some(url) = cover_url(view, recording)
                {
                    app.backend.art().prefetch(ui.ctx(), &url);
                }
                return;
            }
            let id = ui.scope_id().with(("sample-card", &heading, &recording.id));
            card(app, ui, view, recording, id, rect, &playing);
        });
        ui.add_space(28.0);
    }
}

fn section(ui: &mut egui::Ui, palette: &Palette, heading: &str, count: usize) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        theme::text(ui, heading, theme::bold(16.0), palette.text);
        theme::text(
            ui,
            count.to_string(),
            theme::semibold(14.0),
            palette.secondary,
        );
    });
    ui.add_space(10.0);
}

/// How many cells of at least `least` points fit side by side, up to `most`.
fn columns(width: f32, least: f32, most: usize) -> usize {
    (((width + GAP) / (least + GAP)) as usize).clamp(1, most)
}

/// Equal cells in rows. Only the ones in view are drawn, so a song sampled
/// hundreds of times costs no more than one sampled ten times.
fn grid<T>(
    ui: &mut egui::Ui,
    items: &[T],
    least: f32,
    most: usize,
    height: f32,
    mut cell: impl FnMut(&mut egui::Ui, Rect, &T),
) {
    let width = ui.available_width();
    let columns = columns(width, least, most);
    let cell_width = (width - GAP * (columns - 1) as f32) / columns as f32;
    let rows = items.len().div_ceil(columns);
    let total = rows as f32 * (height + GAP) - GAP;
    let (rect, _) = ui.allocate_exact_size(vec2(width, total.max(0.0)), Sense::hover());
    for (index, item) in items.iter().enumerate() {
        let at = Rect::from_min_size(
            rect.min
                + vec2(
                    (index % columns) as f32 * (cell_width + GAP),
                    (index / columns) as f32 * (height + GAP),
                ),
            vec2(cell_width, height),
        );
        // Warm only the next two rows. Offscreen cells never receive input.
        if ui.is_rect_visible(at)
            || (at.top() >= ui.clip_rect().bottom()
                && at.top() < ui.clip_rect().bottom() + 2.0 * (height + GAP))
        {
            cell(ui, at, item);
        }
    }
}

/// Placeholders where the cards or tiles will be. They do not move.
#[allow(
    clippy::too_many_arguments,
    reason = "the grid's own measures and the picture's"
)]
fn skeletons(
    ui: &mut egui::Ui,
    palette: &Palette,
    count: usize,
    least: f32,
    most: usize,
    height: f32,
    picture: f32,
    radius: f32,
) {
    let fill = palette.surface_active;
    let cells = vec![(); count];
    grid(ui, &cells, least, most, height, |ui, rect, ()| {
        if !ui.is_rect_visible(rect) {
            return;
        }
        let inset = (height - picture) / 2.0;
        // Portraits line up with their heading; covers sit inside a card.
        let left = if radius < picture / 2.0 { inset } else { 0.0 };
        let at = Rect::from_min_size(rect.min + vec2(left, inset), Vec2::splat(picture));
        ui.painter().rect_filled(at, radius, fill);
        let left = at.right() + 12.0;
        let room = (rect.right() - left - 24.0).max(0.0);
        for (y, share) in [(-9.0, 0.7), (9.0, 0.45)] {
            let bar = Rect::from_min_size(
                pos2(left, rect.center().y + y - 5.0),
                vec2(room * share, 10.0),
            );
            ui.painter().rect_filled(bar, 4.0, fill);
        }
    });
}

/// Only the text is a link. The cover and spare room still explore the
/// recording's connections, and the play button stays independent.
fn title_link(
    ui: &mut egui::Ui,
    id: egui::Id,
    rect: Rect,
    title: std::sync::Arc<egui::Galley>,
    color: egui::Color32,
    uri: Option<&str>,
) -> Option<Action> {
    let pos = crate::bidi::galley_pos(rect, &title);
    let bounds = title.rect.translate(pos.to_vec2());
    let hit = ui.interact(bounds, id.with("title"), Sense::click());
    let name = &title.job.text;
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, ui.is_enabled(), name));
    if hit.gained_focus() {
        hit.scroll_to_me(None);
    }
    theme::focus_ring(ui, &hit);
    if hit.hovered() {
        ui.painter().hline(
            bounds.x_range(),
            bounds.bottom() - 1.0,
            Stroke::new(1.0, color),
        );
    }
    let hit = hit.on_hover_cursor(egui::CursorIcon::PointingHand);
    let action = hit.clicked().then(|| {
        uri.map_or_else(
            || Action::Search(name.clone()),
            |uri| Action::OpenLink(uri.into()),
        )
    });
    if title.elided {
        hit.on_hover_text(name);
    }
    ui.painter().galley(pos, title, color);
    action
}

fn artist_links(
    ui: &mut egui::Ui,
    id: egui::Id,
    rect: Rect,
    artists: &[ArtistLink],
    fallback: &str,
    (font, color): (egui::FontId, egui::Color32),
    year: Option<&str>,
) -> Option<Action> {
    let mut line = Line::new(ui, id.with("artists"), rect, 0.0);
    let mut action = None;
    let mut link = |line: &mut Line<'_>, name: &str, uri: Option<&str>| {
        let response = line.link(name, font.clone(), color);
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        if response.clicked() {
            action = Some(uri.map_or_else(
                || Action::Search(name.to_owned()),
                |uri| Action::OpenLink(uri.into()),
            ));
        }
    };
    if artists.is_empty() && !fallback.is_empty() {
        link(&mut line, fallback, None);
    }
    for (index, artist) in artists.iter().enumerate() {
        if index > 0 {
            if line.available_width() < font.size * 2.0 {
                break;
            }
            line.text(", ", font.clone(), color);
        }
        link(&mut line, &artist.name, artist.uri.as_deref());
    }
    if let Some(year) = year
        && line.available_width() > font.size * 4.0
    {
        line.text(&format!(" · {year}"), font, color);
    }
    action
}

/// Shared by the Now Playing preview and the full dialog. The caller
/// decides whether navigation also needs to dismiss a dialog.
pub(super) fn recording_links(
    ui: &mut egui::Ui,
    id: egui::Id,
    rect: Rect,
    palette: &Palette,
    recording: &Recording,
    detail: &str,
) -> Option<Action> {
    let title = ellipsized(
        ui,
        &recording.title,
        theme::semibold(14.0),
        palette.text,
        rect.width(),
        1,
    );
    let artist = !recording.artist.is_empty();
    let detail = (!detail.is_empty()).then(|| {
        ellipsized(
            ui,
            detail,
            theme::regular(12.0),
            palette.dim,
            rect.width(),
            1,
        )
    });
    let height = title.size().y
        + if artist { 18.0 } else { 0.0 }
        + detail.as_ref().map_or(0.0, |line| line.size().y + 1.0);
    let top = rect.center().y - height / 2.0;
    let title_rect =
        Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), title.size().y));
    let track = title_link(
        ui,
        id,
        title_rect,
        title,
        palette.text,
        recording.spotify.as_deref(),
    );
    let artist = if artist {
        artist_links(
            ui,
            id,
            Rect::from_min_size(title_rect.left_bottom() + Vec2::Y, vec2(rect.width(), 17.0)),
            &recording.artists,
            &recording.artist,
            (theme::regular(13.0), palette.secondary),
            None,
        )
    } else {
        None
    };
    if let Some(line) = detail {
        let at = rect.with_min_y(top + height - line.size().y);
        ui.painter()
            .galley(crate::bidi::galley_pos(at, &line), line, palette.dim);
    }
    track.or(artist)
}

/// A related recording and its separate play or search button.
fn card(
    app: &mut App,
    ui: &mut egui::Ui,
    view: &View,
    recording: &Recording,
    id: egui::Id,
    rect: Rect,
    playing: &(String, bool),
) {
    let palette = app.palette;
    let locale = app.locale;
    let response = ui.interact(rect, id, Sense::click());
    let explore = gettext(locale, "Explore samples");
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            ui.is_enabled(),
            format!("{explore}: {}, {}", recording.title, recording.artist),
        )
    });
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    let hovered = ui.rect_contains_pointer(rect) || response.has_focus();
    fill(ui, &palette, rect, hovered);

    let cover = Rect::from_min_size(rect.min + Vec2::splat(8.0), Vec2::splat(56.0));
    let url = cover_url(view, recording);
    if url.is_none() {
        request_cover(app, view, recording);
    }
    super::widgets::paint_cover(
        ui,
        &palette,
        url.as_deref(),
        cover,
        5.0,
        Icon::Music,
        Some(app.backend.art()),
    );

    let button = Rect::from_center_size(
        pos2(rect.right() - 26.0, rect.center().y),
        Vec2::splat(36.0),
    );
    let duration = recording.duration_ms.map(crate::util::format_duration_ms);
    let note = (!recording.disambiguation.is_empty()).then_some(&*recording.disambiguation);
    let link = recording_links(
        ui,
        id,
        Rect::from_min_max(
            pos2(cover.right() + 12.0, rect.top()),
            pos2(button.left() - 6.0, rect.bottom()),
        ),
        &palette,
        recording,
        &joined([recording.year.as_deref(), duration.as_deref(), note]),
    );
    if let Some(action) = link {
        app.actions.push(Action::CloseDialog);
        app.actions.push(action);
    }
    theme::focus_ring(ui, &response);

    let button_id = id.with("spotify");
    if let Some(uri) = &recording.spotify {
        let current = playing.0 == *uri;
        let (icon, label) = if current && playing.1 {
            (Icon::PauseFilled, gettext(locale, "Pause"))
        } else {
            (Icon::PlayFilled, gettext(locale, "Play"))
        };
        if theme::circle_button_in_cell(
            ui,
            button_id,
            button,
            icon,
            32.0,
            palette.accent,
            palette.accent_hover,
            palette.on_accent,
            &label,
        )
        .clicked()
        {
            app.actions.push(if current {
                Action::TogglePlay
            } else {
                Action::PlayUris {
                    uris: vec![uri.clone()],
                    index: 0,
                }
            });
        }
    } else if theme::icon_button_in_cell(
        ui,
        button_id,
        button,
        Icon::Search,
        17.0,
        palette.secondary,
        palette.text,
        false,
        &gettext(locale, "Find on Spotify"),
    )
    .clicked()
    {
        app.actions.push(Action::CloseDialog);
        app.actions.push(Action::Search(recording.spotify_query()));
    }

    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let clicked = response.clicked();
    let picture = recording.cover.as_ref().or_else(|| {
        view.pictures
            .get(&Target::Recording(recording.id.clone()))
            .and_then(Option::as_ref)
    });
    response.on_hover_ui(|ui| {
        ui.set_max_width(320.0);
        let song = joined([Some(&*recording.title), Some(&*recording.artist)]);
        label(ui, &song, theme::semibold(13.0), palette.text);
        if let Some(detail) = note {
            label(ui, detail, theme::regular(12.5), palette.secondary);
        }
        label(ui, &explore, theme::regular(12.5), palette.secondary);
        credit_line(ui, &palette, picture);
    });
    if clicked {
        app.actions.push(Action::SampleConnections(Query::Recording(
            recording.clone(),
        )));
    }
}

fn contributors(app: &mut App, ui: &mut egui::Ui, view: &View, credits: &[Contributor]) {
    let palette = app.palette;
    let locale = app.locale;
    if credits.is_empty() {
        note(
            ui,
            &palette,
            &gettext(locale, "No contributor information found."),
        );
        return;
    }
    section(ui, &palette, &gettext(locale, "Credits"), credits.len());
    grid(
        ui,
        credits,
        CREDIT_MIN,
        3,
        CREDIT_HEIGHT,
        |ui, rect, credit| {
            let visible = ui.is_rect_visible(rect);
            if let Some(id) = credit.id.strip_prefix("spotify:artist:")
                && (visible || !app.metered())
            {
                let target = Target::Artist(credit.id.clone());
                if let Some(url) = view
                    .pictures
                    .get(&target)
                    .and_then(Option::as_ref)
                    .map(|p| p.url.as_str())
                    .or_else(|| {
                        app.info_artist(id)
                            .and_then(|a| crate::api::models::pick_image(&a.images, 160))
                    })
                {
                    if !visible {
                        app.backend.art().prefetch(ui.ctx(), url);
                    }
                } else if !view.pictures.contains_key(&target) {
                    app.actions.push(Action::SamplePicture {
                        request: view.request,
                        target,
                    });
                }
            }
            if visible {
                tile(app, ui, view, credit, rect);
            }
        },
    );
}

/// A contributor: their photo, name and roles. It opens their Spotify page.
fn tile(app: &mut App, ui: &mut egui::Ui, view: &View, credit: &Contributor, rect: Rect) {
    let palette = app.palette;
    let locale = app.locale;
    let id = ui.scope_id().with(("sample-credit", &credit.id));
    // The portrait lines up with the heading, and the highlight reaches past it.
    let inset = (CREDIT_HEIGHT - PORTRAIT) / 2.0;
    let portrait = Rect::from_min_size(rect.min + vec2(0.0, inset), Vec2::splat(PORTRAIT));
    let rect = Rect::from_min_max(rect.min - vec2(inset, 0.0), rect.max);
    let response = ui.interact(rect, id, Sense::click());
    let roles = credit
        .roles
        .iter()
        .map(|role| role_name(locale, role))
        .collect::<Vec<_>>()
        .join(" · ");
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Link,
            ui.is_enabled(),
            format!("{}, {roles}", credit.name),
        )
    });
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if ui.rect_contains_pointer(rect) || response.has_focus() {
        fill(ui, &palette, rect, true);
    }
    let target = Target::Artist(credit.id.clone());
    let picture = view.pictures.get(&target).and_then(Option::as_ref);
    if !credit.id.starts_with("spotify:")
        && !credit.id.starts_with("credit:")
        && !view.pictures.contains_key(&target)
    {
        app.actions.push(Action::SamplePicture {
            request: view.request,
            target,
        });
    }
    super::widgets::paint_cover(
        ui,
        &palette,
        picture.map(|picture| picture.url.as_str()).or_else(|| {
            let artist = app.info_artist(credit.id.strip_prefix("spotify:artist:")?)?;
            crate::api::models::pick_image(&artist.images, 160)
        }),
        portrait,
        PORTRAIT / 2.0,
        Icon::User,
        Some(app.backend.art()),
    );
    let opening = view.opening.as_deref() == Some(credit.id.as_str());
    if opening {
        ui.painter().circle_filled(
            portrait.center(),
            PORTRAIT / 2.0,
            egui::Color32::from_black_alpha(140),
        );
        let at = Rect::from_center_size(portrait.center(), Vec2::splat(18.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(at));
        theme::spinner(&mut child, 18.0, egui::Color32::WHITE);
    }
    words(
        ui,
        Rect::from_min_max(
            pos2(portrait.right() + 12.0, rect.top()),
            pos2(rect.right() - 8.0, rect.bottom()),
        ),
        [
            (&credit.name, theme::semibold(14.0), palette.text),
            (&roles, theme::regular(12.5), palette.secondary),
        ],
    );
    theme::focus_ring(ui, &response);
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() {
        if credit.id.starts_with("spotify:artist:") {
            app.actions.push(Action::CloseDialog);
            app.actions.push(Action::OpenLink(credit.id.clone()));
        } else if credit.id.starts_with("credit:") {
            app.actions.push(Action::CloseDialog);
            app.actions.push(Action::Search(credit.name.clone()));
        } else {
            app.actions.push(Action::SampleArtist(credit.id.clone()));
        }
    }
    // The tile cuts long names and roles short; the tooltip has them whole,
    // and credits the photo.
    response.on_hover_ui(|ui| {
        ui.set_max_width(320.0);
        theme::text(ui, &credit.name, theme::semibold(13.0), palette.text);
        label(ui, &roles, theme::regular(12.5), palette.secondary);
        credit_line(ui, &palette, picture);
    });
}

pub(super) fn role_name(locale: Locale, role: &str) -> std::borrow::Cow<'static, str> {
    match role {
        "main artist" => gettext(locale, "Main artist"),
        "producer" => gettext(locale, "Producer"),
        "engineer" => gettext(locale, "Engineer"),
        "mix" => gettext(locale, "Mixing"),
        "composer" => gettext(locale, "Composer"),
        "lyricist" => gettext(locale, "Lyricist"),
        "writer" => gettext(locale, "Writer"),
        "instrument" => gettext(locale, "Instrumentalist"),
        "vocal" => gettext(locale, "Vocals"),
        other => {
            let mut letters = other.chars();
            letters
                .next()
                .map(|first| first.to_uppercase().chain(letters).collect::<String>())
                .unwrap_or_default()
                .into()
        }
    }
}

fn fill(ui: &egui::Ui, palette: &Palette, rect: Rect, hovered: bool) {
    ui.painter().rect(
        rect,
        theme::RADIUS,
        if hovered {
            palette.surface_hover
        } else {
            palette.surface
        },
        Stroke::new(1.0, palette.outline),
        egui::StrokeKind::Inside,
    );
}

/// Lines of text, each cut to the width, centred in `rect`'s height. Empty
/// ones take no room.
fn words<const N: usize>(
    ui: &egui::Ui,
    rect: Rect,
    lines: [(&str, egui::FontId, egui::Color32); N],
) {
    const LEADING: f32 = 1.0;
    let lines: Vec<_> = lines
        .into_iter()
        .filter(|(text, ..)| !text.is_empty())
        .map(|(text, font, color)| (ellipsized(ui, text, font, color, rect.width(), 1), color))
        .collect();
    let height: f32 = lines.iter().map(|(line, _)| line.size().y + LEADING).sum();
    let mut top = rect.center().y - (height - LEADING) / 2.0;
    for (line, color) in lines {
        let at = Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), line.size().y));
        top = at.bottom() + LEADING;
        ui.painter()
            .galley(crate::bidi::galley_pos(at, &line), line, color);
    }
}

fn joined<const N: usize>(parts: [Option<&str>; N]) -> String {
    parts
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// "Uses 2 samples · Sampled by 4 songs", or nothing without either.
fn summary(locale: Locale, used: usize, by: usize) -> Option<String> {
    let used_text = ngettext(
        locale,
        // Translators: How many recordings a song samples. {count} is a number.
        "Uses {count} sample",
        "Uses {count} samples",
        count(used),
    )
    .replace("{count}", &used.to_string());
    let by_text = ngettext(
        locale,
        // Translators: How many songs sample this one. {count} is a number.
        "Sampled by {count} song",
        "Sampled by {count} songs",
        count(by),
    )
    .replace("{count}", &by.to_string());
    let text = joined([
        (used > 0).then_some(used_text.as_str()),
        (by > 0).then_some(by_text.as_str()),
    ]);
    (!text.is_empty()).then_some(text)
}

fn count(number: usize) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

fn cover_url(view: &View, recording: &Recording) -> Option<String> {
    recording
        .cover
        .as_ref()
        .or_else(|| {
            view.pictures
                .get(&Target::Recording(recording.id.clone()))?
                .as_ref()
        })
        .map(|picture| picture.url.clone())
}

/// Asks for a cover the bulk lookup did not have, once per view and only for
/// a card in view. Like any request, it is applied after drawing.
fn request_cover(app: &mut App, view: &View, recording: &Recording) {
    let Loadable::Loaded(Found::Connections(connections)) = &view.result else {
        return;
    };
    let target = Target::Recording(recording.id.clone());
    if connections.detailed && !view.pictures.contains_key(&target) {
        app.actions.push(Action::SamplePicture {
            request: view.request,
            target,
        });
    }
}

fn credit_line(ui: &mut egui::Ui, palette: &Palette, picture: Option<&Picture>) {
    if let Some(picture) = picture {
        label(ui, &picture.credit, theme::regular(12.0), palette.secondary);
    }
}

/// Wrapped text laid out in reading order; see [`crate::bidi::layout`].
fn label(ui: &mut egui::Ui, text: &str, font: egui::FontId, color: egui::Color32) {
    let galley = ellipsized(ui, text, font, color, ui.available_width(), usize::MAX);
    ui.add(egui::Label::new(galley).selectable(false));
}

fn note(ui: &mut egui::Ui, palette: &Palette, text: &str) {
    label(ui, text, theme::regular(14.0), palette.secondary);
}
