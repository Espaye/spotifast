//! The words of the playing track, in a side panel that follows the song.

use egui::{Align, Color32, Frame, Layout, Margin, Rect, Sense, UiBuilder, pos2, vec2};

use crate::app::{App, NowPlaying};
use crate::i18n::gettext;
use crate::model::{Action, Loadable, LyricsPosition, Page, SongTab};
use crate::theme::{self, Icon};

use super::widgets;

const LINE_SIZE: f32 = 19.0;
const LINE_GAP: f32 = 10.0;
/// The gap between lines in full screen, wider than the panel's.
const FULLSCREEN_LINE_GAP: f32 = 27.0;
/// Where the line being sung sits, as a fraction of the visible lyrics from
/// the top: high up in the side panel, so the lines to come fill most of the
/// view, and lower in full screen so it sits closer to the cover's middle.
const SUNG_LINE_AT: f32 = 0.2;
const FULLSCREEN_SUNG_LINE_AT: f32 = 0.33;

/// How much bigger the line being sung is in full screen.
const SUNG_LINE_GROWTH: f32 = 1.15;

/// How far the top of a `line_height` row sits from the top of the view when
/// it is scrolled to `at`, a fraction of the viewport from the top. A row too
/// tall to rise that far sits at the top instead.
fn above_sung_line(viewport: f32, line_height: f32, at: f32) -> f32 {
    (viewport * at - line_height / 2.0).max(0.0)
}

/// Scrolls so the middle of `line` sits `at` of the way down the visible
/// lyrics.
fn show_sung_line(
    ui: &egui::Ui,
    line: Rect,
    at: f32,
    animation: Option<egui::style::ScrollAnimation>,
) {
    let above = above_sung_line(ui.clip_rect().height(), line.height(), at);
    let target = Rect::from_min_max(pos2(line.left(), line.top() - above), line.max);
    match animation {
        Some(animation) => ui.scroll_to_rect_animation(target, Some(Align::Min), animation),
        None => ui.scroll_to_rect(target, Some(Align::Min)),
    }
}

fn lyrics_position(
    synced: bool,
    active: Option<usize>,
    position_ms: u32,
    duration_ms: u32,
) -> LyricsPosition {
    if synced {
        LyricsPosition::Line(active)
    } else {
        LyricsPosition::Clock {
            position_ms,
            duration_ms,
        }
    }
}

/// Target vertical coordinate to centre for untimed lyrics at `position_ms`
/// within `duration_ms`, clamped to the reachable scroll range, which ends
/// `end_room` below the last line. Returns `None`
/// when the lyrics already fit inside the viewport or duration is zero.
fn unsynced_scroll_center(
    content_top: f32,
    content_height: f32,
    viewport_height: f32,
    end_room: f32,
    position_ms: u32,
    duration_ms: u32,
) -> Option<f32> {
    if duration_ms == 0 {
        return None;
    }
    let total_height = content_height + end_room;
    if total_height <= viewport_height {
        return None;
    }
    let fraction = (f64::from(position_ms) / f64::from(duration_ms)).clamp(0.0, 1.0) as f32;
    let max_offset = total_height - viewport_height;
    let target_offset = (content_height * fraction - viewport_height * 0.5).clamp(0.0, max_offset);
    Some(content_top + target_offset + viewport_height * 0.5)
}

/// Scrolls so the estimated reading position for untimed lyrics sits in view,
/// without asking egui to animate past the ends of the scroll range.
fn show_unsynced_position(
    ui: &egui::Ui,
    viewport_height: f32,
    end_room: f32,
    position_ms: u32,
    duration_ms: u32,
    animation: Option<egui::style::ScrollAnimation>,
) {
    let content = ui.min_rect();
    let Some(y) = unsynced_scroll_center(
        content.top(),
        content.height(),
        viewport_height,
        end_room,
        position_ms,
        duration_ms,
    ) else {
        return;
    };
    let target = Rect::from_min_max(
        pos2(content.left(), y - 0.5),
        pos2(content.right(), y + 0.5),
    );
    match animation {
        Some(animation) => ui.scroll_to_rect_animation(target, Some(Align::Center), animation),
        None => ui.scroll_to_rect(target, Some(Align::Center)),
    }
}

/// The empty room to leave past the last line so the line being sung can
/// rise to `at`. `content_below` runs from that line's centre to the last
/// line's bottom plus the gap after it: once it already reaches that far, no
/// room is needed, and none is needed when no line is being sung. A row too
/// tall to rise to that position uses the same clamped target as
/// `show_sung_line`.
fn room_after_sung_line(
    viewport: f32,
    line_height: f32,
    at: f32,
    content_below: Option<f32>,
) -> f32 {
    content_below.map_or(0.0, |below| {
        (viewport - above_sung_line(viewport, line_height, at) - line_height / 2.0 - below).max(0.0)
    })
}

/// The room from the sung line's centre to the last line's bottom, plus the
/// gap the drawing loop leaves after the last line.
fn content_below_sung_line(
    sung_center: Option<f32>,
    last_bottom: f32,
    trailing_gap: f32,
) -> Option<f32> {
    sung_center.map(|center| (last_bottom - center).max(0.0) + trailing_gap)
}

/// The room to leave past the last lyric line. Timed words leave only what
/// the sung line still needs to rise; words without timing have no line to
/// raise, so they keep just this small floor.
const UNSYNCED_END_ROOM: f32 = 60.0;

fn end_room(
    viewport: f32,
    synced: bool,
    line_height: f32,
    at: f32,
    content_below: Option<f32>,
) -> f32 {
    if synced {
        room_after_sung_line(viewport, line_height, at, content_below)
    } else {
        UNSYNCED_END_ROOM
    }
}

/// How long a line takes to light up or fade.
const LIGHT_UP_SECONDS: f32 = 0.22;

/// A music note's row, in multiples of the line's font size.
const MUSIC_NOTE_HEIGHT: f32 = 1.2;

/// A timed line with no words is the band playing on, which Spotify marks
/// with a music note. It is the icon rather than a "\u{266a}" in the text,
/// because the interface fonts may have no such glyph. Its size stays put
/// while it lights up, so the icon is drawn at one size only.
fn music_note(ui: &mut egui::Ui, size: f32, color: Color32, sense: Sense) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size * MUSIC_NOTE_HEIGHT), sense);
    theme::paint_icon(ui, Icon::Music, rect, size * 0.9, color);
    response
}

fn blend(from: egui::Color32, to: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    egui::Color32::from(egui::Rgba::from(from) * (1.0 - t) + egui::Rgba::from(to) * t)
}

/// The solid colour that see-through `color` shows over `behind`. Letters
/// that touch, as in "little" and "lift", are painted over each other where
/// they do, and a see-through colour painted twice shows as a lighter patch.
/// Over a `behind` that is itself see-through, `color` stays as it is.
fn over(color: Color32, behind: Color32) -> Color32 {
    if !behind.is_opaque() {
        return color;
    }
    let through = 255 - u16::from(color.a());
    let channel = |color: u8, behind: u8| {
        let shows = (u16::from(behind) * through + 127) / 255;
        (u16::from(color) + shows).min(255) as u8
    };
    Color32::from_rgb(
        channel(color.r(), behind.r()),
        channel(color.g(), behind.g()),
        channel(color.b(), behind.b()),
    )
}

/// What full screen lyrics have painted behind the words, to draw a quiet
/// line in the solid colours its see-through ones would show (see [`over`]).
struct Behind {
    /// Where it is painted.
    rect: Rect,
    /// The blurred art, and the part of it that fills `rect`. Without art
    /// the bare window shows.
    art: Option<(std::sync::Arc<egui::ColorImage>, Rect)>,
    /// How much of its light that keeps at the top of `rect` and at the
    /// bottom.
    light: [f32; 2],
}

impl Behind {
    /// The colour painted at `pos`.
    fn at(&self, pos: egui::Pos2) -> Color32 {
        let along =
            |at: f32, from: f32, length: f32| ((at - from) / length.max(1.0)).clamp(0.0, 1.0);
        let x = along(pos.x, self.rect.left(), self.rect.width());
        let y = along(pos.y, self.rect.top(), self.rect.height());
        let bare = match &self.art {
            Some((art, uv)) => sampled(art, uv.left() + uv.width() * x, uv.top() + uv.height() * y),
            None => {
                let [r, g, b, _] = theme::Palette::dark().window.to_array();
                [r, g, b].map(f32::from)
            }
        };
        let light = self.light[0] + (self.light[1] - self.light[0]) * y;
        let [r, g, b] = bare.map(|channel| (channel * light).round() as u8);
        Color32::from_rgb(r, g, b)
    }
}

/// The colour of `image` at `u`, `v` of its width and height, mixed from the
/// four pixels around it as the renderer does.
fn sampled(image: &egui::ColorImage, u: f32, v: f32) -> [f32; 3] {
    let [width, height] = image.resolution();
    if width == 0 || height == 0 {
        return [0.0; 3];
    }
    let place = |at: f32, length: usize| {
        let at = (at * length as f32 - 0.5).clamp(0.0, (length - 1) as f32);
        let first = at.floor();
        (
            first as usize,
            (first as usize + 1).min(length - 1),
            at - first,
        )
    };
    let (left, right, across) = place(u, width);
    let (top, bottom, down) = place(v, height);
    let pixel = |x: usize, y: usize| image.pixels()[y * width + x].to_array();
    let corners = [
        (pixel(left, top), (1.0 - across) * (1.0 - down)),
        (pixel(right, top), across * (1.0 - down)),
        (pixel(left, bottom), (1.0 - across) * down),
        (pixel(right, bottom), across * down),
    ];
    std::array::from_fn(|channel| {
        corners
            .iter()
            .map(|(pixel, weight)| f32::from(pixel[channel]) * weight)
            .sum()
    })
}

/// `galley`, to be drawn at `pos` and `opacity` visible, with its letters in
/// the solid colours that shows over `behind` (see [`over`]).
fn solid(
    mut galley: std::sync::Arc<egui::Galley>,
    pos: egui::Pos2,
    opacity: f32,
    behind: &Behind,
) -> std::sync::Arc<egui::Galley> {
    let see_through = |section: &egui::text::LayoutSection| !section.format.color.is_opaque();
    if opacity >= 1.0 && !galley.job.sections.iter().any(see_through) {
        return galley;
    }
    for placed in &mut std::sync::Arc::make_mut(&mut galley).rows {
        let origin = pos + placed.pos.to_vec2();
        let visuals = &mut std::sync::Arc::make_mut(&mut placed.row).visuals;
        let letters = visuals.glyph_vertex_range.clone();
        for vertex in &mut visuals.mesh.vertices[letters] {
            let color = vertex.color.gamma_multiply(opacity);
            vertex.color = over(color, behind.at(origin + vertex.pos.to_vec2()));
        }
    }
    galley
}

/// Whether `text` may hold an emoji. Its picture fades only with the opacity
/// it is painted at, not with the colour of the letters.
fn may_hold_emoji(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{2190}'..='\u{2bff}' | '\u{fe0f}' | '\u{1f000}'..='\u{1faff}'))
}

/// What a line `grown` times its quiet size is drawn from: the size its
/// letters are laid out at, as a multiple of the quiet size, and how far
/// that picture is then scaled. Letters are only ever drawn at the quiet
/// and the sung size. The font atlas keeps every letter at every size it
/// was asked for until it is full, so a line growing through a size of its
/// own each frame fills it with letters used once, up to a gigabyte (#954).
fn drawn_from(grown: f32) -> (f32, f32) {
    if grown < (1.0 + SUNG_LINE_GROWTH) / 2.0 {
        (1.0, grown)
    } else {
        (SUNG_LINE_GROWTH, grown / SUNG_LINE_GROWTH)
    }
}

/// `galley` drawn `scale` times as large, from the letters it already has
/// in the font atlas.
fn scaled(galley: std::sync::Arc<egui::Galley>, scale: f32) -> std::sync::Arc<egui::Galley> {
    if scale == 1.0 {
        return galley;
    }
    let mut shape = egui::epaint::TextShape::new(pos2(0.0, 0.0), galley, Color32::TRANSPARENT);
    shape.transform(egui::emath::TSTransform::from_scaling(scale));
    // That scales the rows and their letters, and leaves each glyph where
    // and as large as it was laid out. The emoji plugin paints its pictures
    // from the glyphs, so they go along.
    for placed in &mut std::sync::Arc::make_mut(&mut shape.galley).rows {
        for glyph in &mut std::sync::Arc::make_mut(&mut placed.row).glyphs {
            glyph.pos *= scale;
            glyph.advance_width *= scale;
            glyph.line_height *= scale;
            glyph.font_ascent *= scale;
            glyph.font_height *= scale;
            glyph.font_face_ascent *= scale;
            glyph.font_face_height *= scale;
            glyph.uv_rect.offset *= scale;
            glyph.uv_rect.size *= scale;
        }
    }
    shape.galley
}

/// How much of a word the song has reached, from 0 to 1. A word fills over
/// the time it takes, which is until the next word starts.
fn word_fill(at_ms: u32, until_ms: u32, position_ms: u32) -> f32 {
    if position_ms <= at_ms {
        return 0.0;
    }
    if until_ms <= at_ms {
        return 1.0;
    }
    ((position_ms - at_ms) as f32 / (until_ms - at_ms) as f32).clamp(0.0, 1.0)
}

/// How long the last word of a line fills when nothing says where it ends.
/// Without this, a word before a break would keep filling until the singer
/// comes back.
const LAST_WORD_MS: u32 = 1_500;

/// When the word at `index` has filled: when the next word starts, or, for
/// the last word, when the next line does at `until_ms`, `LAST_WORD_MS` at
/// most. A word fills at once when the desktop asks for less motion.
fn word_until(
    line: &crate::lyrics::Line,
    index: usize,
    until_ms: Option<u32>,
    reduced: bool,
) -> u32 {
    let at = line.words[index].at_ms;
    if reduced {
        return at;
    }
    match line.words.get(index + 1) {
        Some(next) => next.at_ms,
        None => until_ms.map_or(at, |until| until.min(at.saturating_add(LAST_WORD_MS))),
    }
}

/// How often a word that is filling is drawn again.
const FILL_FRAME: std::time::Duration = std::time::Duration::from_millis(33);

/// How long until `line` looks different at `position_ms`: a frame while a
/// word fills, the time to the next word before it starts, and `None` once
/// every word has filled, or for a line that does not fill.
fn next_fill(
    line: &crate::lyrics::Line,
    until_ms: Option<u32>,
    position_ms: u32,
    reduced: bool,
) -> Option<std::time::Duration> {
    if crate::bidi::is_rtl(&line.text) {
        return None;
    }
    (0..line.words.len())
        .filter_map(|index| {
            let word = &line.words[index];
            // A stamp with no word after it only ends the word before.
            let sung = line.text.get(word.start..line.word_end(index));
            if sung.is_none_or(|sung| sung.trim().is_empty()) {
                return None;
            }
            if position_ms <= word.at_ms {
                // A word starts to fill just past its stamp.
                let wait = u64::from(word.at_ms - position_ms) + 1;
                Some(std::time::Duration::from_millis(wait))
            } else {
                (position_ms < word_until(line, index, until_ms, reduced)).then_some(FILL_FRAME)
            }
        })
        .min()
}

/// Asks for the frames a line filling word by word needs, and for no others:
/// none while the song is paused or nobody can see the window, none for a
/// line scrolled out of view (`sung_in_view`), and between words, after the
/// last word and between lines only the one that starts the next word.
fn repaint_while_filling(
    ctx: &egui::Context,
    app: &App,
    now: &crate::app::NowPlaying,
    lyrics: &crate::lyrics::Lyrics,
    active: Option<usize>,
    sung_in_view: bool,
) {
    if !now.playing || !lyrics.synced || app.visualiser_fps().is_none() {
        return;
    }
    let next = lyrics.lines.get(active.map_or(0, |index| index + 1));
    let next_at = next.and_then(|line| line.at_ms);
    let filling = active
        .filter(|_| sung_in_view)
        .and_then(|index| lyrics.lines.get(index))
        .and_then(|line| next_fill(line, next_at, now.position_ms, crate::motion::reduced(ctx)));
    // The next line's first word fills from its start, so be there for it.
    let next_line = next
        .filter(|line| !line.words.is_empty())
        .and(next_at)
        .map(|at| {
            std::time::Duration::from_millis(u64::from(at.saturating_sub(now.position_ms)) + 1)
        });
    if let Some(wait) = [filling, next_line].into_iter().flatten().min() {
        ctx.request_repaint_after(wait);
    }
}

/// The colours a sung line fills between: `quiet` until the song reaches a
/// word, `bright` once it has. The words show in the solid colours these
/// give over `behind`, where that is one solid colour (see [`over`]).
#[derive(Clone, Copy)]
struct Filling {
    quiet: Color32,
    bright: Color32,
    behind: Color32,
}

/// How a sung line's words are laid out: `text` is the line's own, or the
/// line broken into rows of its own, which differs in white space only.
struct Words<'a> {
    text: &'a str,
    font: egui::FontId,
    wrap_width: f32,
}

/// Where `text` goes on after its first `letters` characters that are not
/// white space, and the white space behind them.
fn after_letters(text: &str, letters: usize) -> usize {
    text.char_indices()
        .filter(|(_, character)| !character.is_whitespace())
        .nth(letters)
        .map_or(text.len(), |(at, _)| at)
}

/// The line laid out word by word, each word taking `bright` as the song
/// reaches it and `quiet` before, so the line fills as it is sung, the way
/// Spotify's does. `until_ms` is when the next line starts, which ends the
/// last word. `None` for lyrics that time whole lines, or for a line that
/// reads right to left, where the words would have to be reordered in runs
/// of their own.
fn sung_galley(
    painter: &egui::Painter,
    line: &crate::lyrics::Line,
    until_ms: Option<u32>,
    position_ms: u32,
    words: Words,
    colours: Filling,
) -> Option<std::sync::Arc<egui::Galley>> {
    if line.words.is_empty() || crate::bidi::is_rtl(&line.text) {
        return None;
    }
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = words.wrap_width;
    job.wrap.break_anywhere = false;
    let reduced = crate::motion::reduced(painter.ctx());
    let mut starts = 0;
    let mut rest = words.text;
    for (index, word) in line.words.iter().enumerate() {
        let until = line.word_end(index).min(line.text.len()).max(starts);
        let at = word.at_ms;
        let next = word_until(line, index, until_ms, reduced);
        let letters = line.text.get(starts..until)?;
        let letters = letters.chars().filter(|c| !c.is_whitespace()).count();
        let (piece, left) = rest.split_at(after_letters(rest, letters));
        rest = left;
        job.append(
            piece,
            0.0,
            egui::TextFormat {
                font_id: words.font.clone(),
                color: over(
                    blend(
                        colours.quiet,
                        colours.bright,
                        word_fill(at, next, position_ms),
                    ),
                    colours.behind,
                ),
                ..Default::default()
            },
        );
        starts = until;
    }
    if !rest.is_empty() {
        job.append(
            rest,
            0.0,
            egui::TextFormat {
                font_id: words.font,
                color: over(colours.bright, colours.behind),
                ..Default::default()
            },
        );
    }
    Some(painter.layout_job(job))
}

pub fn side_panel(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let fit = super::yielding_panel(
        ui,
        "lyrics-panel",
        super::SONG_PANEL_WIDTHS,
        app.settings.lyrics_width,
        ui.available_width() - super::topbar::least_width(ui.ctx()),
    );
    let panel = egui::Panel::right("lyrics-panel")
        .resizable(true)
        .default_size(app.settings.lyrics_width)
        .size_range(fit.range.clone())
        .show_separator_line(false)
        .frame(Frame::new().fill(palette.pane()).inner_margin(Margin {
            bottom: 0,
            ..Margin::same(theme::SIDE_PANEL_PADDING)
        }));
    let response = panel.show(ui, |ui| {
        let window_controls = super::window_controls_reservation(
            ui.ctx(),
            app.show_queue_panel,
            app.show_lyrics_panel,
            ui.available_width(),
        );
        ui.add_space(window_controls.lyrics_top);
        match app.song_tab {
            SongTab::Lyrics => {
                header(app, ui);
                ui.add_space(8.0);
                let room = ui.available_rect_before_wrap();
                contents(app, ui);
                sync_button(app, ui, room, &palette);
            }
            SongTab::Info => super::info::contents(app, ui),
        }
    });
    let current_width = response.response.rect.width();
    if (app.settings.lyrics_width - current_width).abs() > 1.0
        && super::panel_width_chosen(ui, "lyrics-panel", &fit)
    {
        app.settings.lyrics_width = current_width;
        app.actions.push(Action::SettingsChanged);
    }
}

/// The side panels' tab row, with the buttons of the tab on show.
fn header(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    let tab = app.song_tab;
    let lyrics = tab == SongTab::Lyrics;
    let mut close = false;
    let mut expand = false;
    let picked = super::queue::panel_tabs(ui, &palette, locale, tab.into(), |ui| {
        close = theme::icon_button(
            ui,
            Icon::X,
            18.0,
            palette.secondary,
            palette.text,
            &gettext(locale, "Close"),
        )
        .clicked();
        if lyrics {
            expand = theme::icon_button(
                ui,
                Icon::Expand,
                18.0,
                palette.secondary,
                palette.text,
                &gettext(locale, "Full screen lyrics"),
            )
            .clicked();
        }
    });
    if let Some(tab) = picked {
        app.actions.push(Action::ShowPanelTab(tab));
    }
    if close {
        // Toggling the tab on show closes the panel.
        app.actions.push(match tab {
            SongTab::Lyrics => Action::ToggleLyricsPanel,
            SongTab::Info => Action::ToggleInfoPanel,
        });
    }
    if expand {
        app.actions.push(Action::SetLyricsFullscreen(true));
    }
}

fn contents(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let Some(now) = app.now_playing() else {
        widgets::empty_state(
            ui,
            &palette,
            Icon::MicVocal,
            &gettext(app.locale, "Nothing playing"),
            &gettext(app.locale, "Play a song to see its lyrics."),
        );
        return;
    };
    let lyrics = match &app.lyrics {
        Loadable::NotLoaded | Loadable::Loading => {
            if !app.network_reachable {
                widgets::empty_state(
                    ui,
                    &palette,
                    Icon::WifiOff,
                    &gettext(app.locale, "You're offline"),
                    &gettext(
                        app.locale,
                        "Spotifast will reconnect automatically when your connection returns.",
                    ),
                );
            } else {
                widgets::loading_row(ui, &palette, app.locale);
            }
            return;
        }
        Loadable::Failed(error) => {
            if !app.network_reachable {
                widgets::empty_state(
                    ui,
                    &palette,
                    Icon::WifiOff,
                    &gettext(app.locale, "You're offline"),
                    &gettext(
                        app.locale,
                        "Spotifast will reconnect automatically when your connection returns.",
                    ),
                );
                return;
            }
            let message = gettext(
                app.locale,
                // Translators: Keep {error} unchanged. It is the original failure detail.
                "Couldn't fetch the lyrics: {error}",
            )
            .replace("{error}", error);
            ui.add_space(8.0);
            theme::text(ui, message, theme::regular(13.0), palette.secondary);
            ui.add_space(8.0);
            if theme::pill_button(ui, &palette, &gettext(app.locale, "Try again"), false).clicked()
            {
                app.request_lyrics();
            }
            return;
        }
        Loadable::Loaded(None) => {
            widgets::empty_state(
                ui,
                &palette,
                Icon::MicVocal,
                &gettext(app.locale, "No lyrics"),
                &gettext(app.locale, "No lyrics found for this track."),
            );
            return;
        }
        Loadable::Loaded(Some(lyrics)) if lyrics.instrumental => {
            widgets::empty_state(
                ui,
                &palette,
                Icon::Music,
                &gettext(app.locale, "Instrumental"),
                &gettext(app.locale, "No timed lyrics for this track."),
            );
            return;
        }
        Loadable::Loaded(Some(lyrics)) => lyrics.clone(),
    };

    let active = lyrics.active_line(now.position_ms);
    let position = lyrics_position(lyrics.synced, active, now.position_ms, now.duration_ms);
    let list = widgets::EdgeList::new(ui, theme::SIDE_PANEL_PADDING);
    let gesture = scroll_gesture(ui, list.room());
    let following = app.lyrics_following && !gesture;
    let follow = following && app.lyrics_line_shown != Some(position);
    // The line being sung is bold and in the accent colour; every other
    // line is quiet, regular text, the same before and after it has been
    // sung. A line takes 220 ms to light up or fade, as in omarchy-lyrics.
    let quiet = palette.text.gamma_multiply(0.45);
    let mut sung_in_view = false;
    let scroll = list.autoscroll(
        ui,
        "lyrics-scroll",
        egui::ScrollArea::vertical().auto_shrink([false, false]),
        egui::Vec2b::new(false, true),
        |ui| {
            let top = ui.cursor().top();
            // Before the first line there is nothing to highlight, so the
            // panel sits at the top rather than wherever it was left.
            if follow && lyrics.synced && active.is_none() {
                let top = ui.cursor().min;
                ui.scroll_to_rect(
                    egui::Rect::from_min_size(top, egui::vec2(1.0, 1.0)),
                    Some(Align::Min),
                );
            }
            ui.add_space(12.0);
            // Where the line being sung and the last line end, for the room
            // the last line needs below it.
            let mut sung_center = None;
            let mut sung_height = 0.0;
            let mut last_bottom = 0.0;
            for (index, line) in lyrics.lines.iter().enumerate() {
                snap_to_pixel(ui, top);
                let is_active = active == Some(index);
                let lit = ui.ctx().animate_bool_with_time(
                    egui::Id::unique("lyric-line").with(index),
                    is_active,
                    crate::motion::seconds(ui.ctx(), LIGHT_UP_SECONDS),
                );
                let color = blend(quiet, palette.accent, lit);
                let font = if lit > 0.5 {
                    theme::bold(LINE_SIZE)
                } else {
                    theme::regular(LINE_SIZE)
                };
                let text = line.text.as_str();
                let sense = if lyrics.synced {
                    Sense::click()
                } else {
                    Sense::hover()
                };
                let next_at = lyrics.lines.get(index + 1).and_then(|line| line.at_ms);
                let sung = sung_galley(
                    ui.painter(),
                    line,
                    next_at,
                    now.position_ms,
                    Words {
                        text,
                        font: font.clone(),
                        wrap_width: ui.available_width(),
                    },
                    Filling {
                        quiet,
                        bright: color,
                        behind: palette.panel,
                    },
                );
                let color = over(color, palette.panel);
                let response = if text.is_empty() && lyrics.synced {
                    music_note(ui, LINE_SIZE, color, sense)
                } else if let Some(galley) = sung {
                    ui.add(egui::Label::new(galley).sense(sense))
                } else if crate::bidi::is_rtl(text) {
                    let galley = crate::bidi::layout(
                        ui.painter(),
                        text,
                        font,
                        color,
                        ui.available_width(),
                        usize::MAX,
                        None,
                    );
                    ui.add(egui::Label::new(galley).sense(sense))
                } else {
                    ui.add(
                        egui::Label::new(egui::RichText::new(text).font(font).color(color))
                            .sense(sense),
                    )
                };
                crate::autoscroll::row(ui, &response);
                let rect = response.rect;
                if is_active {
                    sung_center = Some(rect.center().y);
                    sung_height = rect.height();
                    sung_in_view = ui.clip_rect().intersects(rect);
                }
                last_bottom = rect.bottom();
                if lyrics.synced
                    && response.clicked()
                    && let Some(at_ms) = line.at_ms
                {
                    app.actions.push(Action::Seek(at_ms));
                    app.lyrics_following = true;
                }
                if is_active && follow {
                    show_sung_line(ui, rect, SUNG_LINE_AT, None);
                }
                ui.add_space(LINE_GAP);
            }
            // Words without timing can only be followed by the clock: sit
            // at the part of the text the song is probably at.
            if follow && !lyrics.synced {
                show_unsynced_position(
                    ui,
                    ui.clip_rect().height(),
                    UNSYNCED_END_ROOM,
                    now.position_ms,
                    now.duration_ms,
                    None,
                );
            }
            // Room for the last line to rise to where a sung line sits, only
            // as far as the line being sung still has to rise.
            ui.add_space(end_room(
                ui.clip_rect().height(),
                lyrics.synced,
                sung_height,
                SUNG_LINE_AT,
                content_below_sung_line(sung_center, last_bottom, LINE_GAP),
            ));
        },
    );
    crate::autoscroll::lyrics(ui, scroll.id);
    repaint_while_filling(ui.ctx(), app, &now, &lyrics, active, sung_in_view);
    if scrolled_by_hand(ui, &scroll, gesture) && app.lyrics_following {
        app.actions.push(Action::PauseLyricsFollow);
    }
    // A scroll that moved nothing leaves the line for the next quiet frame
    // to scroll to, and a Sync lyrics click resets it after drawing.
    if !gesture
        && !app
            .actions
            .iter()
            .any(|action| matches!(action, Action::FollowLyrics))
    {
        app.actions.push(Action::LyricsLineShown {
            position,
            fullscreen: false,
        });
    }
}

/// Moves the cursor down to the next whole pixel below `top`, the top of
/// the scrolled lines. egui puts that top on a whole pixel and then nudges
/// it by up to 1/64 point, and snaps each line of text to a pixel on its
/// own. A line that sat half a pixel off the grid flipped between two
/// pixels with that nudge as the panel scrolled, and wiggled against its
/// neighbours. A line on a whole pixel moves with the others.
fn snap_to_pixel(ui: &mut egui::Ui, top: f32) {
    let pixels_per_point = ui.pixels_per_point();
    let at = ui.cursor().top() - top;
    // The hundredth of a pixel absorbs float error, so a line already on
    // the grid stays where it is.
    let snapped = (at * pixels_per_point - 0.01).ceil() / pixels_per_point;
    ui.add_space((snapped - at).max(0.0));
}

/// How long full screen lyrics keep their controls, the player bar and the
/// scroll bar, after the last input.
const CONTROLS_LINGER_SECONDS: f64 = 3.0;
/// How long the player bar takes to slide away or back.
const CONTROLS_SLIDE_SECONDS: f32 = 0.3;

fn controls_id() -> egui::Id {
    egui::Id::unique("fullscreen-lyrics-last-input")
}

/// How much of full screen lyrics' controls shows: 1 while there has been
/// input in the last three seconds, the pointer rests on the player bar, or
/// a menu or popup is open; 0 once they have gone. In between they are
/// sliding or fading. `typed` is [`typed`], read before the shortcuts took
/// their keys.
pub fn fullscreen_controls(app: &App, ctx: &egui::Context, typed: bool) -> f32 {
    let open = egui::Popup::is_any_open(ctx) || app.show_devices;
    controls_shown(ctx, open, typed)
}

/// Whether this frame carries a key or typed text. A shortcut takes its key
/// out of the frame, so this is read before the shortcuts run. Media and
/// volume keys do not count: they work the music through the system's media
/// controls, and pressing one is not reaching for the window.
pub fn typed(ctx: &egui::Context) -> bool {
    ctx.input(|input| {
        input.events.iter().any(|event| match event {
            egui::Event::Key { key, .. } => !media_key(*key),
            egui::Event::Text(_) => true,
            _ => false,
        })
    })
}

/// The keys that play, skip and set the volume. Windows hands them to the
/// focused window as well as to the media controls.
fn media_key(key: egui::Key) -> bool {
    use egui::Key;
    matches!(
        key,
        Key::MediaPlayPause
            | Key::MediaTrackNext
            | Key::MediaTrackPrevious
            | Key::MediaStop
            | Key::AudioVolumeMute
            | Key::AudioVolumeDown
            | Key::AudioVolumeUp
    )
}

/// [`fullscreen_controls`], where `open` says a menu or the device list
/// holds the controls.
fn controls_shown(ctx: &egui::Context, open: bool, typed: bool) -> f32 {
    let now = ctx.input(|input| input.time);
    let moved = ctx.input(|input| {
        input.pointer.delta() != egui::Vec2::ZERO
            || input.pointer.any_down()
            || input.pointer.any_released()
            || input.smooth_scroll_delta != egui::Vec2::ZERO
    });
    let input = typed || moved;
    let viewport = ctx.viewport_rect();
    let bar = Rect::from_min_max(
        pos2(
            viewport.left(),
            viewport.bottom() - theme::PLAYER_BAR_HEIGHT,
        ),
        viewport.max,
    );
    let over_bar = ctx
        .input(|input| input.pointer.hover_pos())
        .is_some_and(|pointer| bar.contains(pointer));
    // The last input and whether the controls showed on the last frame.
    let previous = ctx.data(|data| data.get_temp::<(f64, bool)>(controls_id()));
    // The pointer holds the bar only once it is there to hold: resting where
    // a hidden bar would be does not bring it back.
    let was_shown = previous.is_none_or(|(_, shown)| shown);
    let held = (was_shown && over_bar) || open;
    let last = match previous {
        Some((last, _)) if !input && !held => last,
        _ => now,
    };
    let left = CONTROLS_LINGER_SECONDS - (now - last);
    let shown = left > 0.0;
    ctx.data_mut(|data| data.insert_temp(controls_id(), (last, shown)));
    if shown {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
    ctx.animate_bool_with_time(
        controls_id().with("shown"),
        shown,
        crate::motion::seconds(ctx, CONTROLS_SLIDE_SECONDS),
    )
}

/// How deep full screen lyric lines fade by the view's edges, for words
/// `size` points tall.
fn edge_fade(size: f32) -> f32 {
    size * 2.0
}

/// The room above the first line of full screen lyrics, and the least room
/// below the last, in a view `height` points tall with words `size` points
/// tall. Timed lyrics leave `SUNG_LINE_AT` above the first line; the room the
/// last line needs to rise to the sung line's place is `end_room`'s. Either
/// way the first and last lines stay clear of the edge fades: untimed lyrics
/// have no lit line that shows whole through them.
fn room_around_lyrics(synced: bool, height: f32, size: f32) -> (f32, f32) {
    let fade = edge_fade(size);
    if synced {
        ((height * SUNG_LINE_AT - size).max(fade), fade)
    } else {
        (fade, fade)
    }
}

/// Forget the last input once full screen lyrics close, so they open with
/// their controls showing.
pub fn forget_fullscreen_controls(ctx: &egui::Context) {
    ctx.data_mut(|data| data.remove::<(f64, bool)>(controls_id()));
}

/// Whether full screen lyrics' controls have started to go. The pointer
/// hides from then on, as in a video player: the system's pointer cannot
/// fade, and a drawn one never matches its size.
pub fn fullscreen_controls_idle(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<(f64, bool)>(controls_id()))
        .is_some_and(|(_, shown)| !shown)
}

/// Full screen lyrics over the whole window. The player bar comes and goes
/// over the bottom of it, so the room the layout uses stops above the bar
/// and never moves; `controls` is how much of the bar and the scroll bar
/// shows (see [`fullscreen_controls`]).
pub fn fullscreen(app: &mut App, ui: &mut egui::Ui, controls: f32) {
    egui::CentralPanel::default()
        .frame(Frame::new().fill(theme::Palette::dark().window))
        .show(ui, |ui| {
            // The whole window, edges included, is the view's own.
            let rect = ui.ctx().viewport_rect().union(ui.max_rect());
            let behind = background(app, ui, rect);
            let behind = behind.as_ref();
            let room = Rect::from_min_max(
                rect.min,
                pos2(rect.right(), rect.bottom() - theme::PLAYER_BAR_HEIGHT),
            );
            let top = theme::titlebar_inset(ui.ctx()) + 24.0;
            // Counted in every arrangement, so words that bring the lyrics'
            // column with them fade in too.
            let words = app.lyrics_uri.as_ref().filter(|_| has_words(app));
            let words = words.map(egui::Id::unique).map(|song| (song, song));
            let (words, _) = fade_in(ui, "words", words, WORDS_FADE, 0.0);
            if app.now_playing().is_some() && rect.width() >= COVER_BESIDE_MIN_WIDTH {
                with_cover(app, ui, room, top, controls, behind, words);
                sync_button(app, ui, room, &theme::Palette::dark());
                return;
            }
            let width = fullscreen_content_width(room.width());
            let region = Rect::from_min_max(
                pos2(room.center().x - width / 2.0, room.top() + top),
                pos2(room.center().x + width / 2.0, room.bottom()),
            );
            let mut content = ui.new_child(UiBuilder::new().max_rect(region));
            fullscreen_header(app, &mut content, controls);
            content.add_space(20.0);
            track_heading(app, &mut content);
            content.add_space(16.0);
            content.multiply_opacity(words);
            fullscreen_contents(app, &mut content, room.right(), controls, behind);
            sync_button(app, ui, room, &theme::Palette::dark());
        });
}

/// How long a song's words take to appear in full screen, its title and
/// artists, and the cover's way between its two places, in seconds.
const WORDS_FADE: f32 = 0.4;
const TITLE_FADE: f32 = 0.4;
const COVER_GLIDE: f32 = 0.5;

/// How far a new song's cover and title drift to their place, in points:
/// the large cover's, and the small one's in the narrow heading.
const DRIFT: f32 = 24.0;
const HEADING_DRIFT: f32 = 6.0;

/// How far to the right a new song sets out, of `points`: from the left,
/// so negative, when Previous brought it.
fn drift(app: &App, points: f32) -> f32 {
    if app.travel.back { -points } else { points }
}

/// Whether there are words to follow.
fn has_words(app: &App) -> bool {
    matches!(&app.lyrics, Loadable::Loaded(Some(lyrics)) if !lyrics.instrumental)
}

/// The opacity of what `place` shows, and how far right of its place it is:
/// it fades in from `drift` when it differs from what the place showed a
/// frame ago, but not when the place itself is new. `shown` is the song and
/// its text: one song whose details change, or the same text under another
/// address, is no new song.
fn fade_in(
    ui: &egui::Ui,
    place: &str,
    shown: Option<(egui::Id, egui::Id)>,
    seconds: f32,
    drift: f32,
) -> (f32, f32) {
    let id = egui::Id::unique(("fullscreen-fade", place));
    type Kept = (Option<(egui::Id, egui::Id)>, f64, f32);
    let same = |last: Option<(egui::Id, egui::Id)>| match (last, shown) {
        (Some(last), Some(shown)) => last.0 == shown.0 || last.1 == shown.1,
        (last, shown) => last == shown,
    };
    let (since, drift) = match widgets::kept::<Kept>(ui, id) {
        // The side it came from stays, whatever has happened since.
        Some((last, since, drift)) if same(last) => (since, drift),
        Some(_) if shown.is_some() => (ui.input(|input| input.time), drift),
        _ => (f64::NEG_INFINITY, 0.0),
    };
    widgets::keep(ui, id, (shown, since, drift));
    let progress = widgets::eased_since(ui, since, seconds);
    (progress, drift * (1.0 - progress))
}

/// The opacity of the playing song's title and artists in `place`, and how
/// far right of their place they are.
fn title_fade(ui: &egui::Ui, place: &str, now: &NowPlaying, drift: f32) -> (f32, f32) {
    let text = egui::Id::unique((&now.title, &now.subtitle));
    let shown = (egui::Id::unique(&now.uri), text);
    fade_in(ui, place, Some(shown), TITLE_FADE, drift)
}

/// Where the cover goes, and how far beside the words it was when it set out.
#[derive(Clone, Copy)]
struct Arrangement {
    beside: bool,
    from: f32,
    since: f64,
}

/// Whether the cover belongs beside the words, and how far it has come from
/// the middle, 0, to there, 1. While lyrics load it stays where the last
/// song had it, so a song like the last one never moves it.
fn arrangement(app: &App, ui: &egui::Ui, stands_in: bool) -> (bool, f32) {
    let id = egui::Id::unique("fullscreen-arrangement");
    let last = widgets::kept::<Arrangement>(ui, id);
    let beside = if matches!(app.lyrics, Loadable::NotLoaded | Loadable::Loading) {
        last.is_some_and(|last| last.beside)
    } else {
        cover_beside(has_words(app), last.map(|last| last.beside), stands_in)
    };
    let place = |beside: bool| if beside { 1.0 } else { 0.0 };
    let share = |at: &Arrangement| {
        let progress = widgets::eased_since(ui, at.since, COVER_GLIDE);
        egui::lerp(at.from..=place(at.beside), progress)
    };
    let mut at = last.unwrap_or(Arrangement {
        beside,
        from: place(beside),
        since: f64::NEG_INFINITY,
    });
    if at.beside != beside {
        at = Arrangement {
            beside,
            from: share(&at),
            since: ui.input(|input| input.time),
        };
    }
    widgets::keep(ui, id, at);
    (beside, share(&at))
}

/// The key of the large cover in full screen, for [`widgets::fullscreen_cover`].
const COVER_KEY: &str = "fullscreen-lyrics";

/// Whether the large cover sits beside the lyrics: when there are `words`,
/// except that while the last song's cover `stands_in` for the new one's it
/// keeps the place it `held`.
fn cover_beside(words: bool, held: Option<bool>, stands_in: bool) -> bool {
    match held {
        Some(held) if stands_in => held,
        _ => words,
    }
}

/// The widest the lyrics get beside the cover, so lines stay easy to read:
/// at the largest size, about forty characters.
const LYRICS_BESIDE_WIDTH: f32 = 960.0;

/// The narrowest window that shows the cover beside the lyrics; narrower
/// ones keep a single column with a small cover in the heading.
const COVER_BESIDE_MIN_WIDTH: f32 = 900.0;

/// Full screen with the cover large: beside the lyrics when there are
/// words to follow, and alone in the middle when there are none, a calm
/// view of what is playing. It glides from one to the other. `words` is the
/// opacity of the lyrics.
fn with_cover(
    app: &mut App,
    ui: &mut egui::Ui,
    rect: Rect,
    top: f32,
    controls: f32,
    behind: Option<&Behind>,
    words: f32,
) {
    let outer = Rect::from_min_max(
        pos2(rect.left() + 48.0, rect.top() + top),
        pos2(rect.right() - 48.0, rect.bottom() - 40.0),
    );
    let mut header = ui.new_child(UiBuilder::new().max_rect(outer));
    fullscreen_header(app, &mut header, controls);
    let below = Rect::from_min_max(
        pos2(outer.left(), header.min_rect().bottom() + 24.0),
        outer.max,
    );
    // The cover keeps to the middle of what shows: as the player bar slides
    // away it glides down by half the bar, and back as the bar returns. The
    // lyrics keep their place.
    let glide = theme::PLAYER_BAR_HEIGHT * (1.0 - controls.clamp(0.0, 1.0)) / 2.0;
    // The queue docks right while its flag is on, in both arrangements.
    // Without it the room below is untouched, preserving the stock layout.
    let gap = 64.0;
    let queue_width = if app.show_queue_panel {
        // Shared with the side panel's persisted width; the column's drag
        // strip below writes the same field.
        app.settings.queue_width.clamp(
            super::queue::FULLSCREEN_COLUMN_MIN,
            super::queue::FULLSCREEN_COLUMN_MAX,
        )
    } else {
        0.0
    };
    let queue_gap = if app.show_queue_panel { gap } else { 0.0 };
    let lyrics_end = below.right() - queue_width - queue_gap;
    if app.show_queue_panel {
        let queue_rect = Rect::from_min_max(
            pos2(below.right() - queue_width, below.top()),
            pos2(below.right(), below.bottom()),
        );
        let mut queue_ui = ui.new_child(UiBuilder::new().max_rect(queue_rect));
        super::queue::fullscreen_column(app, &mut queue_ui, controls);
    }
    let (beside_words, lyrics) = if app.show_queue_panel {
        // The cover docks left; the lyrics take the middle that remains.
        let room = lyrics_end - below.left();
        let side = (room * 0.42).min(below.height() - 90.0).clamp(160.0, 520.0);
        let column = Rect::from_min_size(
            pos2(below.left(), below.center().y - (side + 90.0) / 2.0),
            vec2(side, side + 90.0),
        );
        let lyrics_avail = lyrics_end - column.right() - gap;
        let lyrics_width = lyrics_avail.clamp(80.0, LYRICS_BESIDE_WIDTH);
        // Centre the block between the cover and the queue when there is
        // room to spare; it hugs the cover on narrow windows.
        let lyrics_x = column.right() + gap + (lyrics_avail - lyrics_width).max(0.0) / 2.0;
        let lyrics = Rect::from_min_max(
            pos2(lyrics_x, below.top()),
            pos2(lyrics_x + lyrics_width, below.bottom()),
        );
        (column, lyrics)
    } else {
        // The cover and the lyrics are one group, centred in the window.
        let side = (below.width() * 0.38)
            .min(below.height() - 90.0)
            .clamp(200.0, 520.0);
        let lyrics_width = (below.width() - side - gap).min(LYRICS_BESIDE_WIDTH);
        let left = below.center().x - (side + gap + lyrics_width) / 2.0;
        let column = Rect::from_min_size(
            pos2(left, below.center().y - (side + 90.0) / 2.0),
            vec2(side, side + 90.0),
        );
        let lyrics = Rect::from_min_max(
            pos2(column.right() + gap, below.top()),
            pos2(column.right() + gap + lyrics_width, below.bottom()),
        );
        (column, lyrics)
    };
    let span = Rect::from_min_max(
        pos2(below.left(), below.top()),
        pos2(lyrics_end, below.bottom()),
    );
    // Without the queue the span is the whole room, matching the stock
    // centred cover exactly.
    let min_side = if app.show_queue_panel { 160.0 } else { 200.0 };
    let side = (span.height() - 140.0)
        .min(span.width() * 0.5)
        .clamp(min_side, 560.0);
    let centred = Rect::from_center_size(span.center(), vec2(side, side + 90.0));
    // Only the way between the two places is eased, so a resized window or
    // queue moves the cover at once.
    let url = app
        .now_playing()
        .and_then(|now| now.art_url.or(now.art_small));
    let stands_in =
        widgets::playing_cover_stands_in(ui, app.backend.art(), COVER_KEY, url.as_deref());
    let (beside, share) = arrangement(app, ui, stands_in);
    let column = centred
        .lerp_towards(&beside_words, share)
        .translate(vec2(0.0, glide));
    let resting = if beside { beside_words } else { centred };
    // The text changes its alignment halfway, where it has faded away.
    let opacity = (share * 2.0 - 1.0).abs();
    let align = if share < 0.5 {
        Align::Center
    } else {
        Align::Min
    };
    big_cover(app, ui, column, resting.width(), align, opacity);
    widgets::settle_playing_cover(ui, app.backend.art(), url.as_deref(), stands_in);
    if beside {
        let mut content = ui.new_child(UiBuilder::new().max_rect(lyrics));
        // The words wait until the cover, drift and all, has left their
        // place, and are whole once it is in its own.
        let clear = egui::remap_clamp(
            lyrics.left() - column.right(),
            DRIFT..=lyrics.left() - beside_words.right(),
            0.0..=1.0,
        );
        content.multiply_opacity(words * clear);
        let right = if app.show_queue_panel {
            lyrics_end
        } else {
            rect.right()
        };
        fullscreen_contents(app, &mut content, right, controls, behind);
    } else {
        // Nothing else draws here after this, so the rest of the view can
        // wait for the text to be centred.
        ui.multiply_opacity(if share < 0.5 { opacity } else { 0.0 });
        // Why there are no words, quietly, under the song, or that they
        // are still being fetched. It fades with the player bar, leaving
        // the song alone; a failure keeps its Try again in view.
        let fade = if matches!(app.lyrics, Loadable::Failed(_)) {
            1.0
        } else {
            controls.clamp(0.0, 1.0)
        };
        let (heading, detail) = match &app.lyrics {
            Loadable::Loaded(Some(lyrics)) if lyrics.instrumental => (
                gettext(app.locale, "Instrumental"),
                gettext(app.locale, "No timed lyrics for this track."),
            ),
            Loadable::Loaded(None) => (
                gettext(app.locale, "No lyrics"),
                gettext(app.locale, "No lyrics found for this track."),
            ),
            Loadable::Failed(error) => (
                gettext(
                    app.locale,
                    // Translators: Keep {error} unchanged. It is the original failure detail.
                    "Couldn't fetch the lyrics: {error}",
                )
                .replace("{error}", error)
                .into(),
                Default::default(),
            ),
            // Words held back while the last song's cover stands in are
            // still on their way to the view.
            Loadable::NotLoaded | Loadable::Loading | Loadable::Loaded(Some(_)) => {
                (gettext(app.locale, "Loading…"), Default::default())
            }
        };
        let heading = ui.painter().text(
            pos2(column.center().x, column.bottom() + 8.0),
            egui::Align2::CENTER_TOP,
            heading,
            theme::semibold(13.0),
            Color32::from_gray(200).gamma_multiply(fade),
        );
        if matches!(app.lyrics, Loadable::Failed(_)) {
            let retry = Rect::from_center_size(
                pos2(column.center().x, heading.bottom() + 24.0),
                vec2(column.width(), 32.0),
            );
            let mut retry_ui = ui.new_child(
                UiBuilder::new()
                    .max_rect(retry)
                    .layout(Layout::top_down(Align::Center)),
            );
            let label = gettext(app.locale, "Try again");
            if theme::pill_button(&mut retry_ui, &theme::Palette::dark(), &label, false).clicked() {
                app.actions.push(Action::RetryLyrics);
            }
            return;
        }
        ui.painter().text(
            pos2(column.center().x, heading.bottom() + 4.0),
            egui::Align2::CENTER_TOP,
            detail,
            theme::regular(13.0),
            Color32::from_gray(170).gamma_multiply(fade),
        );
    }
}

/// The playing song's cover filling the top of `column`, with its title and
/// artists beneath at `opacity`, aligned to its left edge or centred.
/// `resting` is the cover's side once it stops moving.
fn big_cover(
    app: &mut App,
    ui: &mut egui::Ui,
    column: Rect,
    resting: f32,
    align: Align,
    opacity: f32,
) {
    let Some(now) = app.now_playing() else {
        return;
    };
    let side = column.width();
    let cover = Rect::from_min_size(column.min, vec2(side, side));
    let radius = 10.0;
    let drift = drift(app, DRIFT);
    ui.painter().add(
        egui::epaint::Shadow {
            offset: [0, 18],
            blur: 48,
            spread: 0,
            color: Color32::from_black_alpha(140),
        }
        .as_shape(cover, radius),
    );
    widgets::fullscreen_cover(
        ui,
        app.backend.art(),
        now.art_url.as_deref().or(now.art_small.as_deref()),
        widgets::FullscreenCover {
            key: COVER_KEY,
            song: egui::Id::unique(&now.uri),
            rect: cover,
            resting: vec2(resting, resting),
            radius,
            drift,
        },
    );
    let words = Rect::from_min_max(pos2(column.left(), cover.bottom() + 18.0), column.max);
    let (shown, offset) = title_fade(ui, "beside", &now, drift);
    let mut text = ui.new_child(
        UiBuilder::new()
            .max_rect(words.translate(vec2(offset, 0.0)))
            .layout(Layout::top_down(align)),
    );
    text.spacing_mut().item_spacing.y = 4.0;
    // Room for the drift, so the column's edge does not cut the text.
    let clip = words.expand2(vec2(offset.abs(), 0.0));
    text.set_clip_rect(clip.intersect(ui.clip_rect()));
    text.multiply_opacity(opacity * shown);
    clickable_track_text(
        app,
        &mut text,
        &now,
        (theme::semibold(22.0), Color32::WHITE),
        theme::regular(14.0),
        Color32::from_gray(225),
        align,
    );
}

/// The playing song's title and artists under the cover, clickable as on
/// the player bar: the title opens the album (or the show, for a podcast),
/// an artist opens their page. The labels keep the sizes and colours the
/// view already had; the hover underline is the only sign they are links.
pub(super) fn clickable_track_text(
    app: &mut App,
    ui: &mut egui::Ui,
    now: &NowPlaying,
    (title_font, title_color): (egui::FontId, Color32),
    subtitle_font: egui::FontId,
    subtitle_color: Color32,
    align: Align,
) {
    // A title with nowhere to go reads as plain text: only a real
    // destination earns the link's underline, as with the artists below.
    let title = if now.album_id.is_some() || now.show_id.is_some() {
        theme::link(ui, &now.title, title_font, title_color)
    } else {
        theme::text(ui, &now.title, title_font, title_color)
    };
    if title.clicked() {
        if let Some(id) = &now.album_id {
            app.actions.push(Action::Open(Page::Album(id.clone())));
        } else if let Some(id) = &now.show_id {
            app.actions.push(Action::Open(Page::Show(id.clone())));
        }
    }
    if now.artists.is_empty() {
        // An episode: the line under the title is the show's name.
        let response = if now.show_id.is_some() {
            theme::link(ui, &now.subtitle, subtitle_font, subtitle_color)
        } else {
            theme::text(ui, &now.subtitle, subtitle_font, subtitle_color)
        };
        if response.clicked()
            && let Some(id) = &now.show_id
        {
            app.actions.push(Action::Open(Page::Show(id.clone())));
        }
    } else {
        // egui lays a row out from its left edge whatever the row's main
        // alignment says, so centring the names where the column centres
        // its words takes a row measured first, handed a rect of its own
        // width. The height is measured too: an unbounded rect would show
        // up unbounded in the screen-reader tree.
        let measure = |text: &str| {
            ui.painter()
                .layout_no_wrap(text.to_owned(), subtitle_font.clone(), subtitle_color)
                .size()
        };
        let mut size = egui::Vec2::ZERO;
        for (index, artist) in now.artists.iter().enumerate() {
            if index > 0 {
                size.x += measure(", ").x;
            }
            let measured = measure(&artist.name);
            size.x += measured.x;
            size.y = size.y.max(measured.y);
        }
        let width = size.x.min(ui.available_width());
        let left = match align {
            Align::Center => ui.cursor().min.x + (ui.available_width() - width) / 2.0,
            _ => ui.cursor().min.x,
        };
        let mut row = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_size(
                    pos2(left, ui.cursor().min.y),
                    vec2(width, size.y),
                ))
                .layout(Layout::left_to_right(Align::Center)),
        );
        row.spacing_mut().item_spacing.x = 0.0;
        for (index, artist) in now.artists.iter().enumerate() {
            if index > 0 {
                theme::text(&mut row, ", ", subtitle_font.clone(), subtitle_color);
            }
            let response = if artist.id.is_some() {
                theme::link(
                    &mut row,
                    &artist.name,
                    subtitle_font.clone(),
                    subtitle_color,
                )
            } else {
                theme::text(
                    &mut row,
                    &artist.name,
                    subtitle_font.clone(),
                    subtitle_color,
                )
            };
            if response.clicked()
                && let Some(id) = &artist.id
            {
                app.actions.push(Action::Open(Page::Artist(id.clone())));
            }
        }
        ui.advance_cursor_after_rect(row.min_rect());
    }
}

fn fullscreen_content_width(viewport_width: f32) -> f32 {
    let available = (viewport_width - 48.0).max(0.0);
    (viewport_width * 0.72).clamp(400.0, 960.0).min(available)
}

fn preferred_backdrop_art(small: Option<String>, large: Option<String>) -> Option<String> {
    small.or(large)
}

/// How bright the brightest of the picture may stay behind the words, so a
/// white preset reads like the dimmed art does.
const BACKDROP_GLOW: f32 = 0.2;
/// The dimming's limits: even a dark preset's sparks stay this far under the
/// white of the words, and a bright one is never lost altogether.
const BACKDROP_DIM: std::ops::RangeInclusive<f32> = 0.2..=0.32;

/// How much of the picture's brightness to keep, for one this bright.
fn backdrop_dim(glow: f32) -> f32 {
    (BACKDROP_GLOW / glow.max(0.01)).clamp(*BACKDROP_DIM.start(), *BACKDROP_DIM.end())
}

/// MilkDrop filling `rect`, dimmed so the words stay clear whatever it draws.
/// `false` leaves the art: there is no picture yet, or none to be had.
#[cfg(feature = "milkdrop")]
fn milkdrop_backdrop(app: &mut App, ui: &mut egui::Ui, rect: Rect) -> bool {
    use crate::milkdrop::pane::{Picture, UV};
    if !app.milkdrop_behind_lyrics() {
        return false;
    }
    let ctx = ui.ctx().clone();
    let pixels = rect.size() * ctx.pixels_per_point();
    let picture = app.milkdrop_picture(&ctx, [pixels.x, pixels.y]);
    let Picture::Frame(texture) = picture else {
        if picture == Picture::Waiting {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        } else {
            // No MilkDrop to be had: as if the art was never clicked.
            app.actions.push(Action::LeaveImmersive);
        }
        return false;
    };
    app.immersive_arrived();
    let dim = ctx.animate_value_with_time(
        egui::Id::unique("lyrics-backdrop-dim"),
        backdrop_dim(app.milkdrop_glow()),
        crate::motion::seconds(&ctx, 0.5),
    );
    let tint = Color32::from_gray((dim * 255.0).round() as u8);
    ui.painter()
        .with_clip_rect(rect)
        .image(texture, rect, UV, tint);
    if app.now_playing().is_some_and(|now| now.playing) {
        theme::visualiser_frame(&ctx, Some(app.milkdrop_pane_fps()));
    }
    true
}

/// MilkDrop alone, edge to edge and at full brightness, under the root of the
/// window so that the player bar comes and goes over it without resizing it.
/// Returns whether the controls show.
#[cfg(feature = "milkdrop")]
pub fn immersive(app: &mut App, ui: &mut egui::Ui) -> bool {
    use crate::milkdrop::pane::{Picture, UV};
    let ctx = ui.ctx().clone();
    let rect = ctx.viewport_rect();
    ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
    let pixels = rect.size() * ctx.pixels_per_point();
    match app.milkdrop_picture(&ctx, [pixels.x, pixels.y]) {
        Picture::Frame(texture) => {
            ui.painter().image(texture, rect, UV, Color32::WHITE);
        }
        Picture::Waiting => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
        Picture::None => app.actions.push(Action::LeaveImmersive),
    }
    if app.now_playing().is_some_and(|now| now.playing) {
        theme::visualiser_frame(&ctx, Some(app.milkdrop_pane_fps()));
    }
    let moved = ctx.input(|input| input.pointer.delta() != egui::Vec2::ZERO);
    let now = ctx.input(|input| input.time);
    let left = app.immersive_controls(moved, now);
    match left {
        Some(left) => ctx.request_repaint_after(std::time::Duration::from_secs_f64(left)),
        None => ctx.set_cursor_icon(egui::CursorIcon::None),
    }
    left.is_some()
}

/// Everything in immersive mode that is not a control: any click there brings
/// the view back.
#[cfg(feature = "milkdrop")]
pub fn immersive_click(app: &mut App, ui: &mut egui::Ui) {
    egui::CentralPanel::default()
        .frame(Frame::new())
        .show(ui, |ui| {
            let rect = ui.max_rect();
            if ui
                .interact(rect, ui.scope_id().with("immersive"), Sense::click())
                .clicked()
            {
                app.actions.push(Action::LeaveImmersive);
            }
        });
}

/// Paints the backdrop over `rect` and returns what it painted. `None` where
/// that is not known: MilkDrop draws a new picture every frame, and a cover
/// with see-through parts shows the window through them.
fn background(app: &mut App, ui: &mut egui::Ui, rect: Rect) -> Option<Behind> {
    theme::apply_local(ui, &theme::Palette::dark());
    #[cfg(feature = "milkdrop")]
    if milkdrop_backdrop(app, ui, rect) {
        app.lyrics_backdrop.end_fade();
        return None;
    }
    if app.neutral_black() {
        app.lyrics_backdrop.end_fade();
        widgets::paint_vertical_gradient(ui, rect, app.palette.surface_active, app.palette.window);
        return None;
    }
    let art = app
        .now_playing()
        .and_then(|now| preferred_backdrop_art(now.art_small, now.art_url));
    let painter = ui.painter().with_clip_rect(rect);
    let image = app
        .lyrics_backdrop
        .texture(ui.ctx(), app.backend.art(), art.as_deref())
        .map(|texture| (texture.id(), texture.resolution_vec2()));
    // Art that fills its picture is one layer the size of the window, already
    // as dark as it ends up. The art, a veil and a gradient were three, and
    // every frame draws them all again, whatever small thing moved.
    let (tint, veil) = backdrop_layers(image.map(|_| app.lyrics_backdrop.is_opaque()));
    if let (Some((texture, size)), Some(tint)) = (image, tint) {
        let uv = cover_uv(rect.size(), size);
        let tint = tint.map(Color32::from_gray);
        // A new song's picture fades in over the last one, which stays whole
        // beneath it: two half clear ones would let the dark window through.
        let mut shown = 1.0;
        if let Some((last, progress)) = app.lyrics_backdrop.fading_from(ui.ctx()) {
            let uv = cover_uv(rect.size(), last.resolution_vec2());
            painter.add(shaded_image(last.id(), rect, uv, tint));
            shown = progress;
        }
        let tint = tint.map(|tint| tint.gamma_multiply(shown));
        painter.add(shaded_image(texture, rect, uv, tint));
    }
    if let Some(veil) = veil {
        let [top, bottom] = veil.map(Color32::from_black_alpha);
        painter.add(widgets::vertical_gradient(rect, top, bottom));
    }
    let kept = |shade: u8| f32::from(shade) / 255.0;
    match (image, tint, veil) {
        (Some((_, size)), Some(tint), None) => Some(Behind {
            rect,
            art: Some((
                app.lyrics_backdrop.picture()?.clone(),
                cover_uv(rect.size(), size),
            )),
            light: tint.map(kept),
        }),
        (None, _, Some(veil)) => Some(Behind {
            rect,
            art: None,
            light: veil.map(|black| 1.0 - kept(black)),
        }),
        _ => None,
    }
}

/// How much of its light the backdrop keeps at the top of the view and at
/// the bottom. It darkens downwards, so the words and the player bar read
/// over any cover.
const BACKDROP_LIGHT: [f32; 2] = [135.0 / 255.0, 135.0 / 255.0 * 160.0 / 255.0];

/// The tint of the blurred art before anything darkens it.
const BACKDROP_ART: u8 = 180;

/// What the backdrop paints, each as its shade at the top and at the bottom
/// of the view: the tint of the blurred art, and black over the whole view.
///
/// `art` is whether the art fills its whole picture, `None` while there is
/// no art. Art that does is tinted as dark as the black would make it and
/// needs no black: one layer the size of the window instead of two. A cover
/// with see-through parts shows the window through them, which only the
/// black darkens, so it keeps its own tint and the black over it. Without
/// art the black lies over the bare window.
fn backdrop_layers(art: Option<bool>) -> (Option<[u8; 2]>, Option<[u8; 2]>) {
    let black = BACKDROP_LIGHT.map(|light| (255.0 * (1.0 - light)).round() as u8);
    match art {
        Some(true) => {
            let tint = |light: f32| (f32::from(BACKDROP_ART) * light).round() as u8;
            (Some(BACKDROP_LIGHT.map(tint)), None)
        }
        Some(false) => (Some([BACKDROP_ART; 2]), Some(black)),
        None => (None, Some(black)),
    }
}

/// `texture` over `rect`, cut to `uv` and tinted from `top` down to `bottom`.
fn shaded_image(
    texture: egui::TextureId,
    rect: Rect,
    uv: Rect,
    [top, bottom]: [Color32; 2],
) -> egui::Shape {
    let mut mesh = egui::Mesh::with_texture(texture);
    for (pos, uv, color) in [
        (rect.left_top(), uv.left_top(), top),
        (rect.right_top(), uv.right_top(), top),
        (rect.right_bottom(), uv.right_bottom(), bottom),
        (rect.left_bottom(), uv.left_bottom(), bottom),
    ] {
        mesh.vertices.push(egui::epaint::Vertex { pos, uv, color });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    egui::Shape::mesh(mesh)
}

fn cover_uv(view: egui::Vec2, image: egui::Vec2) -> Rect {
    let ratio = (view.x / view.y.max(1.0)) / (image.x / image.y.max(1.0));
    let size = if ratio > 1.0 {
        vec2(1.0, 1.0 / ratio)
    } else {
        vec2(ratio, 1.0)
    };
    Rect::from_center_size(pos2(0.5, 0.5), size)
}

/// The view's title and its buttons. The title and the button that leaves
/// full screen fade with the player bar (`controls`, see
/// [`fullscreen_controls`]), so only the words stay once the controls have
/// gone.
fn fullscreen_header(app: &mut App, ui: &mut egui::Ui, controls: f32) {
    let palette = theme::Palette::dark();
    let faded = palette.text.gamma_multiply(controls.clamp(0.0, 1.0));
    ui.horizontal(|ui| {
        theme::text(ui, gettext(app.locale, "Lyrics"), theme::bold(18.0), faded);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme::icon_button(
                ui,
                Icon::Shrink,
                18.0,
                faded,
                faded,
                &gettext(app.locale, "Leave full screen (Esc)"),
            )
            .clicked()
            {
                app.actions.push(Action::SetLyricsFullscreen(false));
            }
            #[cfg(feature = "milkdrop")]
            let lit = if app.milkdrop_behind_lyrics() {
                palette.accent.gamma_multiply(controls.clamp(0.0, 1.0))
            } else {
                faded
            };
            #[cfg(feature = "milkdrop")]
            if app.visualizers_available()
                && theme::icon_button(
                    ui,
                    Icon::AudioLines,
                    18.0,
                    lit,
                    lit,
                    &gettext(app.locale, "Toggle MilkDrop background (V)"),
                )
                .clicked()
            {
                app.actions.push(Action::ToggleLyricsMilkdrop);
            }
        });
    });
}

/// Sync lyrics picks timed lyrics back up after scrolling by hand. Untimed
/// lyrics have no playing line to return to, so they get no button.
fn sync_button(app: &mut App, ui: &mut egui::Ui, room: Rect, palette: &theme::Palette) {
    if app.lyrics_following
        || !matches!(
            &app.lyrics,
            Loadable::Loaded(Some(lyrics)) if lyrics.synced && !lyrics.instrumental
        )
    {
        return;
    }
    let mut button = ui.new_child(
        UiBuilder::new()
            .max_rect(room.shrink2(vec2(0.0, 8.0)))
            .layout(Layout::bottom_up(Align::Center)),
    );
    if theme::pill_button(
        &mut button,
        palette,
        &gettext(app.locale, "Sync lyrics"),
        true,
    )
    .clicked()
    {
        app.actions.push(Action::FollowLyrics);
    }
}

fn scroll_gesture(ui: &egui::Ui, viewport: Rect) -> bool {
    ui.rect_contains_pointer(viewport)
        && ui.input(|input| {
            input.smooth_scroll_delta.y != 0.0
                || (input.pointer.primary_down() && input.pointer.delta().y != 0.0)
        })
}

/// A press beside the words lands on the scrollbar or its clearance. A
/// press on the scrollbar's track moves the view before the pointer moves.
fn pressed_beside_text(ui: &egui::Ui, viewport: Rect, text_right: f32) -> bool {
    ui.rect_contains_pointer(viewport)
        && ui.input(|input| {
            input.pointer.primary_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| pos.x > text_right)
        })
}

/// `area`, laid out at `offset` when there is one.
fn starting_at(area: egui::ScrollArea, offset: Option<egui::Vec2>) -> egui::ScrollArea {
    match offset {
        Some(offset) => area.scroll_offset(offset),
        None => area,
    }
}

fn scrolled_by_hand(
    ui: &egui::Ui,
    scroll: &egui::scroll_area::ScrollAreaOutput<()>,
    gesture: bool,
) -> bool {
    let offset = scroll.state.clamped_offset().y;
    let previous = ui.data_mut(|data| {
        let last = data.get_temp_mut_or_default::<f32>(scroll.id.with("last-offset"));
        std::mem::replace(last, offset)
    });
    gesture && (offset - previous).abs() > f32::EPSILON
}

/// The narrow full-screen heading: the cover at 52 points with its title and
/// artists beside it, clickable like the wide view's, above the words.
fn track_heading(app: &mut App, ui: &mut egui::Ui) {
    if let Some(now) = app.now_playing() {
        ui.horizontal(|ui| {
            let size = 52.0;
            let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
            let drift = drift(app, HEADING_DRIFT);
            widgets::fullscreen_cover(
                ui,
                app.backend.art(),
                app.small_art(&now, size),
                widgets::FullscreenCover {
                    key: "heading",
                    song: egui::Id::unique(&now.uri),
                    rect,
                    resting: rect.size(),
                    radius: 4.0,
                    drift,
                },
            );
            let (shown, offset) = title_fade(ui, "heading", &now, drift);
            let text = ui.available_rect_before_wrap();
            let text = UiBuilder::new()
                .max_rect(text.translate(vec2(offset, 0.0)))
                .layout(Layout::top_down(Align::Min));
            let mut text = ui.new_child(text);
            text.multiply_opacity(shown);
            clickable_track_text(
                app,
                &mut text,
                &now,
                (theme::semibold(22.0), Color32::WHITE),
                theme::regular(13.0),
                Color32::from_gray(235),
                Align::Min,
            );
            // The room it takes is that of its place, so the words below
            // are not laid out wider while it drifts.
            ui.advance_cursor_after_rect(text.min_rect().translate(vec2(-offset, 0.0)));
        });
    }
}

/// The words in `ui`'s column. Their scroll area runs on to `scroll_right`,
/// so its bar sits at the window's edge, or the queue's, rather than in the
/// space beside the words; it shows as much as the player bar does.
fn fullscreen_contents(
    app: &mut App,
    ui: &mut egui::Ui,
    scroll_right: f32,
    controls: f32,
    behind: Option<&Behind>,
) {
    let palette = theme::Palette::dark();
    let Some(now) = app.now_playing() else {
        widgets::empty_state(
            ui,
            &palette,
            Icon::MicVocal,
            &gettext(app.locale, "Nothing playing"),
            &gettext(app.locale, "Play a song to see its lyrics."),
        );
        return;
    };
    let lyrics = match &app.lyrics {
        Loadable::NotLoaded | Loadable::Loading => {
            widgets::loading_row(ui, &palette, app.locale);
            return;
        }
        Loadable::Failed(error) => {
            let message = gettext(
                app.locale,
                // Translators: Keep {error} unchanged. It is the original failure detail.
                "Couldn't fetch the lyrics: {error}",
            )
            .replace("{error}", error);
            ui.add_space(8.0);
            theme::text(ui, message, theme::regular(13.0), palette.text);
            ui.add_space(8.0);
            if theme::pill_button(ui, &palette, &gettext(app.locale, "Try again"), false).clicked()
            {
                app.actions.push(Action::RetryLyrics);
            }
            return;
        }
        // Saying there are no words fades with the player bar, as the
        // cover's note does.
        Loadable::Loaded(None) => {
            ui.multiply_opacity(controls.clamp(0.0, 1.0));
            widgets::empty_state(
                ui,
                &palette,
                Icon::MicVocal,
                &gettext(app.locale, "No lyrics"),
                &gettext(app.locale, "No lyrics found for this track."),
            );
            return;
        }
        Loadable::Loaded(Some(lyrics)) if lyrics.instrumental => {
            ui.multiply_opacity(controls.clamp(0.0, 1.0));
            widgets::empty_state(
                ui,
                &palette,
                Icon::Music,
                &gettext(app.locale, "Instrumental"),
                &gettext(app.locale, "No timed lyrics for this track."),
            );
            return;
        }
        Loadable::Loaded(Some(lyrics)) => lyrics.clone(),
    };

    let active = lyrics.active_line(now.position_ms);
    let position = lyrics_position(lyrics.synced, active, now.position_ms, now.duration_ms);
    let column_rect = ui.available_rect_before_wrap();
    let viewport = Rect::from_min_max(
        column_rect.min,
        pos2(scroll_right.max(column_rect.right()), column_rect.bottom()),
    );
    // Keep the text clear of the scrollbar even when it expands on hover.
    // The full viewport still takes scroll input all the way to its edge.
    let scroll = ui.spacing().scroll;
    let scrollbar_gutter =
        scroll.bar_width.max(scroll.floating_width) + scroll.bar_outer_margin + 6.0;
    let scrollbar_right = viewport.right().min(ui.clip_rect().right());
    let text_right = column_rect.right().min(scrollbar_right - scrollbar_gutter);
    let column = text_right - column_rect.left();
    if column <= 0.0 {
        return;
    }
    let mut ui = ui.new_child(UiBuilder::new().max_rect(viewport));
    let ui = &mut ui;
    let manual_scroll =
        scroll_gesture(ui, viewport) || pressed_beside_text(ui, viewport, text_right);
    let layout = vec2(column, viewport.height());
    let layout_changed = !manual_scroll
        && ui.data_mut(|data| {
            let previous = data.get_temp_mut_or_insert_with(
                ui.make_persistent_id("fullscreen-lyrics-layout"),
                || layout,
            );
            std::mem::replace(previous, layout) != layout
        });
    // A Follow click resets the remembered line after drawing. Other frames
    // record the shown line before any line-click action restores following,
    // except a scroll that moved nothing: the next quiet frame scrolls to it.
    if !manual_scroll
        && !app
            .actions
            .iter()
            .any(|action| matches!(action, Action::FollowLyrics))
    {
        app.actions.push(Action::LyricsLineShown {
            position,
            fullscreen: true,
        });
    }
    let following = app.lyrics_following && !manual_scroll;
    // The same song line can move by several rows when the queue changes
    // the wrap width. Reposition it before presenting the new layout: the
    // line being sung stays where it was last drawn, even part way through
    // a scroll, and the next pass lets it glide to where it belongs. Its
    // middle is kept, as that is what rests at the sung position, so a
    // line that rewraps onto fewer rows does not hop.
    let realign = following && layout_changed;
    let sung_id = ui.make_persistent_id(("fullscreen-lyrics-sung", &now.uri));
    let refollow_id = ui.make_persistent_id("fullscreen-lyrics-refollow");
    // Only a line already on show has a place to keep; entering full
    // screen forgets the shown line, so an old place is never reused.
    let anchor = ui
        .data(|data| data.get_temp::<(usize, f32)>(sung_id))
        .filter(|(line, _)| {
            realign && active == Some(*line) && app.lyrics_line_shown == Some(position)
        })
        .map(|(_, middle)| middle);
    let refollow = ui
        .data_mut(|data| data.remove_temp::<bool>(refollow_id))
        .unwrap_or(false);
    let follow = following
        && anchor.is_none()
        && (realign || refollow || app.lyrics_line_shown != Some(position));
    let mut sung = None;
    // The offset the lines are laid out at this pass. egui may clamp the
    // offset it hands back to content that got shorter, so realigning
    // works from this one.
    let mut laid_out_at = 0.0;
    // The offset a realignment on the pass before keeps.
    let realigned_id = ui.make_persistent_id(("fullscreen-lyrics-realigned", &now.uri));
    let realigned = ui.data_mut(|data| data.remove_temp::<egui::Vec2>(realigned_id));
    let animation = crate::motion::scroll(ui.ctx(), 0.45);
    let size = (column * 0.046).clamp(28.0, 44.0);
    // The line being sung takes the theme's accent, though the view is
    // always dark, and grows; each line keeps the rows it takes at its full
    // size all along, so growing can't rewrap its words.
    // A line takes 300 ms to light up or fade.
    // A moving picture asks more of the quiet lines than a still one.
    let quiet = palette
        .text
        .gamma_multiply(if app.milkdrop_behind_lyrics() {
            0.62
        } else {
            0.42
        });
    let scroll = &mut ui.spacing_mut().scroll;
    scroll.fade.strength = 0.0;
    // The bar shows with the player bar, still lighting up under the pointer.
    scroll.dormant_handle_opacity = scroll.active_handle_opacity * controls;
    scroll.active_handle_opacity *= controls;
    scroll.interact_handle_opacity *= controls;
    let mut sung_in_view = false;
    let output = starting_at(egui::ScrollArea::vertical(), realigned)
        .id_salt(("fullscreen-lyrics-scroll", &now.uri))
        .auto_shrink([false, false])
        .animated(!realign)
        .show_viewport(ui, |ui, shown| {
            laid_out_at = shown.top();
            ui.set_max_width(column);
            let top = ui.cursor().top();
            // Before the first line there is nothing to highlight, so the
            // panel sits at the top rather than wherever it was left.
            if follow && lyrics.synced && active.is_none() {
                let top = ui.cursor().min;
                ui.scroll_to_rect_animation(
                    egui::Rect::from_min_size(top, egui::vec2(1.0, 1.0)),
                    Some(Align::Min),
                    animation,
                );
            }
            // The top keeps the smaller room, so the intro doesn't leave a tall
            // gap; once the song scrolls, the active line settles at
            // FULLSCREEN_SUNG_LINE_AT.
            let (padding, below) = room_around_lyrics(lyrics.synced, viewport.height(), size);
            ui.add_space(padding);
            // Where the line being sung and the last line end, for the room
            // the last line needs below it.
            let mut sung_center = None;
            let mut sung_height = 0.0;
            let mut last_bottom = 0.0;
            for (index, line) in lyrics.lines.iter().enumerate() {
                snap_to_pixel(ui, top);
                let is_active = active == Some(index);
                let lit = ui.ctx().animate_bool_with_time(
                    egui::Id::unique("lyric-line").with(("fullscreen", &now.uri, index)),
                    is_active,
                    crate::motion::seconds(ui.ctx(), 0.3),
                );
                let color = if lyrics.synced {
                    blend(quiet, app.palette.accent, lit)
                } else {
                    palette.text
                };
                let grown = if lyrics.synced {
                    1.0 + (SUNG_LINE_GROWTH - 1.0) * lit
                } else {
                    1.0
                };
                // On its way between quiet and sung, a line is the nearer
                // size's letters scaled, never a size of its own.
                let (drawn, scale) = drawn_from(grown);
                let font = theme::bold(size * drawn);
                let full = theme::bold(size * SUNG_LINE_GROWTH);
                // Untimed words have nowhere to jump to, but a click on them
                // is still on a line, so it must not reach the backdrop.
                let sense = Sense::click();
                let note = line.text.is_empty() && lyrics.synced;
                let next_at = lyrics.lines.get(index + 1).and_then(|line| line.at_ms);
                let galley = (!note).then(|| {
                    let rows = crate::bidi::rows_of(ui.painter(), &line.text, full, column);
                    let galley = sung_galley(
                        ui.painter(),
                        line,
                        next_at,
                        now.position_ms,
                        Words {
                            text: &rows,
                            font: font.clone(),
                            wrap_width: f32::INFINITY,
                        },
                        Filling {
                            quiet,
                            bright: color,
                            behind: Color32::TRANSPARENT,
                        },
                    )
                    .unwrap_or_else(|| {
                        crate::bidi::layout_rows(ui.painter(), &line.text, rows, font, color)
                    });
                    scaled(galley, scale)
                });
                let height = galley
                    .as_ref()
                    .map_or(size * MUSIC_NOTE_HEIGHT, |galley| galley.size().y);
                let line_rect =
                    Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height));
                // The line being sung stays whole: in a short window it can
                // sit nearer the top than the fade reaches.
                let edge = widgets::edge_opacity(line_rect, viewport, edge_fade(size));
                let opacity = edge.max(lit);
                // Solid letters have the fade in their colours already.
                let (galley, opacity) = match (galley, behind) {
                    (Some(galley), Some(behind))
                        if viewport.intersects(line_rect)
                            && (opacity >= 1.0 || !may_hold_emoji(&line.text)) =>
                    {
                        let text = Rect::from_min_size(line_rect.min, galley.size());
                        let pos = crate::bidi::galley_pos(text, &galley);
                        (Some(solid(galley, pos, opacity, behind)), 1.0)
                    }
                    (galley, _) => (galley, opacity),
                };
                let response = ui
                    .scope(|ui| {
                        ui.multiply_opacity(opacity);
                        match galley {
                            Some(galley) => ui.add(egui::Label::new(galley).sense(sense)),
                            None => music_note(ui, size, color, sense),
                        }
                    })
                    .inner;
                let rect = response.rect;
                if is_active {
                    sung_center = Some(rect.center().y);
                    sung_height = rect.height();
                    sung_in_view = ui.clip_rect().intersects(rect);
                }
                last_bottom = rect.bottom();
                if lyrics.synced
                    && response.clicked()
                    && let Some(at_ms) = line.at_ms
                {
                    app.actions.push(Action::Seek(at_ms));
                    app.actions.push(Action::FollowLyrics);
                }
                if is_active {
                    sung = Some(rect);
                    if follow {
                        show_sung_line(ui, rect, FULLSCREEN_SUNG_LINE_AT, Some(animation));
                    }
                }
                ui.add_space(FULLSCREEN_LINE_GAP);
            }
            // Words without timing can only be followed by the clock: sit
            // at the part of the text the song is probably at.
            if follow && !lyrics.synced {
                show_unsynced_position(
                    ui,
                    viewport.height(),
                    UNSYNCED_END_ROOM.max(below),
                    now.position_ms,
                    now.duration_ms,
                    Some(animation),
                );
            }
            // Room for the last line to rise to where a sung line sits, only
            // as far as the line being sung still has to rise, and never
            // less than keeps the last line clear of the bottom fade.
            ui.add_space(
                end_room(
                    viewport.height(),
                    lyrics.synced,
                    sung_height,
                    FULLSCREEN_SUNG_LINE_AT,
                    content_below_sung_line(sung_center, last_bottom, FULLSCREEN_LINE_GAP),
                )
                .max(below),
            );
        });
    if let (Some(line), Some(rect)) = (active, sung) {
        ui.data_mut(|data| data.insert_temp(sung_id, (line, rect.center().y)));
    }
    if realign {
        // Keep the new offset and cancel any line-scroll animation that
        // started at the old width. The scroll area lays out at that offset
        // on the next pass, before egui presents this frame.
        let mut offset = output.state.clamped_offset();
        if let Some(was) = anchor {
            if let Some(rect) = sung {
                let most = (output.content_size.y - output.inner_rect.height()).max(0.0);
                offset.y = (laid_out_at + rect.center().y - was).clamp(0.0, most);
            }
            ui.data_mut(|data| data.insert_temp(refollow_id, true));
        }
        egui::scroll_area::State::default().store(ui.ctx(), output.id);
        ui.data_mut(|data| data.insert_temp(realigned_id, offset));
        ui.ctx().request_discard("the lyrics column changed size");
    }
    if scrolled_by_hand(ui, &output, manual_scroll) && app.lyrics_following {
        app.actions.push(Action::PauseLyricsFollow);
    }
    if now.playing
        && lyrics.synced
        && let Some(next) = lyrics
            .lines
            .iter()
            .filter_map(|line| line.at_ms)
            .find(|at| *at > now.position_ms)
    {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(u64::from(
                next - now.position_ms,
            )));
    }
    repaint_while_filling(ui.ctx(), app, &now, &lyrics, active, sung_in_view);
}

#[cfg(test)]
mod tests {
    use super::{
        edge_fade, fullscreen_content_width, preferred_backdrop_art, room_around_lyrics,
        snap_to_pixel, widgets::edge_opacity,
    };
    use egui::{Rect, pos2};

    /// Scrolls eight lines of `size` points, laid out as a lyrics view lays
    /// them out, a seventh of a point at a time, and checks that the gaps
    /// between the drawn lines never change.
    fn lines_scroll_as_one(padding: f32, gaps: &[f32], size: f32) {
        for scale in [1.25_f32, 1.5, 1.75] {
            for &gap in gaps {
                let ctx = egui::Context::default();
                ctx.set_pixels_per_point(scale);
                let mut first = None;
                for step in 0..40 {
                    let mut tops = Vec::new();
                    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                        let area =
                            egui::ScrollArea::vertical().vertical_scroll_offset(step as f32 / 7.0);
                        area.show(ui, |ui| {
                            let top = ui.cursor().top();
                            ui.add_space(padding);
                            for _ in 0..8 {
                                snap_to_pixel(ui, top);
                                let line = egui::RichText::new("Your missing signal").size(size);
                                tops.push(ui.label(line).rect.top());
                                ui.add_space(gap);
                            }
                        });
                    });
                    output.textures_delta.clear();
                    let gaps: Vec<f32> = tops
                        .windows(2)
                        .map(|pair| (pair[1] * scale).round() - (pair[0] * scale).round())
                        .collect();
                    let first = first.get_or_insert_with(|| gaps.clone());
                    assert_eq!(*first, gaps, "scale {scale}, gap {gap}, step {step}");
                }
            }
        }
    }

    /// egui snaps the scrolled lines' top to a pixel and then nudges it by a
    /// hair, so a line half a pixel off the grid flipped between two pixels
    /// as the side panel scrolled. Every line starts on a whole pixel below
    /// the top, so the gaps between the drawn lines never change.
    #[test]
    fn side_lines_scroll_as_one() {
        lines_scroll_as_one(12.0, &[1.0, 2.0, 10.0 / 3.0], 14.0);
    }

    /// Full screen lyrics scroll their bigger lines the same way, below
    /// room that follows the window's height.
    #[test]
    fn fullscreen_lines_scroll_as_one() {
        let (padding, _) = room_around_lyrics(true, 701.3, 37.7);
        lines_scroll_as_one(padding, &[27.0, 27.0 + 1.0 / 3.0], 37.7);
        lines_scroll_as_one(room_around_lyrics(false, 701.3, 37.7).0, &[27.0], 37.7);
    }

    /// A sentence wrapped over two lines is gone by the time its top line
    /// reaches the top of the view, so the clip never cuts it in half.
    #[test]
    fn a_line_is_gone_before_the_view_cuts_it() {
        let view = Rect::from_min_max(pos2(0.0, 100.0), pos2(600.0, 700.0));
        let line = |top: f32| Rect::from_min_size(pos2(0.0, top), egui::vec2(600.0, 110.0));
        assert_eq!(edge_opacity(line(100.0), view, 80.0), 0.0, "at the top");
        assert_eq!(edge_opacity(line(590.0), view, 80.0), 0.0, "at the bottom");
        assert!(edge_opacity(line(140.0), view, 80.0) < 1.0, "fading");
        assert_eq!(edge_opacity(line(300.0), view, 80.0), 1.0, "in the middle");
    }

    /// Untimed lyrics have no lit line to show whole, so their first line
    /// starts below the top fade and their last ends above the bottom one.
    /// So does the first line of timed lyrics in a short window.
    #[test]
    fn the_first_and_last_lines_start_clear_of_the_fades() {
        let view = Rect::from_min_max(pos2(0.0, 100.0), pos2(960.0, 1000.0));
        let short = Rect::from_min_max(pos2(0.0, 100.0), pos2(960.0, 400.0));
        let line = |top: f32| Rect::from_min_size(pos2(0.0, top), egui::vec2(960.0, 60.0));
        for size in [28.0, 44.0] {
            let fade = edge_fade(size);
            let (above, below) = room_around_lyrics(false, view.height(), size);
            let first = line(view.top() + above);
            let last = line(view.bottom() - below - 60.0);
            assert_eq!(edge_opacity(first, view, fade), 1.0, "first, {size}");
            assert_eq!(edge_opacity(last, view, fade), 1.0, "last, {size}");
            let (above, _) = room_around_lyrics(true, short.height(), size);
            let timed = line(short.top() + above);
            assert_eq!(edge_opacity(timed, short, fade), 1.0, "timed, {size}");
        }
    }

    /// A line wrapped over so many rows that it cannot clear the fade at
    /// both ends still shows whole once it is in the middle of the view.
    #[test]
    fn a_line_too_tall_for_the_fades_still_shows_whole() {
        let view = Rect::from_min_max(pos2(0.0, 100.0), pos2(600.0, 700.0));
        let tall = |top: f32| Rect::from_min_size(pos2(0.0, top), egui::vec2(600.0, 500.0));
        assert_eq!(edge_opacity(tall(150.0), view, 80.0), 1.0, "in the middle");
        assert_eq!(edge_opacity(tall(100.0), view, 80.0), 0.0, "at the top");
        let taller = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(600.0, 900.0));
        assert_eq!(edge_opacity(taller, view, 80.0), 1.0, "never gone");
    }

    /// The room past the last line is only what the centre of the line being
    /// sung still needs to reach its place: none when the lines below already
    /// fill the view, and more as they run out.
    #[test]
    fn room_after_the_sung_line_is_only_what_it_still_needs() {
        let h = 1000.0;
        let at = super::SUNG_LINE_AT;
        assert_eq!(super::room_after_sung_line(h, 100.0, at, None), 0.0);
        assert_eq!(super::room_after_sung_line(h, 100.0, at, Some(5000.0)), 0.0);
        // From a centre 400 to a last bottom 900, plus the 27 gap, the
        // room left under a 100-tall row is 273.
        let below = super::content_below_sung_line(Some(400.0), 900.0, 27.0);
        assert_eq!(below, Some(527.0));
        assert_eq!(super::room_after_sung_line(h, 100.0, at, below), 273.0);
    }

    /// A row too tall for the follow position to let it rise is clamped to
    /// the top, so its room is measured from there rather than 20% down.
    #[test]
    fn a_tall_sung_row_does_not_need_room_above_its_clamped_follow() {
        let h = 1000.0;
        let at = super::SUNG_LINE_AT;
        // A 600-tall final row: above clamps to zero, so only the 300 below
        // its centre and the 27 gap need room.
        let below = super::content_below_sung_line(Some(300.0), 600.0, 27.0);
        assert_eq!(super::above_sung_line(h, 600.0, at), 0.0);
        assert_eq!(below, Some(327.0));
        assert_eq!(super::room_after_sung_line(h, 600.0, at, below), 373.0);
        // A short row still rises to SUNG_LINE_AT in the side panel and
        // FULLSCREEN_SUNG_LINE_AT (33%) in full screen.
        assert_eq!(super::above_sung_line(h, 100.0, at), 150.0);
        assert_eq!(
            super::above_sung_line(h, 100.0, super::FULLSCREEN_SUNG_LINE_AT),
            280.0
        );
    }

    /// Words without timing have no sung line to raise, so both views keep a
    /// small floor at the end instead of 80% of the view.
    #[test]
    fn untimed_lyrics_leave_only_the_small_end_floor() {
        let h = 1000.0;
        let at = super::SUNG_LINE_AT;
        assert_eq!(super::end_room(h, false, 0.0, at, None), 60.0);
        assert_eq!(super::end_room(h, false, 0.0, at, Some(900.0)), 60.0);
        assert_ne!(super::end_room(h, false, 0.0, at, None), h * (1.0 - at));
        // The timed path still returns what the sung line needs.
        assert_eq!(super::end_room(h, true, 100.0, at, Some(527.0)), 273.0);
    }

    /// A line growing into the sung line is laid out at one of two sizes all
    /// the way, and scaled to the rest, so the font atlas is asked for two
    /// sizes however long the songs go on.
    #[test]
    fn a_growing_line_is_drawn_from_the_quiet_or_the_sung_letters() {
        let sung = super::SUNG_LINE_GROWTH;
        for step in 0..=300 {
            let grown = 1.0 + (sung - 1.0) * step as f32 / 300.0;
            let (drawn, scale) = super::drawn_from(grown);
            assert!(drawn == 1.0 || drawn == sung, "step {step}");
            assert!((drawn * scale - grown).abs() < 1e-6, "step {step}");
        }
        // At rest a line is its letters as they were drawn.
        assert_eq!(super::drawn_from(1.0), (1.0, 1.0));
        assert_eq!(super::drawn_from(sung), (sung, 1.0));
    }

    /// A lyric line laid out at `size` points.
    fn line(ui: &egui::Ui, size: f32) -> std::sync::Arc<egui::Galley> {
        line_of(ui, "Words of a song", size)
    }

    /// `text` as a lyric line laid out at `size` points.
    fn line_of(ui: &egui::Ui, text: &str, size: f32) -> std::sync::Arc<egui::Galley> {
        crate::bidi::layout(
            ui.painter(),
            text,
            crate::theme::bold(size),
            egui::Color32::WHITE,
            f32::INFINITY,
            usize::MAX,
            None,
        )
    }

    /// What the font atlas holds after a pass that draws `pass`.
    fn atlas_after(ctx: &egui::Context, pass: impl Fn(&egui::Ui)) -> egui::ColorImage {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| pass(ui));
        output.textures_delta.clear();
        ctx.fonts(|fonts| fonts.image())
    }

    /// A scaled line takes the room of its size and is made of the letters
    /// already in the font atlas, where a line laid out at a size of its own
    /// adds its letters to it.
    #[test]
    fn a_scaled_line_adds_no_letters_to_the_font_atlas() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        // Fonts set on a context take effect from its next pass.
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
        let before = atlas_after(&ctx, |ui| {
            let _galley = line(ui, 30.0);
        });
        let after = atlas_after(&ctx, |ui| {
            let size = line(ui, 30.0).size();
            for step in 1..=20 {
                let scale = 1.0 + 0.15 * step as f32 / 20.0;
                let grown = super::scaled(line(ui, 30.0), scale).size();
                assert!((grown.x - size.x * scale).abs() < 0.01, "step {step}");
                assert!((grown.y - size.y * scale).abs() < 0.01, "step {step}");
            }
        });
        assert!(before == after, "a scaled line added letters");
        let resized = atlas_after(&ctx, |ui| {
            let _galley = line(ui, 31.5);
        });
        assert!(after != resized, "a size of its own adds its letters");
    }

    /// Whether every letter `galley` draws has its middle inside the span
    /// its glyph says it takes.
    fn letters_in_place(galley: &egui::Galley) -> bool {
        galley.rows.iter().all(|placed| {
            let row = &placed.row;
            row.glyphs.iter().all(|glyph| {
                if glyph.uv_rect.is_nothing() {
                    return true;
                }
                let first = glyph.first_vertex as usize;
                let quad = &row.visuals.mesh.vertices[first..first + 4];
                let middle = quad.iter().map(|vertex| vertex.pos.x).sum::<f32>() / 4.0;
                (glyph.pos.x..=glyph.max_x()).contains(&middle)
            })
        })
    }

    /// A scaled line's glyphs say where its letters now are. An emoji's
    /// picture is painted from its glyph, so on a growing line it would
    /// otherwise stay where the emoji was laid out, off its place by more
    /// the further along the line it is.
    #[test]
    fn a_scaled_line_keeps_each_glyph_under_its_letter() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        // Fonts set on a context take effect from its next pass.
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let text = "Words of a song that goes on \u{1F600} and on";
            let laid_out = line_of(ui, text, 30.0);
            assert!(letters_in_place(&laid_out), "as laid out");
            for scale in [0.935, 1.05, 1.075] {
                let scaled = super::scaled(laid_out.clone(), scale);
                assert!(letters_in_place(&scaled), "scaled by {scale}");
            }
        });
        output.textures_delta.clear();
    }

    /// The backdrop is one layer as dark as the three it was: the art at 180
    /// of 255, under black at 120, under a gradient to black that reached 95
    /// at the bottom. Without art the same black lies over the bare window.
    #[test]
    fn the_backdrop_is_one_layer_as_dark_as_the_three_it_was() {
        let veiled = 1.0 - 120.0 / 255.0;
        let shaded = veiled * (1.0 - 95.0 / 255.0);
        let (tint, veil) = super::backdrop_layers(Some(true));
        let art = |light: f32| (180.0 * light).round() as u8;
        assert_eq!(tint, Some([art(veiled), art(shaded)]));
        assert_eq!(tint, Some([95, 60]));
        assert_eq!(veil, None, "art that fills its picture needs no black");
        assert_eq!(super::backdrop_layers(None), (None, Some([120, 170])));
    }

    /// A cover with see-through parts shows the window through them, and
    /// only black over the whole view darkens that. So it is the art at 180
    /// under the two blacks as one, which leaves the art as dark as before.
    #[test]
    fn a_see_through_cover_keeps_the_black_over_it() {
        let (tint, veil) = super::backdrop_layers(Some(false));
        assert_eq!(tint, Some([180, 180]));
        assert_eq!(veil, Some([120, 170]));
        let under = |veil: u8| (180.0 * (1.0 - f32::from(veil) / 255.0)).round() as u8;
        let (whole, _) = super::backdrop_layers(Some(true));
        assert_eq!(whole, Some([under(120), under(170)]));
    }

    /// What `galley` drawn at the origin leaves of a canvas painted `behind`,
    /// as the brightness of each pixel it touches.
    fn painted(
        ctx: &egui::Context,
        galley: &egui::Galley,
        behind: u8,
    ) -> std::collections::HashMap<(i32, i32), f32> {
        let atlas = ctx.fonts(|fonts| fonts.image());
        let width = atlas.resolution()[0];
        let mut canvas = std::collections::HashMap::new();
        for placed in &galley.rows {
            let visuals = &placed.row.visuals;
            let letters = &visuals.mesh.vertices[visuals.glyph_vertex_range.clone()];
            // Each letter is a quad: top left, top right, bottom left and
            // bottom right.
            for quad in letters.as_chunks::<4>().0 {
                let at = (placed.pos + quad[0].pos.to_vec2()).round();
                let (from, to) = (quad[0].uv.round(), quad[3].uv.round());
                let color = quad[0].color;
                for y in 0..(to.y - from.y) as i32 {
                    for x in 0..(to.x - from.x) as i32 {
                        let texel =
                            (from.y as i32 + y) as usize * width + (from.x as i32 + x) as usize;
                        let ink = f32::from(atlas.pixels()[texel].a()) / 255.0;
                        let pixel = canvas
                            .entry((at.x as i32 + x, at.y as i32 + y))
                            .or_insert(f32::from(behind));
                        let through = 1.0 - ink * f32::from(color.a()) / 255.0;
                        *pixel = ink * f32::from(color.r()) + *pixel * through;
                    }
                }
            }
        }
        canvas
    }

    /// Letters that touch are painted over each other where they do. Drawn
    /// see-through that part was lighter than the rest of the line; drawn in
    /// the solid colour it shows, a quiet or fading line is even.
    #[test]
    fn a_quiet_line_is_even_where_its_letters_touch() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        // Fonts set on a context take effect from its next pass.
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
        let window = crate::theme::Palette::dark().window;
        let behind = super::Behind {
            rect: Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(2_000.0, 1_000.0)),
            art: None,
            light: [1.0, 1.0],
        };
        let quiet = egui::Color32::WHITE.gamma_multiply(0.42);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for text in ["little", "throttle", "lift"] {
                let galley = crate::bidi::layout(
                    ui.painter(),
                    text,
                    crate::theme::bold(44.0),
                    quiet,
                    f32::INFINITY,
                    usize::MAX,
                    None,
                );
                let lightest = |galley: &egui::Galley| {
                    let canvas = painted(&ctx, galley, window.r());
                    canvas.into_values().fold(0.0_f32, f32::max)
                };
                let once = f32::from(super::over(quiet, window).r());
                let twice = lightest(&galley);
                assert!(twice > once + 20.0, "{text}: {twice} over {once}");
                for opacity in [1.0, 0.5] {
                    let shown = quiet.gamma_multiply(opacity);
                    let once = f32::from(super::over(shown, window).r());
                    let line = super::solid(galley.clone(), pos2(0.0, 0.0), opacity, &behind);
                    let even = lightest(&line);
                    assert!((even - once).abs() < 1.0, "{text}: {even}, not {once}");
                }
            }
        });
        output.textures_delta.clear();
    }

    /// The colour behind the words is the art's at that place, as dark as
    /// the backdrop paints it there.
    #[test]
    fn the_colour_behind_the_words_follows_the_art_and_its_shade() {
        let art =
            egui::ColorImage::from_rgba_unmultiplied([2, 1], &[200, 100, 0, 255, 0, 100, 200, 255]);
        let behind = super::Behind {
            rect: Rect::from_min_size(pos2(10.0, 20.0), egui::vec2(100.0, 200.0)),
            art: Some((
                std::sync::Arc::new(art),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            )),
            light: [0.5, 0.25],
        };
        let rgb = egui::Color32::from_rgb;
        assert_eq!(behind.at(pos2(10.0, 20.0)), rgb(100, 50, 0));
        assert_eq!(behind.at(pos2(110.0, 20.0)), rgb(0, 50, 100));
        assert_eq!(behind.at(pos2(60.0, 20.0)), rgb(50, 50, 50));
        assert_eq!(behind.at(pos2(10.0, 220.0)), rgb(50, 25, 0));
    }

    /// A solid colour is what the see-through one shows, and nothing is known
    /// of what shows over a see-through background.
    #[test]
    fn a_solid_colour_is_what_the_see_through_one_shows() {
        let behind = egui::Color32::from_rgb(20, 40, 60);
        let quiet = egui::Color32::WHITE.gamma_multiply(0.5);
        let shown = super::over(quiet, behind);
        assert!(shown.is_opaque());
        assert!((i32::from(shown.r()) - 138).abs() <= 1, "{shown:?}");
        assert_eq!(super::over(egui::Color32::TRANSPARENT, behind), behind);
        assert_eq!(
            super::over(egui::Color32::WHITE, behind),
            egui::Color32::WHITE
        );
        assert_eq!(super::over(quiet, behind.gamma_multiply(0.5)), quiet);
    }

    /// A line asks for frames only while one of its words is filling: before
    /// a word it waits for it, and once they are all sung it is still.
    #[test]
    fn a_line_asks_for_frames_only_while_a_word_fills() {
        let ms = std::time::Duration::from_millis;
        let lines = crate::lyrics::parse_lrc(
            "[00:10]<00:11>one <00:12>two <00:13> <00:15>three
             [00:40]Whole line",
        );
        let at = |position| super::next_fill(&lines[0], Some(40_000), position, false);
        // The line has started and its first word has not.
        assert_eq!(at(10_000), Some(ms(1_001)));
        assert_eq!(at(11_500), Some(super::FILL_FRAME));
        assert_eq!(at(12_500), Some(super::FILL_FRAME));
        // Stamped silence between two words.
        assert_eq!(at(13_500), Some(ms(1_501)));
        assert_eq!(at(15_500), Some(super::FILL_FRAME));
        // The last word does not fill through the break that follows.
        assert_eq!(at(16_500), None);
        assert_eq!(at(30_000), None);
        assert_eq!(super::next_fill(&lines[1], None, 41_000, false), None);
    }

    /// A sung line broken into rows of its own keeps each word's colour: the
    /// rows differ from the line in white space only.
    #[test]
    fn a_line_on_rows_of_its_own_fills_the_same_words() {
        let ctx = egui::Context::default();
        let lines = crate::lyrics::parse_lrc("[00:10]<00:10>one <00:12>two <00:14> <00:15>three");
        let filled = |ui: &egui::Ui, text: &str, position| {
            let galley = super::sung_galley(
                ui.painter(),
                &lines[0],
                Some(20_000),
                position,
                super::Words {
                    text,
                    font: egui::FontId::proportional(20.0),
                    wrap_width: f32::INFINITY,
                },
                super::Filling {
                    quiet: egui::Color32::BLACK,
                    bright: egui::Color32::WHITE,
                    behind: egui::Color32::TRANSPARENT,
                },
            )
            .expect("a line timed word by word");
            // Letter by letter: words of one colour share a section.
            let mut letters = Vec::new();
            for section in &galley.job.sections {
                let range = section.byte_range.start.0..section.byte_range.end.0;
                let text = galley.job.text[range].chars();
                letters.extend(
                    text.filter(|letter| !letter.is_whitespace())
                        .map(|letter| (letter, section.format.color)),
                );
            }
            letters
        };
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for position in [9_000, 11_000, 13_000, 16_000, 30_000] {
                let whole = filled(ui, &lines[0].text, position);
                let letters: String = whole.iter().map(|(letter, _)| letter).collect();
                assert_eq!(letters, "onetwothree");
                assert_eq!(filled(ui, "one\ntwo\nthree", position), whole, "{position}");
            }
            let midway = filled(ui, "one\ntwo\nthree", 13_000);
            assert_ne!(midway[0].1, midway[10].1, "only the first word is sung");
        });
        output.textures_delta.clear();
    }

    /// With less motion asked for, a word lights up whole as it is reached,
    /// so the line needs one frame a word.
    #[test]
    fn less_motion_lights_each_word_at_once() {
        let ms = std::time::Duration::from_millis;
        let lines = crate::lyrics::parse_lrc("[00:10]<00:10>one <00:12>two");
        let at = |position| super::next_fill(&lines[0], Some(20_000), position, true);
        assert_eq!(at(10_500), Some(ms(1_501)));
        assert_eq!(at(12_500), None);
        let until = super::word_until(&lines[0], 0, Some(20_000), true);
        assert_eq!(super::word_fill(10_000, until, 10_001), 1.0);
    }

    #[test]
    fn a_word_fills_between_its_own_stamp_and_the_next() {
        assert_eq!(super::word_fill(1_000, 2_000, 500), 0.0);
        assert_eq!(super::word_fill(1_000, 2_000, 1_000), 0.0);
        assert_eq!(super::word_fill(1_000, 2_000, 1_500), 0.5);
        assert_eq!(super::word_fill(1_000, 2_000, 3_000), 1.0);
        // A last word with nothing after it lights up once it is reached.
        assert_eq!(super::word_fill(1_000, 1_000, 1_000), 0.0);
        assert_eq!(super::word_fill(1_000, 1_000, 1_001), 1.0);
    }

    #[test]
    fn fullscreen_backdrop_prefers_small_art_with_large_art_as_fallback() {
        let small = "small".to_string();
        let large = "large".to_string();
        assert_eq!(
            preferred_backdrop_art(Some(small.clone()), Some(large.clone())),
            Some(small)
        );
        assert_eq!(
            preferred_backdrop_art(None, Some(large.clone())),
            Some(large)
        );
        assert_eq!(preferred_backdrop_art(None, None), None);
    }

    #[test]
    fn fullscreen_content_width_never_inverts_a_narrow_viewport() {
        for viewport_width in [0.0, 24.0, 47.0, 48.0, 64.0, 760.0, 2_000.0] {
            let width = fullscreen_content_width(viewport_width);
            assert!(width >= 0.0);
            assert!(width <= (viewport_width - 48.0).max(0.0));
        }
        assert_eq!(fullscreen_content_width(47.0), 0.0);
        assert_eq!(fullscreen_content_width(2_000.0), 960.0);
    }

    /// A white picture ends up as dark as the dimmed art, and full white
    /// words on it above WCAG's 7:1.
    #[test]
    fn white_is_dimmed_until_the_words_read_on_it() {
        let dim = super::backdrop_dim(1.0);
        let linear = |value: f32| ((value + 0.055) / 1.055).powf(2.4);
        let contrast = 1.05 / (linear(dim) + 0.05);
        assert!(contrast >= 7.0, "{contrast}");
    }

    #[test]
    fn a_dark_picture_is_dimmed_less_but_never_left_alone() {
        assert!(super::backdrop_dim(0.1) > super::backdrop_dim(1.0));
        assert!(super::backdrop_dim(0.0) <= 0.32);
    }

    #[test]
    fn unsynced_scroll_center_clamps_to_the_reachable_scroll_range() {
        let top = 12.0;
        let height = 2000.0;
        let viewport = 600.0;
        let room = super::UNSYNCED_END_ROOM;
        let max_offset = height + room - viewport;

        // Start of track clamps to offset 0 (centre of first viewport).
        assert_eq!(
            super::unsynced_scroll_center(top, height, viewport, room, 0, 200_000),
            Some(top + viewport * 0.5)
        );
        // Middle of track centres the estimated reading point.
        assert_eq!(
            super::unsynced_scroll_center(top, height, viewport, room, 100_000, 200_000),
            Some(top + height * 0.5)
        );
        // End of track clamps to max_offset instead of overshooting past it.
        assert_eq!(
            super::unsynced_scroll_center(top, height, viewport, room, 200_000, 200_000),
            Some(top + max_offset + viewport * 0.5)
        );
        // Short lyrics that already fit in the viewport need no scroll.
        assert_eq!(
            super::unsynced_scroll_center(top, 300.0, viewport, room, 100_000, 200_000),
            None
        );
        // Unknown duration needs no scroll.
        assert_eq!(
            super::unsynced_scroll_center(top, height, viewport, room, 0, 0),
            None
        );
    }

    /// A change of song moves the large cover together with the new song's
    /// own cover, never the last song's while it stands in.
    #[test]
    fn the_last_songs_cover_keeps_its_place_while_it_stands_in() {
        use super::cover_beside;

        // #given a song with words, then one without
        assert!(cover_beside(false, Some(true), true), "last cover stays");
        assert!(!cover_beside(false, Some(true), false), "new one centres");
        // #given a song without words, then one with
        assert!(!cover_beside(true, Some(false), true), "last cover stays");
        assert!(cover_beside(true, Some(false), false), "new one moves");
        // #then the first frame follows the words
        assert!(cover_beside(true, None, true));
        assert!(!cover_beside(false, None, true));
    }

    /// A held seek key keeps full screen lyrics' player bar up, though its
    /// shortcut takes the key out of the frame before the bar looks.
    #[test]
    fn a_held_seek_key_keeps_the_player_bar() {
        use crate::app::{App, AppOptions};

        let root =
            std::env::temp_dir().join(format!("spotifast-held-seek-test-{}", std::process::id()));
        let dirs = crate::paths::AppDirs {
            config: root.join("config"),
            state: root.join("state"),
            cache: root.join("cache"),
        };
        let mut app = App::new(
            &crate::backend::Waker::default(),
            dirs,
            crate::settings::Settings::default(),
            AppOptions {
                media_controls: false,
                restore_sign_in: false,
                tray: false,
                autostart: false,
            },
        );
        let ctx = egui::Context::default();
        app.attach(&ctx);
        crate::demo::populate(&mut app);
        app.lyrics_fullscreen = Some(false);
        let seek = |repeat| egui::Event::Key {
            key: egui::Key::ArrowLeft,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers: egui::Modifiers::SHIFT,
        };
        let screen = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(1280.0, 800.0));
        // A whole frame at `time` with no pointer over the bar, answering
        // whether the bar shows.
        let frame = |app: &mut App, time: f64, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.frame_ui(ui));
            output.textures_delta.clear();
            ctx.data(|data| data.get_temp::<(f64, bool)>(super::controls_id()))
                .is_some_and(|(_, shown)| shown)
        };
        // #given the seek key goes down
        assert!(frame(&mut app, 0.0, vec![seek(false)]));
        // #when it is held for longer than the bar lingers #then it stays
        for step in 1_u8..=10 {
            let time = f64::from(step) * 0.5;
            assert!(frame(&mut app, time, vec![seek(true)]), "at {time} s");
        }
        // #when the key is let go #then the bar goes three seconds later
        assert!(!frame(&mut app, 8.6, Vec::new()));
        app.backend.shutdown();
    }

    /// One frame at `time` of a window 800 points wide and `height` high,
    /// answering how much of the full screen controls shows.
    fn controls_at(
        ctx: &egui::Context,
        time: f64,
        height: f32,
        events: Vec<egui::Event>,
        open: bool,
    ) -> f32 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                pos2(0.0, 0.0),
                egui::vec2(800.0, height),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut shown = f32::NAN;
        let mut output = ctx.run_ui(input, |ui| {
            let typed = super::typed(ui.ctx());
            shown = super::controls_shown(ui.ctx(), open, typed);
        });
        output.textures_delta.clear();
        shown
    }

    #[test]
    fn the_fullscreen_pointer_hides_as_the_controls_start_to_go() {
        let ctx = egui::Context::default();
        let at = |time, events| controls_at(&ctx, time, 600.0, events, false);
        let moved = |to| vec![egui::Event::PointerMoved(to)];
        // #given full screen lyrics just opened #then the pointer shows
        at(0.0, moved(pos2(400.0, 300.0)));
        assert!(!super::fullscreen_controls_idle(&ctx));
        // egui follows input with two immediate frames, and an immediate
        // frame advances an animation by the real gap, which would finish the
        // whole slide at once. Two quiet frames let it settle.
        at(1.0, Vec::new());
        at(2.0, Vec::new());
        // #when three quiet seconds pass #then it hides while the bar still shows
        at(3.1, Vec::new());
        assert!(at(3.2, Vec::new()) > 0.0);
        assert!(super::fullscreen_controls_idle(&ctx));
        // #when the pointer moves #then it is back at once
        at(3.3, moved(pos2(410.0, 300.0)));
        assert!(!super::fullscreen_controls_idle(&ctx));
    }

    #[test]
    fn the_player_bar_goes_after_three_quiet_seconds_and_comes_back_with_input() {
        let ctx = egui::Context::default();
        let at = |time, events, open| controls_at(&ctx, time, 600.0, events, open);
        let key = || vec![egui::Event::Text("a".into())];
        // #given full screen lyrics just opened
        assert_eq!(at(0.0, Vec::new(), false), 1.0);
        assert_eq!(at(2.9, Vec::new(), false), 1.0);
        // #when nothing happens for three seconds #then the bar slides away
        at(3.1, Vec::new(), false);
        assert_eq!(at(3.6, Vec::new(), false), 0.0);
        // #when a key is pressed #then it slides back for three seconds
        at(4.0, key(), false);
        assert_eq!(at(4.5, Vec::new(), false), 1.0);
        assert_eq!(at(6.9, Vec::new(), false), 1.0);
        // #when a menu stays open #then the bar stays with it
        assert_eq!(at(8.0, Vec::new(), true), 1.0);
        assert_eq!(at(10.9, Vec::new(), false), 1.0);
        at(11.1, Vec::new(), false);
        assert_eq!(at(11.6, Vec::new(), false), 0.0);
    }

    #[test]
    fn media_keys_leave_the_player_bar_away() {
        use egui::Key;

        let ctx = egui::Context::default();
        let at = |time, events| controls_at(&ctx, time, 600.0, events, false);
        let press = |key| {
            vec![egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]
        };
        // #given the bar has slid away
        at(0.0, Vec::new());
        at(3.1, Vec::new());
        assert_eq!(at(3.6, Vec::new()), 0.0);
        // #when a media or volume key is pressed #then it stays away
        for (time, key) in [
            (4.0, Key::MediaPlayPause),
            (5.0, Key::MediaTrackNext),
            (6.0, Key::MediaTrackPrevious),
            (7.0, Key::MediaStop),
            (8.0, Key::AudioVolumeMute),
            (9.0, Key::AudioVolumeDown),
            (10.0, Key::AudioVolumeUp),
        ] {
            at(time, press(key));
            assert_eq!(at(time + 0.5, Vec::new()), 0.0, "{key:?}");
        }
        // #when any other key is pressed #then the bar comes back
        at(11.0, press(Key::G));
        assert_eq!(at(11.5, Vec::new()), 1.0);
    }

    #[test]
    fn the_pointer_holds_the_bar_only_where_it_shows() {
        let ctx = egui::Context::default();
        let at = |time, height, events| controls_at(&ctx, time, height, events, false);
        let moved = |to| vec![egui::Event::PointerMoved(to)];
        let middle = pos2(400.0, 300.0);
        // #given the pointer comes to rest on the bar while it shows
        at(0.0, 600.0, moved(middle));
        at(0.1, 600.0, moved(pos2(400.0, 580.0)));
        // #then the bar stays, also on the frame its three seconds run out
        assert_eq!(at(3.1, 600.0, Vec::new()), 1.0);
        assert_eq!(at(9.0, 600.0, Vec::new()), 1.0);
        // #given the pointer leaves and the bar slides away
        at(9.1, 600.0, moved(middle));
        at(12.2, 600.0, Vec::new());
        assert_eq!(at(12.7, 600.0, Vec::new()), 0.0);
        // #when the window shrinks until the bar's place is under the pointer
        // #then the bar stays away
        assert_eq!(at(13.0, 320.0, Vec::new()), 0.0);
        assert_eq!(at(20.0, 320.0, Vec::new()), 0.0);
    }
}
