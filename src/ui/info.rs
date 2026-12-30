//! Now Playing. Keep the current track visible above its lyrics and related music.
use std::time::Duration;

use egui::accesskit::Role;
use egui::{Align, Layout, Margin, Rect, Sense, UiBuilder, WidgetInfo, pos2, vec2};

use crate::api::models::pick_image;
use crate::app::{App, NowPlaying};
use crate::i18n::gettext;
use crate::lyrics::Lyrics;
use crate::model::{Action, Loadable, Page, PanelTab};
use crate::theme::{self, Icon};

use super::artist::{follow_label, monthly_listeners_label};
use super::widgets;

/// Bound text layout to the visible neighbourhood, including the previous lines.
const HISTORY: usize = 5;
/// How many lines of a biography show before "See more".
const BIOGRAPHY_LINES: usize = 4;
const SECTION_GAP: f32 = 5.0;
const PICTURE: f32 = 80.0;

pub(super) fn contents(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let corner = ui.available_rect_before_wrap().right_top() + vec2(-22.0, 22.0);
    let Some(now) = app.now_playing() else {
        widgets::empty_state(
            ui,
            &palette,
            Icon::Info,
            &gettext(app.locale, "Nothing playing"),
            &gettext(app.locale, "Play something to see details about it."),
        );
        collapse(app, ui, corner);
        return;
    };
    widgets::EdgeList::new(ui, theme::SIDE_PANEL_PADDING).autoscroll(
        ui,
        "info-scroll",
        egui::ScrollArea::vertical().auto_shrink([false, false]),
        egui::Vec2b::new(false, true),
        |ui| {
            cover(app, ui, &now);
            if !now.is_episode {
                lyrics_card(app, ui, &now);
                song_dna(app, ui);
                about_artist(app, ui, &now);
            }
            next_in_queue(app, ui);
        },
    );
    collapse(app, ui, corner);
}

fn collapse(app: &mut App, ui: &mut egui::Ui, center: egui::Pos2) {
    let rect = Rect::from_center_size(center, vec2(30.0, 30.0));
    let hit = ui.interact(
        rect,
        ui.scope_id().with("close-now-playing"),
        Sense::click(),
    );
    let label = gettext(app.locale, "Close");
    hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, label.as_ref()));
    ui.painter().circle_filled(
        center,
        15.0,
        egui::Color32::from_black_alpha(if hit.hovered() { 220 } else { 155 }),
    );
    theme::paint_icon(ui, Icon::X, rect, 16.0, egui::Color32::WHITE);
    theme::focus_ring(ui, &hit);
    if hit
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
        .clicked()
    {
        app.actions.push(Action::ToggleInfoPanel);
    }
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
        10.0,
    );
    // Follow the same quarter circles as the artwork at the foot of the shade.
    let mut mesh = egui::Mesh::default();
    let top = rect.top() + side * 0.35;
    for x in [rect.left(), rect.right()] {
        mesh.colored_vertex(pos2(x, top), egui::Color32::TRANSPARENT);
    }
    for i in 0..=10_u32 {
        let angle = i as f32 * std::f32::consts::FRAC_PI_2 / 10.0;
        let inset = 10.0 * (1.0 - angle.cos());
        let y = rect.bottom() - 10.0 + 10.0 * angle.sin();
        let shade =
            egui::Color32::from_black_alpha((235.0 * (y - top) / (rect.bottom() - top)) as u8);
        mesh.colored_vertex(pos2(rect.left() + inset, y), shade);
        mesh.colored_vertex(pos2(rect.right() - inset, y), shade);
        let k = i * 2;
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
    ui.painter().add(egui::Shape::mesh(mesh));
    if let Some(page) = page {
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
            app.actions.push(Action::Open(page));
        }
    }

    let white = egui::Color32::WHITE;
    let left = rect.left() + 16.0;
    let width = side - 32.0;
    let text_width = width - if now.is_episode { 0.0 } else { 36.0 };
    let title = widgets::ellipsized(
        ui,
        &now.title,
        theme::bold((side * 0.083).clamp(21.0, 27.0)),
        white,
        text_width,
        2,
    );
    let subtitle = widgets::ellipsized(
        ui,
        &now.subtitle,
        theme::semibold(14.0),
        egui::Color32::from_gray(225),
        text_width,
        1,
    );
    let height = title.size().y + subtitle.size().y + 3.0;
    let top = pos2(left, rect.bottom() - height - 16.0);
    let mut labels = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_size(top, vec2(text_width, height)))
            .layout(Layout::top_down(Align::Min)),
    );
    labels.spacing_mut().item_spacing.y = 3.0;
    labels
        .add(egui::Label::new(title).selectable(false))
        .on_hover_text(&now.title);
    let artist = now
        .artists
        .first()
        .and_then(|a| a.id.clone())
        .map(Page::Artist)
        .or_else(|| now.show_id.clone().map(Page::Show));
    if labels
        .add(
            egui::Label::new(subtitle)
                .selectable(false)
                .sense(Sense::click()),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(&now.subtitle)
        .clicked()
        && let Some(page) = artist
    {
        app.actions.push(Action::Open(page));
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
                .max_rect(Rect::from_min_size(
                    pos2(top.x + width - 30.0, rect.bottom() - 48.0),
                    vec2(30.0, 30.0),
                ))
                .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
        );
        let response = theme::icon_button(
            &mut cell,
            icon,
            18.0,
            if saved { color } else { white },
            hover,
            &tooltip,
        );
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
        .corner_radius(10)
        .inner_margin(Margin::same(11))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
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
                    theme::text(ui, "SongDNA", theme::bold(16.0), palette.text);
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
                for (line, offset, font, color) in [
                    (&song.title, 3.0, theme::semibold(14.0), palette.text),
                    (&song.artist, 23.0, theme::regular(13.0), palette.secondary),
                ] {
                    let text = widgets::ellipsized(ui, line, font, color, rect.width() - 54.0, 1);
                    ui.painter()
                        .galley(rect.min + vec2(54.0, offset), text, color);
                }
                theme::focus_ring(ui, &hit);
                open |= hit
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(&song.disambiguation)
                    .clicked();
            }
            if !people.is_empty() {
                ui.add_space(6.0);
                theme::text(
                    ui,
                    gettext(locale, "Contributors"),
                    theme::semibold(14.0),
                    palette.text,
                );
            }
            for person in people {
                ui.add_space(3.0);
                if theme::link(ui, person.name, theme::semibold(14.0), palette.text).clicked() {
                    if person.id.starts_with("spotify:artist:") {
                        app.actions.push(Action::OpenLink(person.id));
                    } else {
                        open = true;
                    }
                }
                let roles = person
                    .roles
                    .iter()
                    .map(|role| super::sample_connections::role_name(locale, role))
                    .collect::<Vec<_>>()
                    .join(" · ");
                theme::text(ui, roles, theme::regular(13.0), palette.secondary);
            }
        });
    }
    if open {
        app.actions.push(Action::SampleConnections(query));
    }
}

/// Include enough history for either size, even at the end of the song.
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
            .skip(active.unwrap_or(0).saturating_sub(HISTORY))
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

/// A few of the song's words; choosing the card shows them all.
fn lyrics_card(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    let tint = app
        .tint_for(now.art_url.as_deref())
        .unwrap_or(app.palette.accent);
    // Only the playing song's words, never the last one's while they load.
    if app.lyrics_uri.as_deref() != Some(now.uri.as_str()) {
        return;
    }
    let Loadable::Loaded(Some(lyrics)) = &app.lyrics else {
        return;
    };
    let key = egui::Id::unique("now-playing-lyrics-expanded");
    let expanded = ui.data(|d| d.get_temp::<bool>(key).unwrap_or_default());
    let lines = preview_lines(lyrics, now.position_ms, if expanded { 17 } else { 10 });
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
    const PAD: f32 = 11.0;
    const GAP: f32 = 5.0;
    ui.add_space(SECTION_GAP);
    let width = ui.available_width();
    let inner = width - 2.0 * PAD;
    let white = egui::Color32::WHITE;
    let quiet = egui::Color32::from_white_alpha(122);
    let wrap = |text: &str, color| {
        crate::bidi::layout(
            ui.painter(),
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
    let active = lyrics.active_line(now.position_ms);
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
    let words: Vec<_> = lines
        .iter()
        .enumerate()
        .map(|(i, (text, sung))| {
            let weight = if !lyrics.synced {
                1.0
            } else if *sung {
                progress
            } else if i + 1 == index {
                1.0 - progress
            } else {
                0.0
            };
            wrap(text, quiet.lerp_to_gamma(white, weight))
        })
        .collect();
    let head = widgets::ellipsized(ui, &title, theme::semibold(12.0), white, inner - 30.0, 1);
    let body = (if expanded { 326.0_f32 } else { 146.0_f32 }).max(words[index].size().y);
    let (rect, response) = ui.allocate_exact_size(vec2(width, body + 44.0), Sense::click());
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
    let fill =
        egui::Color32::BLACK.lerp_to_gamma(tint, if response.hovered() { 0.46 } else { 0.40 });
    ui.painter().rect_filled(rect, 10.0, fill);
    theme::focus_ring(ui, &response);
    ui.painter().galley(rect.min + vec2(PAD, PAD), head, white);
    let toggle = Rect::from_center_size(rect.right_top() + vec2(-20.0, 17.0), vec2(32.0, 30.0));
    let button = ui.interact(toggle, key, Sense::click());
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
        toggle,
        17.0,
        white,
    );
    theme::focus_ring(ui, &button);
    let clip = Rect::from_min_max(rect.min + vec2(PAD, 33.0), rect.max - vec2(PAD, PAD));
    let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
    let mut y = clip.top();
    if active.is_some() {
        let target = lyric_top(body, words[index].size().y, expanded);
        y += target - words[..index].iter().map(|w| w.size().y + GAP).sum::<f32>();
        if shifting {
            let last = words[index - 1].size().y;
            let travel = lyric_top(body, last, expanded) + last + GAP - target;
            y += (1.0 - progress) * travel;
        }
    }
    for line in words {
        if y >= clip.bottom() {
            break;
        }
        let x = if line.job.halign == Align::RIGHT {
            clip.right()
        } else {
            clip.left()
        };
        let h = line.size().y;
        painter.galley(pos2(x, y), line, white);
        y += h + GAP;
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
    let picture = app
        .info_artist(&id)
        .and_then(|artist| pick_image(&artist.images, 160))
        .map(str::to_string);
    let listeners = app.play_counts.get(&uri).copied();
    let biography = app.artist_biographies.get(&uri).cloned();
    let following = app.is_saved(&uri).unwrap_or(false);

    card(ui, palette.surface, |ui| {
        theme::text(
            ui,
            gettext(locale, "About the artist"),
            theme::semibold(14.0),
            palette.text,
        );
        ui.add_space(8.0);
        ui.horizontal_top(|ui| {
            if let Some(url) = &picture {
                let (rect, _) = ui.allocate_exact_size(vec2(PICTURE, PICTURE), Sense::hover());
                widgets::paint_cover(
                    ui,
                    &palette,
                    Some(url),
                    rect,
                    PICTURE / 2.0,
                    Icon::User,
                    Some(app.backend.art()),
                );
                ui.add_space(4.0);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if theme::link(ui, &name, theme::semibold(16.0), palette.text).clicked() {
                    app.actions.push(Action::Open(Page::Artist(id.clone())));
                }
                if let Some(listeners) = listeners {
                    let text = monthly_listeners_label(locale, listeners);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(text)
                                .font(theme::regular(12.5))
                                .color(palette.secondary),
                        )
                        .wrap(),
                    );
                }
                let label = follow_label(locale, following);
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(label.as_ref()).font(theme::semibold(12.0)),
                        )
                        .fill(palette.surface_hover)
                        .corner_radius(12)
                        .min_size(vec2(64.0, 24.0)),
                    )
                    .clicked()
                {
                    app.actions.push(Action::ToggleSaved(uri.clone()));
                }
            });
        });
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
    ui.add(egui::Label::new(galley));
    let label = if expanded {
        gettext(app.locale, "Show less")
    } else {
        gettext(app.locale, "See more")
    };
    if longer && theme::link(ui, label, theme::semibold(13.0), palette.text).clicked() {
        ui.data_mut(|data| data.insert_temp(key, !expanded));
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
                    theme::semibold(14.0),
                    palette.text,
                );
            },
            |ui| {
                open = theme::link(
                    ui,
                    gettext(locale, "Open queue"),
                    theme::semibold(12.5),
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
