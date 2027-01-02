//! Now Playing. Keep the current track visible above its lyrics and related music.
use std::time::Duration;

use egui::accesskit::Role;
use egui::{Align, Color32, Layout, Margin, Rect, Sense, UiBuilder, Vec2, WidgetInfo, pos2, vec2};

use crate::api::models::pick_image;
use crate::app::{App, NowPlaying};
use crate::i18n::gettext;
use crate::lyrics::Lyrics;
use crate::model::{Action, Loadable, Page, PanelTab};
use crate::theme::{self, Icon};

use super::artist::{PHOTO_FOCUS, cropped, follow_label, short_listeners_label};
use super::widgets;

/// How many lines of a biography show before "See more".
const BIOGRAPHY_LINES: usize = 4;
const SECTION_GAP: f32 = 14.0;
const CARD_PAD: i8 = 14;
const RADIUS: u8 = theme::RADIUS;
/// The room a card keeps at its bottom for the chevron that opens it.
const CHEVRON_FOOT: f32 = 18.0;
/// The height of that chevron's click target, which reaches over the words
/// above it.
const CHEVRON_HIT: f32 = 30.0;

pub(super) fn contents(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let now = app.now_playing();
    // The top of the panel picks up the cover colour, or the page's own tint
    // until it is known.
    let art = now
        .as_ref()
        .and_then(|now| app.tint_for(now.art_small.as_deref().or(now.art_url.as_deref())));
    let wash = art.map_or(palette.tint, |color| {
        color.gamma_multiply(if palette.dark { 0.55 } else { 0.24 })
    });
    let bounds = ui.max_rect().expand(f32::from(theme::SIDE_PANEL_PADDING));
    let height = (bounds.width() + 70.0).min(bounds.height());
    if now.is_some() && wash.a() > 0 {
        widgets::paint_vertical_gradient(
            ui,
            bounds.with_max_y(bounds.top() + height),
            wash,
            Color32::TRANSPARENT,
        );
        ui.spacing_mut().scroll.fade.strength = 0.0;
    }
    let title = now.as_ref().map_or_else(
        || gettext(app.locale, "Now playing").into_owned(),
        |now| {
            app.playing_from()
                .filter(|from| matches!(from.page, Some(Page::Playlist(_) | Page::LikedSongs)))
                .map_or_else(|| now.title.clone(), |from| from.name)
        },
    );
    if widgets::panel_title(ui, &palette, app.locale, &title, |_| {}) {
        app.actions.push(Action::CloseSidePanel);
    }
    let Some(now) = now else {
        widgets::empty_state(
            ui,
            &palette,
            Icon::Info,
            &gettext(app.locale, "Nothing playing"),
            &gettext(app.locale, "Play something to see details about it."),
        );
        return;
    };
    let scroll = widgets::EdgeList::new(ui, theme::SIDE_PANEL_PADDING).autoscroll(
        ui,
        "info-scroll",
        egui::ScrollArea::vertical().auto_shrink([false, false]),
        egui::Vec2b::new(false, true),
        |ui| {
            egui::Frame::new()
                .inner_margin(Margin {
                    left: 6,
                    right: 6,
                    top: 0,
                    bottom: 18,
                })
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    cover(app, ui, &now);
                    if !now.is_episode {
                        lyrics_card(app, ui, &now, art);
                        about_artist(app, ui, &now);
                        song_dna(app, ui);
                    }
                    next_in_queue(app, ui);
                });
        },
    );
    // What slides under the heading fades into the panel's colour there. The
    // scroll bar runs beside it, outside the panel's padding.
    let area = scroll
        .inner_rect
        .intersect(Rect::everything_right_of(ui.max_rect().left()))
        .intersect(Rect::everything_left_of(ui.max_rect().right()));
    let down = ((area.top() - bounds.top()) / height.max(1.0)).clamp(0.0, 1.0);
    let fill = palette.pane().blend(wash.gamma_multiply(1.0 - down));
    widgets::top_fade(ui, area, scroll.state.clamped_offset().y, fill);
}

/// The cover across the panel, which opens the album or show.
fn cover(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    let palette = app.palette;
    let side = ui.available_width();
    let page = now
        .album_id
        .as_ref()
        .map(|id| Page::Album(id.clone()))
        .or_else(|| now.show_id.as_ref().map(|id| Page::Show(id.clone())));
    let sense = if page.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), sense);
    widgets::playing_cover(
        ui,
        &palette,
        app.backend.art(),
        "song-info",
        now.art_url.as_deref().or(now.art_small.as_deref()),
        rect,
        8.0,
    );
    if let Some(page) = &page {
        let name = if now.album_name.is_empty() {
            &now.subtitle
        } else {
            &now.album_name
        };
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        theme::focus_ring(ui, &response);
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            app.actions.push(Action::Open(page.clone()));
        }
    }

    ui.add_space(12.0);
    let text_width = (side - if now.is_episode { 0.0 } else { 40.0 }).max(1.0);
    let size = if side < 280.0 {
        20.0
    } else if side < 360.0 {
        22.0
    } else {
        24.0
    };
    let title = widgets::ellipsized(
        ui,
        &now.title,
        theme::bold(size),
        palette.text,
        text_width,
        2,
    );
    let subtitle = widgets::ellipsized(
        ui,
        &now.subtitle,
        theme::regular(15.0),
        palette.secondary,
        text_width,
        1,
    );
    let height = title.size().y + subtitle.size().y + 3.0;
    let (meta, _) = ui.allocate_exact_size(vec2(side, height), Sense::hover());
    let top = meta.min;
    let risen = widgets::arrival(ui, egui::Id::unique("info-song"), &now.uri, 0.19);
    let rise = vec2(0.0, 5.0 * (1.0 - risen));
    let mut labels = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_size(top + rise, vec2(text_width, height)))
            .layout(Layout::top_down(Align::Min)),
    );
    labels.spacing_mut().item_spacing.y = 3.0;
    labels.multiply_opacity(risen);
    let (title_rect, response) = labels.allocate_exact_size(title.size(), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &now.title));
    let color = if page.is_some() {
        let over = response.hovered() || response.has_focus();
        let t = crate::motion::hover(labels.ctx(), response.id, over);
        theme::link_color_at(&labels, palette.text, t)
    } else {
        palette.text
    };
    let at = crate::bidi::galley_pos(title_rect, &title);
    if page.is_some() {
        for row in &title.rows {
            let row = row.rect().translate(at.to_vec2());
            theme::underline(&labels, &response, row, color);
        }
    }
    labels
        .painter()
        .galley_with_override_text_color(at, title, color);
    let response = response.on_hover_text(&now.title);
    if let Some(page) = page {
        response.widget_info(|| WidgetInfo::labeled(Role::Link, true, &now.title));
        theme::focus_ring(&labels, &response);
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            app.actions.push(Action::Open(page));
        }
    }
    if now.artists.is_empty() {
        if let Some(show) = &now.show_id {
            if theme::link(
                &mut labels,
                &now.subtitle,
                theme::regular(15.0),
                palette.secondary,
            )
            .clicked()
            {
                app.actions.push(Action::Open(Page::Show(show.clone())));
            }
        } else {
            labels.add(egui::Label::new(subtitle).selectable(false));
        }
    } else {
        let row = Rect::from_min_size(
            pos2(meta.left(), meta.bottom() - subtitle.size().y),
            vec2(text_width, subtitle.size().y),
        );
        labels.set_clip_rect(labels.clip_rect().intersect(row));
        let mut line =
            super::line::Line::new(&mut labels, ui.scope_id().with("info-artists"), row, 0.0);
        widgets::artist_links(
            &mut line,
            app,
            &now.artists,
            theme::regular(15.0),
            palette.secondary,
        );
    }
    if !now.is_episode {
        let song = app.now_playing_item();
        let saved = song.as_ref().map_or_else(
            || app.saved_anywhere(&now.uri),
            |item| app.saved_playlist_item(item),
        );
        let (icon, color, hover, tooltip) = widgets::heart_look(app, saved);
        let mut cell = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_center_size(
                    pos2(meta.right() - 17.0, meta.center().y),
                    vec2(34.0, 34.0),
                ))
                .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
        );
        let response = theme::icon_button(&mut cell, icon, 20.0, color, hover, &tooltip);
        if let Some(item) = &song {
            widgets::heart_menu(
                ui,
                app,
                &response,
                response.id.with("info-heart"),
                item,
                None,
            );
        }
    }
}

fn card(ui: &mut egui::Ui, fill: egui::Color32, body: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(SECTION_GAP);
    egui::Frame::new()
        .fill(fill)
        .corner_radius(RADIUS)
        .inner_margin(Margin::same(CARD_PAD))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            body(ui);
        });
}

/// Only resolve the visible track. The dialog shares the preview's request and cache.
fn song_dna(app: &mut App, ui: &mut egui::Ui) {
    use crate::sample_connections::{Found, Query};
    let Some(crate::api::models::PlayableItem::Track(track)) = app.now_playing_item() else {
        return;
    };
    let Some(query) = Query::from_track(&track) else {
        return;
    };
    let palette = app.palette;
    let locale = app.locale;
    let preview = app.sample_preview.as_ref().filter(|(q, _)| q.is(&query));
    let found = app
        .sample_cache
        .found(&query)
        .or_else(|| preview.and_then(|(_, state)| state.get()));
    let Some(Found::Connections(data)) = found else {
        if preview.is_none() && app.local_ready && !app.metered() && app.dialog.is_none() {
            app.actions.push(Action::PreviewSongDna(query));
        }
        return;
    };
    let mut rows = Vec::new();
    for (heading, songs) in [
        (gettext(locale, "Samples used"), &data.samples_from),
        (gettext(locale, "Sampled by"), &data.sampled_by),
        (gettext(locale, "Covers"), &data.covers),
    ] {
        if let Some(song) = songs.first() {
            rows.push((heading, songs.len(), song.clone()));
        }
    }
    let people: Vec<_> = data.contributors.iter().take(3).cloned().collect();
    let mut open = false;
    if !rows.is_empty() || !people.is_empty() {
        card(ui, palette.surface, |ui| {
            egui::Sides::new().shrink_left().show(
                ui,
                |ui| {
                    theme::text(
                        ui,
                        gettext(locale, "Behind the song"),
                        theme::bold(16.0),
                        palette.text,
                    );
                },
                |ui| {
                    open = theme::link(
                        ui,
                        gettext(locale, "Show all"),
                        theme::semibold(13.0),
                        palette.secondary,
                    )
                    .clicked();
                },
            );
            for person in people {
                ui.add_space(8.0);
                if theme::link(ui, &person.name, theme::semibold(15.0), palette.text).clicked() {
                    if person.id.starts_with("spotify:artist:") {
                        app.actions.push(Action::OpenLink(person.id));
                    } else {
                        app.actions.push(Action::Search(person.name));
                    }
                }
                if !person.roles.is_empty() {
                    let roles = person
                        .roles
                        .iter()
                        .map(|role| super::sample_connections::role_name(locale, role))
                        .collect::<Vec<_>>()
                        .join(" · ");
                    theme::text(ui, roles, theme::regular(13.0), palette.secondary);
                }
            }
            for (label, count, song) in rows {
                ui.add_space(10.0);
                theme::text(
                    ui,
                    format!("{label} · {count}"),
                    theme::semibold(13.0),
                    palette.secondary,
                );
                ui.add_space(4.0);
                let (rect, hit) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, &song.title));
                widgets::paint_cover(
                    ui,
                    &palette,
                    song.cover.as_ref().map(|p| p.url.as_str()),
                    Rect::from_min_size(rect.min, vec2(44.0, 44.0)),
                    5.0,
                    Icon::Music,
                    Some(app.backend.art()),
                );
                if let Some(action) = super::sample_connections::recording_links(
                    ui,
                    hit.id,
                    rect.with_min_x(rect.left() + 54.0),
                    &palette,
                    &song,
                    "",
                ) {
                    app.actions.push(action);
                }
                theme::focus_ring(ui, &hit);
                open |= hit
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(&song.disambiguation)
                    .clicked();
            }
        });
    }
    if open {
        app.actions.push(Action::SampleConnections(query));
    }
}

/// Only the words in and around the preview need shaping.
fn preview_lines(lyrics: &Lyrics, position_ms: u32, count: usize) -> Vec<(&str, bool)> {
    if lyrics.instrumental {
        return Vec::new();
    }
    if lyrics.synced {
        let active = lyrics.active_line(position_ms);
        return lyrics
            .lines
            .iter()
            .enumerate()
            .take(count)
            .map(|(index, line)| {
                // A timed line with no words is the band playing on.
                let text = if line.text.is_empty() {
                    "\u{266a}"
                } else {
                    line.text.as_str()
                };
                (text, active == Some(index))
            })
            .collect();
    }
    lyrics
        .lines
        .iter()
        .map(|line| line.text.trim())
        .filter(|text| !text.is_empty())
        .take(count)
        .map(|text| (text, false))
        .collect()
}

/// How long until the preview changes: when the next timed line starts.
fn next_line_in(lyrics: &Lyrics, position_ms: u32) -> Option<Duration> {
    let next = lyrics.active_line(position_ms).map_or(0, |index| index + 1);
    if !lyrics.synced {
        return None;
    }
    let at = lyrics.lines.get(next)?.at_ms?;
    Some(Duration::from_millis(
        u64::from(at.saturating_sub(position_ms)) + 1,
    ))
}

/// Pin the middle of the whole wrapped line. A tall line must remain fully visible.
fn lyric_top(height: f32, line: f32, expanded: bool) -> f32 {
    let anchor = if expanded { height / 3.0 } else { height / 2.0 };
    (anchor - line / 2.0).clamp(0.0, (height - line).max(0.0))
}

/// Walk back only as far as the visible history. At the start of the
/// song, pin the first line to the top until enough words have gone by.
fn preview_start(mut first: usize, mut y: f32, stride: impl Fn(usize) -> f32) -> (usize, f32) {
    while first > 0 && y > 0.0 {
        first -= 1;
        y -= stride(first);
    }
    (first, y.min(0.0))
}

/// A few of the song's words. Choosing the card shows them all.
fn lyrics_card(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying, art: Option<Color32>) {
    let tint = art.or_else(|| {
        let [r, g, b, alpha] = app.palette.tint.to_srgba_unmultiplied();
        if alpha > 0 {
            Some(Color32::from_rgb(r, g, b))
        } else {
            Some(app.palette.accent)
        }
    });
    // Only the playing song's words, never the last one's while they load.
    if app.lyrics_uri.as_deref() != Some(now.uri.as_str()) {
        return;
    }
    let Loadable::Loaded(Some(lyrics)) = &app.lyrics else {
        return;
    };
    let key = egui::Id::unique("now-playing-lyrics-expanded");
    let expanded = ui.data(|d| d.get_temp::<bool>(key).unwrap_or_default());
    let lines = preview_lines(lyrics, now.position_ms, usize::MAX);
    if lines.is_empty() {
        return;
    }
    let title = gettext(app.locale, "Lyrics");
    // Nobody to repaint for while paused or while the window is out of sight.
    if now.playing
        && app.visualiser_fps().is_some()
        && let Some(wait) = next_line_in(lyrics, now.position_ms)
    {
        ui.ctx().request_repaint_after(wait);
    }
    const PAD: f32 = CARD_PAD as f32;
    const GAP: f32 = 8.0;
    const FADE: f32 = 20.0;
    const TOP: f32 = 40.0;
    // Give the words the space above the chevron; its click target extends
    // into the bottom fade.
    const FOOT: f32 = CHEVRON_FOOT;
    ui.add_space(SECTION_GAP);
    let width = ui.available_width();
    let inner = width - 2.0 * PAD;
    let white = egui::Color32::WHITE;
    let font_painter = ui.painter().clone();
    let wrap = |text: &str, color| {
        crate::bidi::layout(
            &font_painter,
            text,
            theme::bold(21.0),
            color,
            inner,
            usize::MAX,
            None,
        )
    };
    // Slide between the centres of consecutive wrapped lines. A seek or
    // change of song positions the new line immediately.
    let index = lines.iter().position(|(_, active)| *active).unwrap_or(0);
    let motion = egui::Id::unique("now-playing-lyrics-motion");
    let active = lyrics
        .synced
        .then(|| lyrics.active_line(now.position_ms))
        .flatten();
    let time = ui.input(|i| i.time);
    let previous = ui.data(|d| d.get_temp::<(String, Option<usize>, f64)>(motion));
    let start = match previous {
        Some((uri, old, t)) if uri == now.uri && old == active => t,
        Some((uri, Some(old), _)) if uri == now.uri && active == Some(old + 1) && now.playing => {
            time
        }
        _ => time - 1.0,
    };
    ui.data_mut(|d| d.insert_temp(motion, (now.uri.clone(), active, start)));
    let duration = f64::from(crate::motion::seconds(ui.ctx(), 0.26));
    let shifting = index > 0 && now.playing && time - start < duration;
    let progress = if shifting {
        ui.ctx().request_repaint();
        let t = ((time - start) / duration).clamp(0.0, 1.0) as f32;
        t * t * (3.0 - 2.0 * t)
    } else {
        1.0
    };
    let height = |i: usize| wrap(lines[i].0, white).size().y;
    let head = widgets::ellipsized(ui, &title, theme::bold(14.0), white, inner, 1);
    let current = height(index);
    let card_height = if expanded { 396.0_f32 } else { 212.0_f32 };
    let body = (card_height - TOP - FOOT).max(current + FADE * 2.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, TOP + body + FOOT), Sense::click());
    let name = std::iter::once(title.as_ref())
        .chain(
            lines
                .iter()
                .skip(index.saturating_sub(if expanded { 3 } else { 1 }))
                .take(if expanded { 8 } else { 4 })
                .map(|(s, _)| *s),
        )
        .collect::<Vec<_>>()
        .join("\n");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    let fill = tint.map_or_else(
        || {
            if response.hovered() {
                app.palette.outline
            } else {
                app.palette.surface_hover
            }
        },
        |tint| Color32::BLACK.lerp_to_gamma(tint, if response.hovered() { 0.52 } else { 0.46 }),
    );
    ui.painter().rect_filled(rect, RADIUS, fill);
    theme::focus_ring(ui, &response);
    ui.painter().galley(rect.min + vec2(PAD, PAD), head, white);
    let hit = chevron_hit(rect.center_bottom());
    let button = ui.interact(hit, key, Sense::click());
    let label = if expanded {
        gettext(app.locale, "Show less")
    } else {
        gettext(app.locale, "See more")
    };
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, label.as_ref()));
    theme::paint_icon(
        ui,
        if expanded {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        },
        hit.with_min_y(rect.bottom() - FOOT),
        theme::hover_size(ui.ctx(), button.id, 18.0, button.hovered()),
        white,
    );
    theme::focus_ring(ui, &button);
    let clip = Rect::from_min_max(rect.min + vec2(PAD, TOP), rect.max - vec2(PAD, FOOT));
    let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
    // Leave the wheel to the enclosing Now Playing scroll area in both sizes.
    let y = if active.is_some() {
        let target = lyric_top(body, current, expanded).max(FADE);
        if shifting {
            let last = height(index - 1);
            let travel = lyric_top(body, last, expanded).max(FADE) + last + GAP - target;
            target + (1.0 - progress) * travel
        } else {
            target
        }
    } else {
        0.0
    };
    let (first, mut y) = preview_start(index, y, |i| height(i) + GAP);
    let top_fade = first > 0 || y < 0.0;
    let quiet = fill.lerp_to_gamma(white, 0.48);
    let mut bottom_fade = false;
    for (i, &(text, sung)) in lines.iter().enumerate().skip(first) {
        if y >= body {
            bottom_fade = true;
            break;
        }
        let weight = if !lyrics.synced {
            1.0
        } else if sung {
            progress
        } else if i + 1 == index {
            1.0 - progress
        } else {
            0.0
        };
        let color = quiet.lerp_to_gamma(white, weight);
        let line = wrap(text, color);
        let h = line.size().y;
        let bounds = Rect::from_min_size(clip.min + vec2(0.0, y), vec2(inner, h));
        painter.galley(crate::bidi::galley_pos(bounds, &line), line, color);
        bottom_fade = y + h > body;
        y += h + GAP;
    }
    let clear = egui::Color32::TRANSPARENT;
    if top_fade {
        painter.add(widgets::vertical_gradient(
            clip.with_max_y(clip.top() + FADE),
            fill,
            clear,
        ));
    }
    if bottom_fade {
        painter.add(widgets::vertical_gradient(
            clip.with_min_y(clip.bottom() - FADE),
            clear,
            fill,
        ));
    }
    if button
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
        .clicked()
    {
        ui.data_mut(|d| d.insert_temp(key, !expanded));
    } else if response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        app.actions.push(Action::SetLyricsFullscreen(true));
    }
}

/// The click target of a card's chevron, at the middle of the card's bottom.
fn chevron_hit(bottom: egui::Pos2) -> Rect {
    let size = vec2(54.0, CHEVRON_HIT);
    Rect::from_center_size(bottom - vec2(0.0, CHEVRON_HIT / 2.0), size)
}

/// The first artist of the song. Whatever Spotify has not said is left out.
fn about_artist(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    let Some((id, name)) = now
        .artists
        .first()
        .and_then(|artist| Some((artist.id.clone()?, artist.name.clone())))
    else {
        return;
    };
    let palette = app.palette;
    let locale = app.locale;
    app.actions.push(Action::RequestArtistInfo(id.clone()));
    // Everything below is looked up by this song's artist, so the last
    // song's picture or words can never show under this one.
    let uri = format!("spotify:artist:{id}");
    let pixels = (ui.available_width() * ui.ctx().pixels_per_point()).ceil() as u32;
    // One of the artist's own photos, and not the one their page opens its
    // About card with when there is another.
    let gallery = app.artist_looks.get(&uri).map(|look| &look.gallery);
    let chosen = gallery
        .and_then(|gallery| gallery.get(1).or(gallery.first()))
        .cloned();
    let profile = app
        .info_artist(&id)
        .and_then(|artist| pick_image(&artist.images, pixels))
        .map(str::to_string);
    let pictured = chosen.is_some() || profile.is_some();
    // Their profile photo would only flash while the answer is on its way.
    let profile = profile.filter(|_| chosen.is_none() && !app.awaits_artist_look(&uri));
    let listeners = app.play_counts.get(&uri).copied();
    let biography = app.artist_biographies.get(&uri).cloned();
    let following = app.is_saved(&uri).unwrap_or(false);

    card(ui, palette.surface, |ui| {
        let heading = gettext(locale, "About the artist");
        let mut open = false;
        if pictured {
            let pad = f32::from(CARD_PAD);
            let width = ui.available_width();
            let height = ((width + 2.0 * pad) * 0.58).clamp(128.0, 212.0);
            let (space, _) = ui.allocate_exact_size(vec2(width, height - pad), Sense::hover());
            let photo = space.expand2(vec2(pad, 0.0)).with_min_y(space.top() - pad);
            let hit = ui.interact(photo, ui.scope_id().with("portrait"), Sense::click());
            hit.widget_info(|| WidgetInfo::labeled(Role::Link, true, &name));
            // Dark under the caption, which is then readable even over a very
            // light photograph.
            const SHADE: f32 = 94.0;
            let radius = f32::from(RADIUS);
            // Half as large again, as a tall photo loses that to the frame.
            let size = Vec2::splat(photo.width() * 1.5);
            let own = chosen
                .as_deref()
                .filter(|_| ui.is_rect_visible(photo))
                .and_then(|url| widgets::ready_copy(ui, url, size, app.backend.art()));
            if let Some(texture) = own {
                ui.painter().add(widgets::shaded_cover(
                    texture.id,
                    cropped(texture.size, photo.size(), PHOTO_FOCUS),
                    Color32::WHITE,
                    photo,
                    radius,
                    SHADE,
                    ui.pixels_per_point(),
                ));
            } else {
                widgets::paint_cover_with_thumbnail(
                    ui,
                    &palette,
                    widgets::CoverSources {
                        requested: profile.as_deref(),
                        shade: SHADE,
                        ..Default::default()
                    },
                    photo,
                    radius,
                    Icon::User,
                    Some(app.backend.art()),
                );
            }
            let mut caption = ui.new_child(UiBuilder::new().max_rect(space));
            theme::text(&mut caption, heading, theme::bold(16.0), Color32::WHITE);
            theme::focus_ring(ui, &hit);
            open = hit
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked();
        } else {
            theme::text(ui, heading, theme::bold(16.0), palette.text);
        }
        ui.add_space(6.0);
        egui::Sides::new().shrink_left().show(
            ui,
            |ui| {
                open |= theme::link(ui, &name, theme::semibold(16.0), palette.text)
                    .on_hover_text(&name)
                    .clicked();
            },
            |ui| {
                let label = follow_label(locale, following);
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(label.as_ref())
                                .font(theme::semibold(13.0))
                                .color(palette.text),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(egui::Stroke::new(1.0, palette.dim))
                        .corner_radius(14)
                        .min_size(vec2(72.0, 28.0)),
                    )
                    .clicked()
                {
                    app.actions.push(Action::ToggleSaved(uri.clone()));
                }
            },
        );
        if open {
            app.actions.push(Action::Open(Page::Artist(id.clone())));
        }
        if let Some(listeners) = listeners {
            let text = short_listeners_label(locale, listeners);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(text)
                        .font(theme::regular(14.0))
                        .color(palette.secondary),
                )
                .wrap(),
            );
        }
        if let Some(biography) = biography {
            ui.add_space(4.0);
            about_text(app, ui, &id, &biography);
        }
    });
}

/// The biography's first lines, and the whole of it on request.
fn about_text(app: &App, ui: &mut egui::Ui, artist: &str, biography: &str) {
    let palette = app.palette;
    let key = egui::Id::unique(("song-info-biography", artist));
    let expanded = ui.data(|data| data.get_temp::<bool>(key).unwrap_or(false));
    let rows = if expanded {
        usize::MAX
    } else {
        BIOGRAPHY_LINES
    };
    let galley = widgets::ellipsized(
        ui,
        biography,
        theme::regular(13.0),
        palette.secondary,
        ui.available_width(),
        rows,
    );
    let longer = expanded || galley.elided;
    // A press anywhere on the words opens or closes them, as the chevron
    // does. Only the chevron takes the keyboard's focus.
    let words = ui.add(
        egui::Label::new(galley)
            .selectable(false)
            .show_tooltip_when_elided(false)
            .sense(if longer { Sense::CLICK } else { Sense::hover() }),
    );
    let label = if expanded {
        gettext(app.locale, "Show less")
    } else {
        gettext(app.locale, "See more")
    };
    if !longer {
        return;
    }
    // The chevron stands at the card's very bottom, in its margin, as the
    // lyrics card's does.
    let pad = f32::from(CARD_PAD);
    let size = vec2(ui.available_width(), CHEVRON_FOOT - pad);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let bottom = rect.center_bottom() + vec2(0.0, pad);
    let hit = chevron_hit(bottom);
    let button = ui.interact(hit, key.with("toggle"), Sense::click());
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, label.as_ref()));
    let t = crate::motion::hover(ui.ctx(), button.id, button.hovered());
    theme::paint_icon(
        ui,
        if expanded {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        },
        hit.with_min_y(bottom.y - CHEVRON_FOOT),
        18.0 * (1.0 + 0.1 * t),
        crate::motion::blend(palette.secondary, palette.text, t),
    );
    theme::focus_ring(ui, &button);
    let top = words.rect.top();
    let pressed = words
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked();
    if button
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
        .clicked()
        || pressed
    {
        ui.data_mut(|data| data.insert_temp(key, !expanded));
        if expanded {
            // The words above the chevron go: keep the name and first lines
            // in view rather than whatever moves up in their place.
            let keep = Rect::from_x_y_ranges(rect.x_range(), top - 60.0..=top + 90.0);
            ui.scroll_to_rect(keep, None);
        }
    }
}

/// The song that plays next, as the queue shows it.
fn next_in_queue(app: &mut App, ui: &mut egui::Ui) {
    if app.queue.get().is_none_or(|queue| queue.queue.is_empty()) {
        return;
    }
    let palette = app.palette;
    let locale = app.locale;
    card(ui, palette.surface, |ui| {
        let mut open = false;
        egui::Sides::new().shrink_left().show(
            ui,
            |ui| {
                theme::text(
                    ui,
                    gettext(locale, "Next in queue"),
                    theme::bold(16.0),
                    palette.text,
                );
            },
            |ui| {
                open = theme::link(
                    ui,
                    gettext(locale, "Open queue"),
                    theme::semibold(13.0),
                    palette.secondary,
                )
                .clicked();
            },
        );
        if open {
            app.actions.push(Action::ShowPanelTab(PanelTab::Queue));
        }
        ui.add_space(4.0);
        super::queue::queue_row(app, ui, super::queue::QueueRow::Queue(0), 0, true, 0.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::Line;

    fn lyrics(synced: bool, lines: &[(u32, &str)]) -> Lyrics {
        Lyrics {
            lines: lines
                .iter()
                .map(|(at, text)| Line {
                    at_ms: synced.then_some(*at),
                    text: text.to_string(),
                    words: Vec::new(),
                })
                .collect(),
            synced,
            instrumental: false,
        }
    }

    const WORDS: &[(u32, &str)] = &[
        (1_000, "one"),
        (2_000, ""),
        (3_000, "three"),
        (4_000, "four"),
    ];

    #[test]
    fn the_first_words_stay_at_the_top_until_there_is_room_for_history() {
        for expanded in [false, true] {
            let anchor = lyric_top(if expanded { 338.0 } else { 154.0 }, 24.0, expanded);
            assert_eq!(preview_start(0, anchor, |_| 32.0), (0, 0.0));
            assert_eq!(preview_start(1, anchor, |_| 32.0), (0, 0.0));
            let (first, top) = preview_start(8, anchor, |_| 32.0);
            assert!(first > 0 && top <= 0.0);
            assert!((top + (8 - first) as f32 * 32.0 - anchor).abs() < 0.01);
        }
        assert_eq!(preview_start(1, 48.0, |_| 72.0), (0, -24.0));
    }

    #[test]
    fn lyric_preview_centres_the_sung_line_and_leaves_history_above_it() {
        for line in [24.0, 48.0, 96.0] {
            assert_eq!(lyric_top(146.0, line, false) + line / 2.0, 73.0);
            assert!((lyric_top(326.0, line, true) + line / 2.0 - 326.0 / 3.0).abs() < 0.01);
        }
        assert_eq!(lyric_top(150.0, 150.0, true), 0.0);
        let words = lyrics(true, WORDS);
        let end = preview_lines(&words, 9000, 10);
        assert!(end.iter().position(|(_, sung)| *sung).unwrap() > 0);
    }

    #[test]
    fn the_preview_follows_timed_words() {
        let words = lyrics(true, WORDS);
        assert_eq!(
            preview_lines(&words, 0, 3),
            [("one", false), ("\u{266a}", false), ("three", false)]
        );
        assert_eq!(
            preview_lines(&words, 2_500, 4),
            [
                ("one", false),
                ("♪", true),
                ("three", false),
                ("four", false)
            ]
        );
        assert_eq!(
            preview_lines(&words, 9_000, 10).last(),
            Some(&("four", true))
        );
        assert_eq!(next_line_in(&words, 0), Some(Duration::from_millis(1_001)));
        assert_eq!(
            next_line_in(&words, 2_500),
            Some(Duration::from_millis(501))
        );
        assert_eq!(next_line_in(&words, 9_000), None);
    }

    #[test]
    fn the_preview_of_untimed_words_is_their_first_lines() {
        let words = lyrics(false, WORDS);
        assert_eq!(
            preview_lines(&words, 9_000, 3),
            [("one", false), ("three", false), ("four", false)]
        );
        assert_eq!(next_line_in(&words, 0), None);
    }

    #[test]
    fn there_is_no_preview_without_words() {
        assert!(preview_lines(&lyrics(true, &[]), 0, 3).is_empty());
        let mut instrumental = lyrics(true, WORDS);
        instrumental.instrumental = true;
        assert!(preview_lines(&instrumental, 1_500, 3).is_empty());
    }
}
