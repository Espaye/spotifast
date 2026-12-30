//! The now-playing bar along the bottom of the window.

use egui::emath::GuiRounding as _;
use egui::{Align, Color32, Frame, Layout, Margin, Rect, Sense, UiBuilder, Vec2, pos2, vec2};

use crate::app::{App, NowPlaying};
use crate::i18n::gettext;
use crate::model::{Action, DragTrack, Page, RowContext, SongTab};
use crate::player::RepeatMode;
use crate::theme::{self, Icon};
use crate::util;

use super::widgets::{SliderEvent, ThinSliderKind, thin_slider, thin_slider_at};

/// How much of the playing art's tint the bar's fill carries.
const TINT_STRENGTH: f32 = 0.12;
/// How long the bar takes to cross over to a new song's tint.
const TINT_FADE_SECONDS: f32 = 0.45;
const TINT_SESSION_ID: &str = "player-bar-tint-session";
/// The playlist checklist a liked song's heart opens.
const LIKED_POPUP_ID: &str = "player-bar-liked-playlists";
/// How strongly the visualizer shows through behind the controls: the
/// spectrum's bars fade from their foot to their top, with a glow around
/// them, a brighter cap above, and a pulse along the foot with the bass.
const SPECTRUM_ALPHA: (f32, f32) = (0.28, 0.08);
const GLOW_ALPHA: f32 = 0.12;
const PEAK_ALPHA: f32 = 0.7;
const PULSE_ALPHA: f32 = 0.35;
/// The peak cap's thickness, and its gap above the band.
const PEAK_HEIGHT: f32 = 2.0;
const PEAK_GAP: f32 = 2.0;
/// The waveform's line, as layers from the widest glow to the core, the
/// shading under it, and its mirrored echo.
const WAVE_LAYERS: [(f32, f32); 3] = [(9.0, 0.06), (4.0, 0.16), (1.6, 0.85)];
const WAVE_FILL_ALPHA: f32 = 0.14;
const WAVE_ECHO_ALPHA: f32 = 0.18;
/// How much more strongly the visualizer paints over a light bar.
const LIGHT_STRENGTH: f32 = 1.5;
/// The gap between spectrum bars.
const SPECTRUM_GAP: f32 = 2.0;

/// Forget this bar's animation session while the sign-in screen is shown.
pub(crate) fn end_tint_session(ctx: &egui::Context) {
    ctx.data_mut(|data| data.remove::<u64>(egui::Id::unique(TINT_SESSION_ID)));
}

/// The bar's side margins, inside its fill.
const SIDE_MARGIN: i8 = 16;

// Windows has to change the native frame in one step. Ease the player
// through the space formerly occupied by the taskbar, in both directions.
#[derive(Clone, Copy)]
struct FullscreenSlide {
    before: Vec2,
    leaving: bool,
    started: Option<f64>,
}

fn slide_id() -> egui::Id {
    egui::Id::unique("app-fullscreen-slide")
}

pub(crate) fn toggle_fullscreen(ctx: &egui::Context, full: bool) {
    let id = slide_id();
    if cfg!(windows) && !crate::motion::reduced(ctx) {
        if !full && ctx.input(|i| i.viewport().maximized == Some(true)) {
            let before = ctx.content_rect().size();
            ctx.data_mut(|d| {
                d.insert_temp(
                    id,
                    FullscreenSlide {
                        before,
                        leaving: false,
                        started: None,
                    },
                )
            });
        } else if full && let Some(mut slide) = ctx.data(|d| d.get_temp::<FullscreenSlide>(id)) {
            let delta = ctx.content_rect().size() - slide.before;
            if delta.x.abs() < 4.0 && (2.0..=96.0).contains(&delta.y) {
                slide.leaving = true;
                slide.started = None;
                ctx.data_mut(|d| d.insert_temp(id, slide));
                ctx.request_repaint();
                return;
            }
        }
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
}

fn taskbar_gap(ctx: &egui::Context) -> i8 {
    let id = slide_id();
    let Some(mut slide) = ctx.data(|d| d.get_temp::<FullscreenSlide>(id)) else {
        return 0;
    };
    if !ctx.input(|i| i.viewport().fullscreen == Some(true)) {
        if slide.started.is_some() {
            ctx.data_mut(|d| d.remove::<FullscreenSlide>(id));
        }
        return 0;
    }
    let now = ctx.input(|i| i.time);
    let delta = ctx.content_rect().size() - slide.before;
    if slide.started.is_none() {
        if delta.y < 2.0 && !slide.leaving {
            return 0;
        }
        slide.started = Some(now);
        ctx.data_mut(|d| d.insert_temp(id, slide));
    }
    let t = ((now - slide.started.unwrap_or(now)) / 0.22).clamp(0.0, 1.0) as f32;
    if t < 1.0 {
        ctx.request_repaint();
    } else if slide.leaving {
        ctx.data_mut(|d| d.remove::<FullscreenSlide>(id));
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
    }
    if delta.x.abs() >= 4.0 || !(2.0..=96.0).contains(&delta.y) {
        return 0;
    }
    let eased = t * t * (3.0 - 2.0 * t);
    (delta.y * if slide.leaving { eased } else { 1.0 - eased }).round() as i8
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let bottom = taskbar_gap(ui.ctx());
    let palette = app.palette;
    let fill = eased_fill(ui.ctx(), palette.panel, app.now_playing_tint());
    egui::Panel::bottom("player-bar")
        .exact_size(theme::PLAYER_BAR_HEIGHT + f32::from(bottom))
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().fill(fill).inner_margin(Margin {
            bottom,
            ..Margin::symmetric(SIDE_MARGIN, 0)
        }))
        .show(ui, |ui| contents(app, ui));
}

/// The bar over the bottom of full screen lyrics, lowered by `hidden` of
/// its height (0 shows it whole, 1 puts it just below the window). It
/// takes no room from the view under it, so the lyrics never move while
/// it comes and goes. Drawn after the view, it is on top of it.
pub fn overlay(app: &mut App, ui: &mut egui::Ui, hidden: f32) {
    let viewport = ui.ctx().viewport_rect();
    if hidden >= 1.0 {
        return;
    }
    let height = theme::PLAYER_BAR_HEIGHT;
    let top = viewport.bottom() - height * (1.0 - hidden.clamp(0.0, 1.0));
    let outer = Rect::from_min_size(pos2(viewport.left(), top), vec2(viewport.width(), height));
    let fill = eased_fill(ui.ctx(), app.palette.panel, app.now_playing_tint());
    let mut bar = ui.new_child(
        UiBuilder::new()
            .id_salt("player-bar-overlay")
            .max_rect(outer.shrink2(vec2(f32::from(SIDE_MARGIN), 0.0))),
    );
    bar.set_clip_rect(outer.intersect(viewport));
    bar.painter().rect_filled(outer, 0.0, fill);
    contents(app, &mut bar);
}

/// Everything in the bar, laid out across `ui`'s rect.
fn contents(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let rect = ui.max_rect();
    let now = app.now_playing();
    // The whole bar, margins included, behind everything else.
    let behind = rect.expand2(vec2(16.0, 0.0));
    if visualizer(app, ui, behind, now.as_ref()) {
        theme::visualiser_frame(ui.ctx(), app.visualiser_fps());
    }
    // Its empty space is the visualizer's control, as Winamp's
    // visualizer was: a click moves to the next mode. The controls
    // drawn after it take their own clicks.
    let empty = (app.settings.player_bar_vis_click && app.visualizers_available()).then(|| {
        ui.interact(
            behind,
            ui.scope_id().with("player-bar-visualizer"),
            Sense::click(),
        )
    });
    if empty.as_ref().is_some_and(egui::Response::clicked) {
        app.actions.push(Action::CyclePlayerBarVis);
    }
    ui.painter().hline(
        rect.x_range(),
        rect.top() + 0.5,
        egui::Stroke::new(1.0, palette.outline),
    );
    let width = rect.width();
    let side = (width * 0.3).clamp(200.0, 420.0);
    let cy = rect.center().y;
    let left = Rect::from_min_max(rect.min, pos2(rect.left() + side, rect.bottom()));
    let center = Rect::from_min_max(
        pos2(rect.left() + side, rect.top()),
        pos2(rect.right() - side, rect.bottom()),
    );

    // egui's cross-axis centring is unreliable across nested layouts of
    // mixed heights, so each region is placed in an explicit band that
    // is sized to its content and centred on the bar's midline.
    now_playing_block(app, ui, left, now.as_ref());

    transport(app, ui, now.as_ref(), center);

    let right_band = Rect::from_min_size(pos2(rect.right() - side, cy - 15.0), vec2(side, 30.0));
    let mut right_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(right_band)
            .layout(Layout::right_to_left(Align::Center)),
    );
    let transport_right = center.center().x + transport_width(app.dj_playing()) / 2.0;
    extras(app, &mut right_ui, now.as_ref(), transport_right);
    // An open tooltip stays while the pointer is inside its widget's
    // rect, and this one spans the bar: offer it only while the empty
    // space itself is hovered, not the controls over it, and only
    // while a visualiser is showing. A click still turns it on.
    // Music on a speaker or another device never reaches it, so it
    // says so rather than offering a change that shows nothing.
    let showing = app.settings.player_bar_vis != crate::settings::PlayerBarVis::Off;
    if let Some(empty) = empty
        && showing
        && empty.hovered()
    {
        let elsewhere = now.as_ref().is_some_and(|now| !now.local)
            && !(app.soloist_audio && app.targets_own_soloist());
        empty.on_hover_text_at_pointer(if elsewhere {
            gettext(
                app.locale,
                "The visualiser shows only music playing on this computer",
            )
        } else {
            gettext(app.locale, "Click to change the visualiser")
        });
    }
}

/// Draws the chosen spectrum or waveform of the song playing on this
/// computer across `rect`, in colours drawn from the cover. It reads the
/// same post-equalizer, pre-volume sound as the mini player's visualizer,
/// so the volume never moves it. Returns whether it is still moving.
fn visualizer(app: &mut App, ui: &egui::Ui, rect: Rect, now: Option<&NowPlaying>) -> bool {
    use crate::settings::PlayerBarVis;
    use crate::vis;
    let mode = app.settings.player_bar_vis;
    let sounding = app.visualizer_sounding(now);
    let dark = ui.visuals().dark_mode;
    let colours = vis_colours(app.now_playing_palette(), app.palette.accent, dark);
    // Over a light bar the same colour paints more strongly, or white
    // would wash it out.
    let strength = if dark { 1.0 } else { LIGHT_STRENGTH };
    let painter = ui.painter().with_clip_rect(rect);
    match mode {
        PlayerBarVis::Off => false,
        PlayerBarVis::Spectrum => {
            if !sounding && app.player_bar_analyser.settled() {
                return false;
            }
            let samples = if sounding {
                app.winamp
                    .tap
                    .window(vis::WIDE_SAMPLES, app.visualizer_lag())
            } else {
                Vec::new()
            };
            let levels = app
                .player_bar_analyser
                .step(&samples, std::time::Instant::now());
            let peaks = app.player_bar_analyser.peaks();
            spectrum(&painter, rect, &levels, &peaks, &colours, strength);
            sounding || !app.player_bar_analyser.settled()
        }
        PlayerBarVis::Waveform => {
            if !sounding {
                return false;
            }
            // Winamp's scope with a column every eight points or so.
            let count = (rect.width() / 8.0).clamp(75.0, 320.0) as usize;
            let samples = app
                .winamp
                .tap
                .window(count * vis::SCOPE_STEP, app.visualizer_lag());
            waveform(
                &painter,
                rect,
                &vis::scope_line(&samples, count),
                &colours,
                strength,
            );
            true
        }
    }
}

/// The visualizer's colours, swept across from the bass to the treble. With
/// colour from album art they are the cover's own: its hues in the cover's
/// order, then its grey, drawn as a plain grey even when it is a near-black
/// with a cast, so the bass and its pulse carry a hue whenever the cover has
/// one. Otherwise they are the theme's accent for the bass, and the same
/// turned a sixth of the way round the colour wheel for the treble. Each hue
/// is made vivid, then all are kept to a band of
/// brightness, so the words the bars pass behind always stand out: no lighter
/// than [`DARK_CEILING`] under the dark theme's white text, no darker than
/// [`LIGHT_FLOOR`] under the light theme's dark text.
fn vis_colours(art: Option<&[[u8; 3]]>, accent: Color32, dark: bool) -> Vec<Color32> {
    use crate::images::has_hue;
    use egui::ecolor::Hsva;
    let keep = |mut colour: Hsva, vivid: bool| {
        colour.s = if vivid { colour.s.max(0.55) } else { 0.0 };
        colour.v = 1.0;
        colour.a = 1.0;
        within_brightness(Color32::from(colour), dark)
    };
    if let Some(art) = art.filter(|art| !art.is_empty()) {
        let colours = |vivid: bool| {
            art.iter()
                .filter(move |&&rgb| has_hue(rgb) == vivid)
                .map(move |&rgb| keep(Hsva::from_srgb(rgb), vivid))
        };
        return colours(true).chain(colours(false)).collect();
    }
    let low = Hsva::from(accent);
    let mut high = low;
    high.h = (high.h + 1.0 / 6.0).fract();
    vec![keep(low, true), keep(high, true)]
}

/// The colour `at` the given fraction of the way along `colours`, from the
/// first at 0 to the last at 1.
fn swept(colours: &[Color32], at: f32) -> Color32 {
    let Some(last) = colours.len().checked_sub(1) else {
        return Color32::TRANSPARENT;
    };
    if last == 0 {
        return colours[0];
    }
    let place = at.clamp(0.0, 1.0) * last as f32;
    let index = (place as usize).min(last - 1);
    colours[index].lerp_to_gamma(colours[index + 1], place - index as f32)
}

/// The most luminance a visualizer colour has under the dark theme, and the
/// band it is kept in under the light theme, as relative luminance from 0
/// to 1. On white the colour must be dark enough to show at all yet light
/// enough that dark words stay clear over it.
const DARK_CEILING: f32 = 0.35;
const LIGHT_FLOOR: f32 = 0.2;
const LIGHT_CEILING: f32 = 0.4;

/// `colour` with its hue kept and its brightness moved into the band the
/// theme's text reads against: darkened towards black when too light,
/// lightened towards white when too dark.
fn within_brightness(colour: Color32, dark: bool) -> Color32 {
    let linear = egui::Rgba::from(colour);
    let luminance = 0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b();
    let ceiling = if dark { DARK_CEILING } else { LIGHT_CEILING };
    let adjusted = if luminance > ceiling {
        linear * (ceiling / luminance)
    } else if !dark && luminance < LIGHT_FLOOR {
        let toward_white = (LIGHT_FLOOR - luminance) / (1.0 - luminance).max(f32::EPSILON);
        egui::Rgba::from_rgb(
            linear.r() + (1.0 - linear.r()) * toward_white,
            linear.g() + (1.0 - linear.g()) * toward_white,
            linear.b() + (1.0 - linear.b()) * toward_white,
        )
    } else {
        linear
    };
    Color32::from(egui::Rgba::from_rgb(
        adjusted.r(),
        adjusted.g(),
        adjusted.b(),
    ))
}

/// Adds a rectangle shaded from `top` to `bottom`.
fn shaded(mesh: &mut egui::Mesh, rect: Rect, top: Color32, bottom: Color32) {
    let base = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(base, base + 1, base + 2);
    mesh.add_triangle(base, base + 2, base + 3);
}

/// Bars rising from the foot of the player bar, swept across the
/// visualizer's colours from the bass to the treble, with a soft glow, a
/// peak cap hanging above each, and the whole foot of the bar breathing with
/// the bass.
fn spectrum(
    painter: &egui::Painter,
    rect: Rect,
    levels: &[f32],
    peaks: &[f32],
    colours: &[Color32],
    strength: f32,
) {
    let bands = levels.len() as f32;
    let width = (rect.width() - SPECTRUM_GAP * (bands - 1.0)) / bands;
    // A full band reaches the top, with room above for its cap.
    let reach = rect.height() - PEAK_GAP - PEAK_HEIGHT - 1.0;
    let mut mesh = egui::Mesh::default();

    // The bass pulse: a glow along the foot, as strong as the low bands.
    let bass = levels.iter().take(levels.len() / 8).copied().sum::<f32>()
        / (levels.len() / 8).max(1) as f32;
    let pulse = Rect::from_min_max(pos2(rect.left(), rect.center().y), rect.right_bottom());
    shaded(
        &mut mesh,
        pulse,
        Color32::TRANSPARENT,
        swept(colours, 0.0).gamma_multiply(PULSE_ALPHA * strength * bass * bass),
    );

    for (index, (level, peak)) in levels.iter().zip(peaks).enumerate() {
        let left = rect.left() + index as f32 * (width + SPECTRUM_GAP);
        let colour = swept(colours, index as f32 / (bands - 1.0));
        let height = level * reach;
        if height >= 1.0 {
            let bar = Rect::from_min_max(
                pos2(left, rect.bottom() - height),
                pos2(left + width, rect.bottom()),
            );
            // The glow: the bar again, wider and fainter.
            shaded(
                &mut mesh,
                bar.expand2(vec2(SPECTRUM_GAP, 3.0)),
                colour.gamma_multiply(GLOW_ALPHA * strength * 0.3),
                colour.gamma_multiply(GLOW_ALPHA * strength),
            );
            let (foot, top) = (SPECTRUM_ALPHA.0 * strength, SPECTRUM_ALPHA.1 * strength);
            shaded(
                &mut mesh,
                bar,
                colour.gamma_multiply(foot + (top - foot) * level),
                colour.gamma_multiply(foot),
            );
        }
        let cap = peak * reach;
        if cap >= 2.0 {
            let y = rect.bottom() - cap - PEAK_GAP;
            shaded(
                &mut mesh,
                Rect::from_min_max(pos2(left, y - PEAK_HEIGHT), pos2(left + width, y)),
                colour.gamma_multiply(PEAK_ALPHA),
                colour.gamma_multiply(PEAK_ALPHA),
            );
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// The wave as a neon line in layers of glow, swept across the visualizer's
/// colours from the bass to the treble, over a faint shading down to the
/// midline and a dim mirrored echo.
fn waveform(
    painter: &egui::Painter,
    rect: Rect,
    trace: &[f32],
    colours: &[Color32],
    strength: f32,
) {
    if trace.len() < 2 {
        return;
    }
    let reach = rect.height() * 0.46;
    let step = rect.width() / (trace.len() - 1) as f32;
    let midline = rect.center().y;
    let point =
        |index: usize, value: f32| pos2(rect.left() + index as f32 * step, midline - value * reach);
    let colour_at = |index: usize| swept(colours, index as f32 / (trace.len() - 1) as f32);

    // The shading between the wave and the midline.
    let mut mesh = egui::Mesh::default();
    for index in 0..trace.len() - 1 {
        let colour = colour_at(index).gamma_multiply(WAVE_FILL_ALPHA * strength);
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(point(index, trace[index]), colour);
        mesh.colored_vertex(point(index + 1, trace[index + 1]), colour);
        mesh.colored_vertex(pos2(point(index + 1, 0.0).x, midline), Color32::TRANSPARENT);
        mesh.colored_vertex(pos2(point(index, 0.0).x, midline), Color32::TRANSPARENT);
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    painter.add(egui::Shape::mesh(mesh));

    // Short runs of line, so the colour can sweep along the wave.
    let run = 8;
    let stroke = |mirror: f32, width: f32, alpha: f32| {
        let mut start = 0;
        while start < trace.len() - 1 {
            let end = (start + run).min(trace.len() - 1);
            let points = (start..=end)
                .map(|index| point(index, trace[index] * mirror))
                .collect();
            let colour = colour_at((start + end) / 2).gamma_multiply(alpha);
            painter.add(egui::Shape::line(points, egui::Stroke::new(width, colour)));
            start = end;
        }
    };
    stroke(-0.6, 1.0, WAVE_ECHO_ALPHA);
    for (width, alpha) in WAVE_LAYERS {
        stroke(1.0, width, alpha);
    }
}

/// Ease the final fill's RGB. Untinted custom panels keep their alpha while
/// the colour returns to the panel colour.
fn eased_fill(ctx: &egui::Context, panel: Color32, tint: Option<Color32>) -> Color32 {
    let target = tint.map_or(panel, |tint| super::blend(panel, tint, TINT_STRENGTH));
    // Color32 stores premultiplied RGB, so interpolate unmultiplied channels.
    let [r, g, b, _] = target.to_srgba_unmultiplied();
    // A new pass after sign-out gets new ids without clearing other animations.
    let pass = ctx.cumulative_pass_nr();
    let session = ctx.data_mut(|data| {
        *data.get_temp_mut_or_insert_with(egui::Id::unique(TINT_SESSION_ID), || pass)
    });
    let channel = |axis: &'static str, value: u8| {
        ctx.animate_value_with_time(
            egui::Id::unique(("player-bar-tint", session, axis)),
            f32::from(value),
            crate::motion::seconds(ctx, TINT_FADE_SECONDS),
        )
        .round() as u8
    };
    let eased = [channel("r", r), channel("g", g), channel("b", b)];
    if eased == [r, g, b] {
        target
    } else {
        Color32::from_rgba_unmultiplied(eased[0], eased[1], eased[2], target.a())
    }
}

fn now_playing_block(app: &mut App, ui: &mut egui::Ui, region: Rect, now: Option<&NowPlaying>) {
    let palette = app.palette;
    let cy = region.center().y;
    let cover_rect = Rect::from_min_size(pos2(region.left() + 4.0, cy - 28.0), Vec2::splat(56.0));

    let Some(now) = now else {
        super::widgets::paint_cover(ui, &palette, None, cover_rect, 6.0, Icon::Music, None);
        let text_left = cover_rect.right() + 12.0;
        let text_rect = Rect::from_min_size(
            pos2(text_left, cy - 17.0),
            vec2((region.right() - text_left - 8.0).max(40.0), 34.0),
        );
        let mut text_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(text_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        text_ui.spacing_mut().item_spacing.y = 2.0;
        theme::text(
            &mut text_ui,
            gettext(app.locale, "Nothing playing"),
            theme::medium(14.0),
            palette.secondary,
        );
        theme::text(
            &mut text_ui,
            gettext(app.locale, "Pick a song, album, or playlist"),
            theme::regular(12.0),
            palette.dim,
        );
        return;
    };

    super::widgets::playing_cover(
        ui,
        &palette,
        app.backend.art(),
        "player-bar",
        app.small_art(now, cover_rect.width()),
        cover_rect,
        6.0,
    );
    let song = app.now_playing_item();
    let drag_sense = if song.is_some() {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let cover_response = ui
        .interact(
            cover_rect,
            egui::Id::unique("now-playing-cover"),
            drag_sense,
        )
        .on_hover_cursor(if song.is_some() {
            egui::CursorIcon::Grab
        } else {
            egui::CursorIcon::Default
        });
    // Hovering the cover offers to dock the art large at the sidebar's
    // bottom, the way Spotify expands it. (#92)
    let art_available = now.art_url.is_some() || now.art_small.is_some();
    let expand_rect = Rect::from_center_size(
        pos2(cover_rect.right() - 10.0, cover_rect.top() + 10.0),
        Vec2::splat(18.0),
    );
    // The strip is too narrow to dock it in.
    let offer_expand = art_available
        && !app.settings.art_expanded
        && app.settings.sidebar_visible
        && !super::sidebar_is_strip(app.settings.sidebar_width);
    let over_expand = offer_expand && ui.rect_contains_pointer(expand_rect);
    cover_response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            ui.is_enabled(),
            gettext(app.locale, "Now playing").as_ref(),
        )
    });
    if cover_response.clicked() && !over_expand {
        app.actions.push(Action::ToggleInfoPanel);
    }
    if offer_expand && (cover_response.hovered() || over_expand) {
        let expand = ui.interact(
            expand_rect,
            egui::Id::unique("now-playing-art-expand"),
            Sense::click(),
        );
        ui.painter()
            .circle_filled(expand_rect.center(), 9.0, palette.panel.gamma_multiply(0.9));
        Icon::ChevronUp.image(palette.text, 12.0).paint_at(
            ui,
            Rect::from_center_size(expand_rect.center(), Vec2::splat(12.0)),
        );
        if expand.clicked() {
            app.settings.art_expanded = true;
            app.actions.push(Action::SettingsChanged);
        }
    }
    let heart_width = if now.is_episode { 0.0 } else { 42.0 };
    let text_left = cover_rect.right() + 12.0;
    let text_width = (region.right() - text_left - heart_width).max(40.0);
    // What Soloist reports for the song, on a line of its own under the
    // artist, as Spotify's Lossless is. Without it the two lines stay centred.
    let format = app.soloist_stream(&now.uri).map(|stream| {
        let colour = if stream.lossless() {
            palette.accent
        } else {
            palette.secondary
        };
        let detail = stream_detail(app.locale, stream, app.settings.soloist_normalize);
        (stream.label(), colour, detail)
    });
    let format_font = theme::medium(12.0);
    let displayed_text_width: f32 = {
        let title =
            ui.painter()
                .layout_no_wrap(now.title.clone(), theme::medium(14.0), palette.text);
        let subtitle = ui.painter().layout_no_wrap(
            now.subtitle.clone(),
            theme::regular(12.0),
            palette.secondary,
        );
        let format = format.as_ref().map_or(0.0, |(label, colour, _)| {
            ui.painter()
                .layout_no_wrap(label.clone(), format_font.clone(), *colour)
                .size()
                .x
        });
        title
            .size()
            .x
            .max(subtitle.size().x)
            .max(format)
            .min(text_width)
    };
    let text_height = if format.is_some() { 53.0 } else { 36.0 };
    let info_rect = Rect::from_min_size(
        pos2(text_left, cy - text_height / 2.0),
        vec2(text_width, text_height),
    );

    let mut text_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(info_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    text_ui.set_clip_rect(info_rect.intersect(ui.clip_rect()));
    text_ui.spacing_mut().item_spacing.y = 2.0;
    // The DJ speaking is nothing to open: its name and what it says it is
    // doing are plain words, not links.
    let dj_line = crate::dj::is_dj_line(&now.uri);
    let title_response = if dj_line || (now.album_id.is_none() && now.show_id.is_none()) {
        theme::text(&mut text_ui, &now.title, theme::medium(14.0), palette.text)
    } else {
        theme::link(&mut text_ui, &now.title, theme::medium(14.0), palette.text)
            .interact(drag_sense)
    };
    if title_response.clicked() {
        if let Some(id) = &now.album_id {
            app.actions.push(Action::Open(Page::Album(id.clone())));
        } else if let Some(id) = &now.show_id {
            app.actions.push(Action::Open(Page::Show(id.clone())));
        }
    }
    let mut responses = vec![cover_response, title_response];
    text_ui.horizontal_top(|ui| {
        if dj_line || (now.artists.is_empty() && now.show_id.is_none()) {
            let response = theme::text(ui, &now.subtitle, theme::regular(12.0), palette.secondary);
            responses.push(response);
        } else if now.artists.is_empty() {
            let response = theme::link(ui, &now.subtitle, theme::regular(12.0), palette.secondary)
                .interact(drag_sense);
            if response.clicked()
                && let Some(id) = &now.show_id
            {
                app.actions.push(Action::Open(Page::Show(id.clone())));
            }
            responses.push(response);
        } else {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (index, artist) in now.artists.iter().enumerate() {
                if index > 0 {
                    theme::text(ui, ", ", theme::regular(12.0), palette.secondary);
                }
                let response = if artist.id.is_some() {
                    theme::link(ui, &artist.name, theme::regular(12.0), palette.secondary)
                } else {
                    theme::text(ui, &artist.name, theme::regular(12.0), palette.secondary)
                }
                .interact(drag_sense);
                if response.clicked()
                    && let Some(id) = &artist.id
                {
                    app.actions.push(Action::Open(Page::Artist(id.clone())));
                }
                responses.push(response);
            }
        }
    });
    if let Some((label, colour, detail)) = format {
        // It takes the pointer as the other lines do, so the visualizer
        // behind it is not hovered and keeps its own tooltip away (#1512).
        let response = theme::text(&mut text_ui, label, format_font, colour)
            .interact(drag_sense)
            .on_hover_text(detail);
        responses.push(response);
    }
    if responses
        .iter()
        .any(|response| response.drag_started_by(egui::PointerButton::Primary))
        && let Some(item) = &song
    {
        egui::DragAndDrop::set_payload(
            ui.ctx(),
            DragTrack {
                title: item.name().to_string(),
                image: app.item_image(item, 64),
                items: vec![item.clone()],
                from: None,
                queue_origin: None,
                source_playlist: None,
            },
        );
    }

    // The playing thing answers the same right-click menu as a table row,
    // from the cover or the words.
    if let Some(item) = &song {
        let context = app.editable_context_playlist();
        for response in &responses {
            fastframe_ui::Menu::new().show_context(response, |ui| {
                super::widgets::item_menu(ui, app, item, context.as_ref(), None)
            });
        }
    }

    if !now.is_episode {
        // Green when the song is in Liked Songs or any of the account's
        // playlists; a click opens the checklist of them, never likes the
        // song at once.
        let saved = song.as_ref().map_or_else(
            || app.saved_anywhere(&now.uri),
            |item| app.saved_playlist_item(item),
        );
        let (icon, color) = if saved {
            (Icon::HeartFilled, palette.accent)
        } else {
            (Icon::Heart, palette.secondary)
        };
        // Sit the heart just past the actual text, not at the region's far
        // edge, so it stays visually attached to the title.
        let heart_x = (text_left + displayed_text_width + 21.0).min(region.right() - 21.0);
        let heart_rect = Rect::from_center_size(pos2(heart_x, cy), Vec2::splat(30.0));
        let mut heart_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(heart_rect)
                .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
        );
        let response = theme::toggle_icon_button(
            &mut heart_ui,
            icon,
            17.0,
            color,
            &gettext(app.locale, "Add to playlist"),
        );
        let popup_id = egui::Id::unique(LIKED_POPUP_ID);
        match song.as_ref() {
            Some(item) => {
                // A song played from one of the account's playlists is in
                // it, unless the index knows better: a song queued by hand
                // plays inside the playlist's context too.
                let containing = match app.editable_context_playlist() {
                    Some(RowContext::Context {
                        editable_playlist: Some((id, _)),
                        ..
                    }) if app.playlist_holds(&id, item.uri()) != Some(false) => Some(id),
                    _ => None,
                };
                super::widgets::heart_menu(
                    ui,
                    app,
                    &response,
                    popup_id,
                    item,
                    containing.as_deref(),
                );
            }
            None => {
                egui::Popup::close_id(ui.ctx(), popup_id);
            }
        }
    }
}

/// The transport's button widths: icon buttons occupy icon size + 12; the
/// disc is 36.
const TRANSPORT_WIDTHS: [f32; 5] = [29.0, 30.0, 36.0, 30.0, 29.0];
const TRANSPORT_GAP: f32 = 10.0;

/// The transport's buttons from Shuffle to Repeat, centred in the bar.
/// While the DJ plays only Previous, Play and Next stand: the DJ picks its
/// own order and plays on, so Shuffle and Repeat do nothing then.
fn transport_width(dj: bool) -> f32 {
    let widths = if dj {
        &TRANSPORT_WIDTHS[1..4]
    } else {
        &TRANSPORT_WIDTHS[..]
    };
    widths.iter().sum::<f32>() + TRANSPORT_GAP * (widths.len() - 1) as f32
}

/// The id of the transport's `name` button, drawn in its cell without the
/// child Ui it once had: the id the child took from `ui` stays taken, so
/// the bar's later widgets keep theirs.
fn transport_id(ui: &mut egui::Ui, name: &'static str) -> egui::Id {
    ui.skip_ahead_auto_ids(1);
    ui.scope_id().with(("transport", name))
}

/// Whether the transport draws its loading spinner in place of play/pause.
/// It spins from a moment after a press of Play or a song pick until Spotify
/// reacts, so a quick answer never shows it. A play held for a connecting
/// engine keeps the pause control instead: the wait may be long, and Pause is
/// what cancels it (#1324).
pub(crate) fn transport_shows_spinner(app: &App, now: Option<&NowPlaying>) -> bool {
    let playing = now.is_some_and(|now| now.playing);
    app.transport_wait_shown(now) && !(playing && app.play_held())
}

fn transport(app: &mut App, ui: &mut egui::Ui, now: Option<&NowPlaying>, region: Rect) {
    let palette = app.palette;
    // Everything here is placed with explicit rects: egui's implicit rows
    // centre each widget in the row height known when it is added, which
    // left earlier icons riding high next to the play disc.
    //
    // Centre the transport and progress as a group in the shorter bar.
    //
    // The DJ speaking between songs is no song to follow or seek in: the
    // bar shows no times and no seek bar until the next song comes on, and
    // the buttons, alone, sit on the bar's midline.
    let dj_line = now.is_some_and(|now| crate::dj::is_dj_line(&now.uri));
    let cy = if dj_line {
        region.center().y
    } else {
        region.center().y - 9.0
    };
    let enabled = now.is_some_and(|now| now.can_control) || app.is_connected();
    let playing = now.is_some_and(|now| now.playing);
    let shuffle = now.map_or_else(|| app.playing_context_shuffle(), |now| now.shuffle);
    let repeat = app.playback_repeat(now);
    let dim = if enabled {
        palette.secondary
    } else {
        palette.dim
    };

    let widths = TRANSPORT_WIDTHS;
    let dj = app.dj_playing();
    let mut x = region.center().x - transport_width(dj) / 2.0;
    let mut slot = |width: f32| {
        let rect = Rect::from_center_size(pos2(x + width / 2.0, cy), vec2(width, 36.0));
        x += width + TRANSPORT_GAP;
        rect
    };
    let centered = |ui: &mut egui::Ui, rect: Rect| {
        ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
        )
    };
    let hidden = ui.opacity() == 0.0;

    if dj {
        // No Shuffle while the DJ plays (its button stands beside Lyrics);
        // the id Shuffle takes stays taken, so the bar's later ids keep.
        ui.skip_ahead_auto_ids(1);
    } else {
        let shuffle_color = if shuffle { palette.accent } else { dim };
        let id = transport_id(ui, "shuffle");
        let shuffle_button = theme::toggle_icon_button_in_cell(
            ui,
            id,
            slot(widths[0]),
            Icon::Shuffle,
            17.0,
            shuffle_color,
            hidden,
            &gettext(app.locale, "Shuffle"),
        );
        shuffle_button.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::CheckBox,
                ui.is_enabled(),
                shuffle,
                gettext(app.locale, "Shuffle"),
            )
        });
        if shuffle_button.clicked() {
            app.actions.push(Action::ToggleShuffle);
        }
    }

    let id = transport_id(ui, "previous");
    if theme::icon_button_in_cell(
        ui,
        id,
        slot(widths[1]),
        Icon::SkipBackFilled,
        18.0,
        dim,
        palette.text,
        hidden,
        &gettext(app.locale, "Previous"),
    )
    .clicked()
    {
        app.actions.push(Action::Previous);
    }

    let disc = slot(widths[2]);
    if transport_shows_spinner(app, now) {
        let mut cell = centered(ui, disc);
        theme::circle_spinner(
            &mut cell,
            36.0,
            palette.text,
            palette.window,
            &gettext(app.locale, "Loading…"),
        );
    } else {
        let icon = if playing {
            Icon::PauseFilled
        } else {
            Icon::PlayFilled
        };
        let hover = palette.text_hover();
        let id = transport_id(ui, "play");
        let button = theme::circle_button_in_cell(
            ui,
            id,
            disc,
            icon,
            36.0,
            palette.text,
            hover,
            palette.window,
            &if playing {
                gettext(app.locale, "Pause")
            } else {
                gettext(app.locale, "Play")
            },
        );
        if super::widgets::play_pressed(&button, app.any_play_pending()) {
            app.actions.push(Action::TogglePlay);
        }
    }

    let id = transport_id(ui, "next");
    if theme::icon_button_in_cell(
        ui,
        id,
        slot(widths[3]),
        Icon::SkipForwardFilled,
        18.0,
        dim,
        palette.text,
        hidden,
        &gettext(app.locale, "Next"),
    )
    .clicked()
    {
        app.actions.push(Action::Next);
    }

    if dj {
        // Nor Repeat: the DJ plays on by itself.
        ui.skip_ahead_auto_ids(1);
    } else {
        repeat_button(app, ui, repeat, dim, hidden, slot(widths[4]));
    }

    // Progress row, just below the buttons (disc bottom + 6px gap + half of
    // the time text's line height).
    let row_cy = cy + 31.0;
    let slider_width = (region.width() - 120.0).clamp(120.0, 620.0);
    let (position, duration) = now
        .map(|now| (now.position_ms, now.duration_ms))
        .unwrap_or((0, 0));
    let shown_position = match app.seek_preview {
        Some(fraction) => (fraction * duration as f32) as u32,
        None => position,
    };
    let time_color = if now.is_some() {
        palette.secondary
    } else {
        palette.dim
    };
    if dj_line {
        app.seek_preview = None;
    }
    let slider_left = region.center().x - slider_width / 2.0;
    if !dj_line {
        ui.painter().text(
            pos2(slider_left - 8.0, row_cy),
            egui::Align2::RIGHT_CENTER,
            util::format_duration_ms(shown_position),
            theme::regular(11.5),
            time_color,
        );
    }
    let slider_rect =
        Rect::from_center_size(pos2(region.center().x, row_cy), vec2(slider_width, 16.0));
    // The slider fills its rectangle, as it did in a child Ui of its own;
    // the id that child took stays taken, so the bar's later ids keep.
    ui.skip_ahead_auto_ids(1);
    if dj_line {
        return;
    }
    let fraction = if duration > 0 {
        position as f32 / duration as f32
    } else {
        0.0
    };
    match thin_slider_at(
        ui,
        &palette,
        egui::Id::unique("seek-slider"),
        &gettext(app.locale, "Playback position (%)"),
        fraction,
        slider_rect.round_ui(),
        ThinSliderKind::Seek,
    ) {
        SliderEvent::Dragging(value) => app.seek_preview = Some(value),
        SliderEvent::Committed(value) => {
            app.seek_preview = None;
            if duration > 0 {
                app.actions
                    .push(Action::Seek((value * duration as f32) as u32));
            }
        }
        SliderEvent::None => {}
    }
    ui.painter().text(
        pos2(slider_left + slider_width + 8.0, row_cy),
        egui::Align2::LEFT_CENTER,
        util::format_duration_ms(duration),
        theme::regular(11.5),
        time_color,
    );
}

fn repeat_button(
    app: &mut App,
    ui: &mut egui::Ui,
    repeat: RepeatMode,
    dim: egui::Color32,
    hidden: bool,
    cell: Rect,
) {
    let palette = app.palette;
    let (repeat_icon, repeat_color, name, tooltip) = match repeat {
        RepeatMode::Off => (
            Icon::Repeat,
            dim,
            gettext(app.locale, "Repeat"),
            gettext(app.locale, "Repeat is off. Click to repeat all."),
        ),
        RepeatMode::Context => (
            Icon::Repeat,
            palette.accent,
            gettext(app.locale, "Repeat one"),
            gettext(app.locale, "Repeating all. Click to repeat this song."),
        ),
        RepeatMode::Track => (
            Icon::Repeat1,
            palette.accent,
            gettext(app.locale, "Repeat off"),
            gettext(app.locale, "Repeating this song. Click to turn repeat off."),
        ),
    };
    let id = transport_id(ui, "repeat");
    let repeat_button = theme::toggle_icon_button_in_cell(
        ui,
        id,
        cell,
        repeat_icon,
        17.0,
        repeat_color,
        hidden,
        &tooltip,
    );
    // A screen reader names the button by what a click does; the tooltip
    // also says what repeats now.
    repeat_button
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &*name));
    if repeat_button.clicked() {
        app.actions.push(Action::CycleRepeat);
    }
}

/// The volume slider's width, and the least it gives way to.
const VOLUME_WIDTH: f32 = 92.0;
const VOLUME_MIN_WIDTH: f32 = 40.0;

/// What the right of the bar always holds, in points: the volume slider and
/// its button, the devices, queue and lyrics buttons, and the gaps.
const EXTRAS_WIDTH: f32 = VOLUME_WIDTH + 4.0 * (18.0 + theme::ICON_BUTTON_PAD) + 4.0 * 6.0 + 4.0;

/// A window button and the gap beside it.
const WINDOW_BUTTON_WIDTH: f32 = 18.0 + theme::ICON_BUTTON_PAD + 6.0;

/// The volume slider's width with `room` points right of the transport: it
/// gives way before any button goes or reaches Repeat.
fn volume_width(room: f32) -> f32 {
    let buttons = WINDOW_BUTTON_WIDTH * window_buttons_that_fit(room) as f32;
    let short = (EXTRAS_WIDTH + buttons + TRANSPORT_GAP - room).max(0.0);
    (VOLUME_WIDTH - short).max(VOLUME_MIN_WIDTH)
}

/// How many of the two window buttons, full screen first and then the mini
/// player, have room beside the rest, keeping clear of the transport, with
/// `room` points to the right of it and the volume slider at its smallest.
fn window_buttons_that_fit(room: f32) -> usize {
    let spare = room - (EXTRAS_WIDTH - VOLUME_WIDTH + VOLUME_MIN_WIDTH) - TRANSPORT_GAP;
    (0..2)
        .take_while(|fitted| spare >= WINDOW_BUTTON_WIDTH * (fitted + 1) as f32)
        .count()
}

/// The controls at the bar's right end.
fn extras(app: &mut App, ui: &mut egui::Ui, now: Option<&NowPlaying>, transport_right: f32) {
    let palette = app.palette;
    ui.spacing_mut().item_spacing.x = 6.0;
    let volume = now
        .map(|now| now.volume_percent)
        .unwrap_or_else(|| crate::app::volume_to_percent(app.local.volume));
    let shown = match app.volume_preview {
        Some(fraction) => (fraction * 100.0).round() as u8,
        None => volume,
    };
    // Some remote devices, such as a phone playing over Bluetooth, refuse
    // volume changes from other apps: show their volume but don't offer to
    // change it.
    let adjustable = !app.soloist_waiting() && now.is_none_or(|now| now.can_set_volume);
    let dj = app.dj_playing();
    let dj_width = if dj {
        18.0 + theme::ICON_BUTTON_PAD + 6.0
    } else {
        0.0
    };
    let room = ui.max_rect().right() - transport_right - dj_width;
    let window_buttons = window_buttons_that_fit(room);
    if window_buttons > 0 {
        let inside =
            app.lyrics_fullscreen.is_some() || ui.input(|i| i.viewport().fullscreen == Some(true));
        let (icon, tip) = if inside {
            (Icon::Shrink, gettext(app.locale, "Leave full screen (Esc)"))
        } else {
            (Icon::Expand, gettext(app.locale, "Full screen"))
        };
        if theme::icon_button(ui, icon, 18.0, palette.secondary, palette.text, &tip).clicked() {
            app.actions.push(Action::ToggleAppFullscreen);
        }
    }
    if window_buttons > 1
        && theme::icon_button(
            ui,
            Icon::PictureInPicture,
            18.0,
            palette.secondary,
            palette.text,
            super::keys::platform_shortcut(
                &gettext(app.locale, "Mini player (Ctrl+M)"),
                &gettext(app.locale, "Mini player (Cmd+Shift+M)"),
            ),
        )
        .clicked()
    {
        app.actions.push(Action::ToggleWinampWindow);
    }
    let controls = ui.add_enabled_ui(adjustable, |ui| {
        match thin_slider(
            ui,
            &palette,
            egui::Id::unique("volume-slider"),
            &gettext(app.locale, "Volume (%)"),
            shown as f32 / 100.0,
            volume_width(room),
            ThinSliderKind::Volume,
        ) {
            SliderEvent::Dragging(value) => {
                app.volume_preview = Some(value);
                app.actions
                    .push(Action::PreviewVolume((value * 100.0).round() as u8));
            }
            SliderEvent::Committed(value) => {
                app.volume_preview = None;
                app.actions
                    .push(Action::SetVolume((value * 100.0).round() as u8));
            }
            SliderEvent::None => {}
        }
        let volume_icon = match shown {
            0 => Icon::VolumeX,
            1..=33 => Icon::Volume,
            34..=66 => Icon::Volume1,
            _ => Icon::Volume2,
        };
        if theme::icon_button(
            ui,
            volume_icon,
            18.0,
            palette.secondary,
            palette.text,
            &if shown == 0 {
                gettext(app.locale, "Unmute")
            } else {
                gettext(app.locale, "Mute")
            },
        )
        .clicked()
        {
            app.actions.push(Action::ToggleMute);
        }
    });
    if !adjustable {
        ui.interact(
            controls.response.rect,
            egui::Id::unique("volume-fixed"),
            egui::Sense::hover(),
        )
        .on_hover_text(gettext(
            app.locale,
            "This device's volume can't be changed from Spotifast",
        ));
    }
    ui.add_space(4.0);
    let remote = now.is_some_and(|now| !now.local) && !app.targets_own_soloist();
    // Playing elsewhere, the button shows that device's own icon.
    let icon = now
        .filter(|_| remote)
        .and_then(|now| now.device_kind.as_deref())
        .map_or(Icon::Speaker, super::devices::device_icon);
    let devices = theme::toggle_icon_button(
        ui,
        icon,
        18.0,
        if remote || app.show_devices {
            palette.accent
        } else {
            palette.secondary
        },
        &gettext(app.locale, "Connect to a device"),
    );
    ui.ctx().data_mut(|data| {
        data.insert_temp(
            egui::Id::unique(super::devices::BUTTON_RECT_ID),
            devices.rect,
        )
    });
    if devices.clicked() {
        app.actions.push(Action::ToggleDevicesPopup);
    } else if super::widgets::rested_on(ui, &devices) {
        app.actions.push(Action::WarmDevices);
    }
    let queue_open =
        !app.show_devices && (app.show_queue_panel || matches!(app.page(), Page::Queue));
    let queue_button = theme::toggle_icon_button(
        ui,
        Icon::ListVideo,
        18.0,
        if queue_open {
            palette.accent
        } else {
            palette.secondary
        },
        &gettext(app.locale, "Queue"),
    );
    if queue_button.clicked() {
        app.actions.push(Action::ToggleQueuePanel);
    }
    // A dragged song dropped on the queue button queues it, same as the
    // "Add to queue" menu item. A row of Next in queue or Now playing is not
    // queued again.
    if let Some(track) = queue_button.dnd_release_payload::<DragTrack>()
        && !track.is_queued_or_playing()
    {
        // A device that cannot move rows still adds the song, as before
        // Next up rows could move. One busy with another edit refuses the
        // move until it lands.
        if app.queue_moves_rows()
            && track
                .from
                .as_ref()
                .is_some_and(|(kind, _)| kind == crate::model::UPCOMING_ROW)
        {
            app.actions.push(Action::DropInPlaybackQueue {
                track: Box::new((*track).clone()),
                slot: app.queued_rows_len(),
                manual: true,
            });
        } else if track
            .from
            .as_ref()
            .is_some_and(|(kind, _)| kind == crate::model::UPCOMING_ROW)
            && !app.can_append_dropped_tracks()
        {
            app.actions.push(Action::RefuseQueueDrop(
                crate::model::QueueRefusal::Locked { insert: false },
            ));
        } else {
            app.actions.push(Action::QueueMany {
                songs: track
                    .items
                    .iter()
                    .map(|item| (item.uri().to_string(), item.name().to_string()))
                    .collect(),
            });
        }
    }
    if theme::toggle_icon_button(
        ui,
        Icon::MicVocal,
        18.0,
        if lyrics_lit(app) {
            palette.accent
        } else {
            palette.secondary
        },
        &gettext(app.locale, "Lyrics"),
    )
    .clicked()
    {
        app.actions
            .push(Action::SetLyricsFullscreen(app.lyrics_fullscreen.is_none()));
    }
    if dj {
        dj_button(app, ui);
    }
}

fn stream_detail(
    locale: crate::i18n::Locale,
    stream: &crate::soloist::quality::Stream,
    normalize: bool,
) -> String {
    let mut lines = vec![format!(
        "{}: {}",
        gettext(locale, "Format"),
        if stream.lossless() {
            format!("{} ({})", stream.codec_name(), gettext(locale, "lossless"))
        } else {
            stream.codec_name()
        }
    )];
    if let Some(bits) = stream.bit_depth() {
        lines.push(format!("{}: {bits}-bit", gettext(locale, "Bit depth")));
    }
    lines.push(format!(
        "{}: {} kHz",
        gettext(locale, "Sample rate"),
        stream.khz()
    ));
    if stream.average_bitrate > 0 {
        lines.push(format!(
            "{}: {} kbps",
            gettext(locale, "Bitrate"),
            stream.kbps()
        ));
    }
    if stream.bitrate > 0 {
        lines.push(format!(
            "{}: {} kbps",
            gettext(locale, "Quality tier"),
            stream.bitrate / 1000
        ));
    }
    if !stream.sample_format.is_empty() {
        lines.push(format!(
            "{}: {}",
            gettext(locale, "Decoded as"),
            stream.sample_format
        ));
    }
    if !stream.output.is_empty() {
        lines.push(format!("{}: {}", gettext(locale, "Output"), stream.output));
    }
    let normalization = match stream.gain_db {
        _ if !normalize => gettext(locale, "Off").into_owned(),
        Some(gain) => format!("{} ({gain:+.1} dB)", stream.normalization),
        None if stream.normalization.is_empty() => gettext(locale, "On").into_owned(),
        None => stream.normalization.clone(),
    };
    lines.push(format!(
        "{}: {normalization}",
        gettext(locale, "Normalization")
    ));
    lines.join("\n")
}

/// Spotify's DJ button, left of Lyrics while the DJ plays, where Shuffle
/// and Repeat have given way: the DJ leaves the set it plays for its next,
/// with a word about it. It lights up until the DJ answers. Spotify takes
/// that only during a song, so while the DJ speaks the button is off and
/// comes on as the song it introduces starts.
fn dj_button(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let asked = app.dj_jump_pending();
    let usable = asked || !app.dj_line_playing();
    let tooltip = gettext(app.locale, "DJ: play something else");
    let clicked = ui
        .add_enabled_ui(usable, |ui| {
            theme::icon_button(
                ui,
                Icon::Sparkles,
                18.0,
                if asked {
                    palette.accent
                } else {
                    palette.secondary
                },
                if asked { palette.accent } else { palette.text },
                &tooltip,
            )
            .clicked()
        })
        .inner;
    if clicked && !asked {
        app.actions.push(Action::DjJump);
    }
}

/// Whether the lyrics button shows lyrics as open: in the side panel or in
/// full screen, where the queue column can hold the side panel instead.
pub(crate) fn lyrics_lit(app: &App) -> bool {
    (app.show_lyrics_panel && app.song_tab == SongTab::Lyrics) || app.lyrics_fullscreen.is_some()
}

#[cfg(test)]
mod player_bar_tint_tests {
    use super::*;
    use crate::theme::Palette;

    /// Run one frame at `time` and report the bar's actual fill.
    fn frame(ctx: &egui::Context, time: f64, panel: Color32, tint: Option<Color32>) -> Color32 {
        let mut fill = Color32::PLACEHOLDER;
        let mut output = ctx.run_ui(
            egui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ui| fill = eased_fill(ui.ctx(), panel, tint),
        );
        output.textures_delta.clear();
        fill
    }

    #[test]
    fn a_song_without_art_preserves_translucent_panel() {
        for panel in [
            Palette::dark().panel,
            Palette::light().panel,
            Color32::from_rgba_unmultiplied(80, 120, 180, 128),
        ] {
            let ctx = egui::Context::default();
            assert_eq!(frame(&ctx, 0.0, panel, None), panel);
            let art = Color32::from_rgb(200, 40, 90);
            frame(&ctx, 0.1, panel, Some(art));
            frame(&ctx, 0.6, panel, Some(art));
            assert_eq!(frame(&ctx, 0.7, panel, None).a(), panel.a());
            assert_eq!(frame(&ctx, 1.2, panel, None), panel);
        }
    }

    #[test]
    fn the_first_frame_shows_the_tint_without_fading_in() {
        let ctx = egui::Context::default();
        let panel = Palette::dark().panel;
        let art = Color32::from_rgb(200, 40, 90);
        assert_eq!(
            frame(&ctx, 0.0, panel, Some(art)),
            super::super::blend(panel, art, TINT_STRENGTH)
        );
    }

    #[test]
    fn first_art_after_an_untinted_frame_fades_in() {
        let ctx = egui::Context::default();
        let panel = Palette::dark().panel;
        let art = Color32::from_rgb(220, 140, 160);
        let target = super::super::blend(panel, art, TINT_STRENGTH);
        let fade = f64::from(TINT_FADE_SECONDS);

        assert_eq!(frame(&ctx, 0.0, panel, None), panel);
        assert_eq!(frame(&ctx, 0.1, panel, Some(art)), panel);
        let middle = frame(&ctx, 0.1 + fade / 2.0, panel, Some(art));
        assert_ne!(middle, panel);
        assert_ne!(middle, target);
        assert_eq!(frame(&ctx, 0.1 + fade, panel, Some(art)), target);
    }

    #[test]
    fn changing_songs_mid_fade_continues_from_the_visible_colour() {
        let ctx = egui::Context::default();
        let panel = Palette::dark().panel;
        let first = Color32::from_rgb(20, 40, 60);
        let second = Color32::from_rgb(220, 140, 160);
        let third = Color32::from_rgb(40, 230, 30);
        let first_fill = super::super::blend(panel, first, TINT_STRENGTH);
        let second_fill = super::super::blend(panel, second, TINT_STRENGTH);
        let third_fill = super::super::blend(panel, third, TINT_STRENGTH);
        let fade = f64::from(TINT_FADE_SECONDS);

        assert_eq!(frame(&ctx, 0.0, panel, Some(first)), first_fill);
        assert_eq!(frame(&ctx, 0.05, panel, Some(second)), first_fill);
        let middle = frame(&ctx, 0.2, panel, Some(second));
        assert_ne!(middle, first_fill);
        assert_ne!(middle, second_fill);
        assert_eq!(frame(&ctx, 0.2, panel, Some(third)), middle);
        assert_ne!(frame(&ctx, 0.2 + fade / 2.0, panel, Some(third)), middle);
        assert_eq!(frame(&ctx, 0.2 + fade, panel, Some(third)), third_fill);
    }

    #[test]
    fn a_new_session_does_not_reuse_the_previous_tint() {
        let ctx = egui::Context::default();
        let panel = Palette::dark().panel;
        let first = Color32::from_rgb(20, 40, 60);
        let second = Color32::from_rgb(220, 140, 160);
        let next_session = Color32::from_rgb(40, 230, 30);

        frame(&ctx, 0.0, panel, Some(first));
        frame(&ctx, 0.1, panel, Some(second));
        assert_ne!(
            frame(&ctx, 0.2, panel, Some(second)),
            super::super::blend(panel, second, TINT_STRENGTH)
        );

        end_tint_session(&ctx);
        assert_eq!(
            frame(&ctx, 0.21, panel, Some(next_session)),
            super::super::blend(panel, next_session, TINT_STRENGTH)
        );

        end_tint_session(&ctx);
        assert_eq!(frame(&ctx, 0.22, panel, None), panel);
    }

    /// However light or dark the cover or the theme's accent, the
    /// visualizer's colours stay in the band the theme's text reads against,
    /// and keep their hue.
    #[test]
    fn visualizer_colours_stay_behind_the_words() {
        let luminance = |colour: Color32| {
            let linear = egui::Rgba::from(colour);
            0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
        };
        for base in [
            Color32::from_rgb(255, 240, 80),
            Color32::from_rgb(20, 30, 90),
            Color32::WHITE,
            Color32::BLACK,
            Color32::from_rgb(30, 215, 96),
        ] {
            let art = [[base.r(), base.g(), base.b()]];
            for (art, accent) in [(Some(&art[..]), Color32::RED), (None, base)] {
                for colour in vis_colours(art, accent, true) {
                    assert!(
                        luminance(colour) <= DARK_CEILING + 0.01,
                        "{base:?} on dark: {colour:?}"
                    );
                }
                for colour in vis_colours(art, accent, false) {
                    assert!(
                        (LIGHT_FLOOR - 0.01..=LIGHT_CEILING + 0.01).contains(&luminance(colour)),
                        "{base:?} on light: {colour:?}"
                    );
                }
            }
        }
        // A yellow cover stays yellow, only deeper.
        let low = vis_colours(Some(&[[255, 240, 80]]), Color32::RED, true)[0];
        assert!(low.r() > low.b() && low.g() > low.b(), "{low:?}");
    }

    /// With colour from album art the bars take the cover's own colours,
    /// its accent at the bass and its last colour at the treble, and a grey
    /// cover's bars stay grey. Without, they turn the theme's accent.
    #[test]
    fn visualizer_sweeps_across_the_covers_colours() {
        let art = [[200, 40, 40], [40, 200, 60], [40, 40, 200]];
        let colours = vis_colours(Some(&art), Color32::WHITE, true);
        assert_eq!(colours.len(), 3);
        let [red, green, blue] = [colours[0], colours[1], colours[2]];
        assert!(red.r() > red.g() && red.r() > red.b(), "{red:?}");
        assert!(green.g() > green.r() && green.g() > green.b(), "{green:?}");
        assert!(blue.b() > blue.r() && blue.b() > blue.g(), "{blue:?}");
        assert_eq!(swept(&colours, 0.0), red);
        assert_eq!(swept(&colours, 0.5), green);
        assert_eq!(swept(&colours, 1.0), blue);
        assert_eq!(swept(&colours[..1], 0.7), red);

        let spread = |c: Color32| c.r().max(c.g()).max(c.b()) - c.r().min(c.g()).min(c.b());
        for cover in [[150, 140, 140], [40, 20, 8]] {
            let grey = vis_colours(Some(&[cover]), Color32::RED, true)[0];
            assert!(spread(grey) < 4, "{cover:?} stays grey: {grey:?}");
        }
        // A grey accent gives the bass to the cover's hue.
        let colours = vis_colours(
            Some(&[[150, 140, 140], [200, 40, 40]]),
            Color32::WHITE,
            true,
        );
        assert!(colours[0].r() > colours[0].g() * 2, "{colours:?}");
        assert!(spread(colours[1]) < 24, "{colours:?}");

        let accent = Color32::from_rgb(30, 215, 96);
        assert_eq!(vis_colours(None, accent, true).len(), 2);
    }

    /// A window too narrow for them loses the buttons, not the volume.
    #[test]
    fn the_window_buttons_go_one_at_a_time_when_the_bar_is_tight() {
        assert_eq!(window_buttons_that_fit(400.0), 2);
        assert_eq!(window_buttons_that_fit(300.0), 2);
        assert_eq!(window_buttons_that_fit(250.0), 1);
        assert_eq!(window_buttons_that_fit(200.0), 0);
        assert_eq!(volume_width(400.0), VOLUME_WIDTH);
        assert!(volume_width(270.0) < VOLUME_WIDTH);
        assert_eq!(volume_width(100.0), VOLUME_MIN_WIDTH);
    }
}
