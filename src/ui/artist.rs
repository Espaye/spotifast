//! The artist page.

use std::sync::Arc;

use crate::api::models::{Artist, PlayableItem, pick_image};
use crate::app::App;
use crate::i18n::{Locale, gettext, ngettext, pgettext};
use crate::model::{Action, ArtistPage, Dialog, DiscographyFilter, Loadable, Page, RowContext};
use crate::theme::{self, Icon};
use crate::util;

use super::collection::{
    Actions, Hero, HeroArt, Table, ViewOptions, actions_row, disabled_actions_row, hero,
    hero_images, liked_row, prepare_table_view, remember_table_items, songs_and_duration, table,
    table_items_hit, total_duration,
};
use super::widgets::{self, PAGE_PADDING, TrackRow};

use egui::{Align, Color32, Rect, Sense, Vec2, pos2, vec2};

/// How far the hero reaches down from the top of the page.
pub(super) const HERO_HEIGHT: f32 = 340.0;
/// What the page's frame leaves above its content once it has arrived.
const PAGE_TOP: f32 = 4.0;
/// A page this narrow puts the liked songs under the popular ones.
const ONE_COLUMN: f32 = 820.0;
/// How many lines of the biography show before a click opens the rest.
const BIOGRAPHY_ROWS: usize = 3;

/// Draws the artist page and keeps discography loading placeholders in place.
pub fn show(app: &mut App, ui: &mut egui::Ui, id: &str) {
    if !app.artist_pages.contains_key(id) {
        app.ensure_loaded(Page::Artist(id.to_string()));
    }
    // Asked before the page is taken out, as its photo gives the colour.
    let tint = super::page_tint(app);
    let Some(page) = app.artist_pages.remove(id) else {
        return;
    };
    let preview =
        super::loading_preview(ui.ctx(), id, &page.artist, || app.known_artist(id).cloned());
    let palette = app.palette;
    let locale = app.locale;
    match &page.artist {
        Loadable::Loaded(artist) => {
            artist_hero(app, ui, artist, tint);
            artist_actions(app, ui, artist);
            // The same overview supplies both play counts and the upcoming release.
            app.actions
                .push(Action::RequestPlayCounts(artist.uri.clone()));
            // A popular song known to be liked tells of the list before the
            // liked songs it is in have loaded.
            let liked = app.liked_song_count_for_artist(&artist.id);
            let counted = app.liked_songs_counted();
            let has_liked = liked > 0
                || (!counted
                    && page.top_tracks.get().is_some_and(|tracks| {
                        tracks
                            .iter()
                            .any(|track| app.is_saved(&track.uri) == Some(true))
                    }));
            let liked = counted.then_some(liked);
            let width = ui.available_width();
            if has_liked && width + 2.0 * PAGE_PADDING > ONE_COLUMN {
                let left = ((width - 32.0) * 1.7 / 2.7).floor();
                let right = width - 32.0 - left;
                let spacing = ui.spacing().item_spacing;
                let column = egui::Layout::top_down(Align::Min);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 32.0;
                    ui.allocate_ui_with_layout(vec2(left, 0.0), column, |ui| {
                        ui.spacing_mut().item_spacing = spacing;
                        ui.set_width(left);
                        popular(app, ui, id, artist, &page);
                    });
                    ui.allocate_ui_with_layout(vec2(right, 0.0), column, |ui| {
                        ui.spacing_mut().item_spacing = spacing;
                        ui.set_width(right);
                        your_liked_songs(app, ui, artist, liked);
                    });
                });
            } else {
                popular(app, ui, id, artist, &page);
                if has_liked {
                    ui.add_space(SECTION_GAP);
                    your_liked_songs(app, ui, artist, liked);
                }
            }

            if let Some(upcoming) = app.artist_prereleases.get(&artist.uri).cloned()
                && upcoming.is_upcoming(jiff::Timestamp::now().as_second())
            {
                ui.add_space(SECTION_GAP);
                upcoming_release(app, ui, &upcoming);
            }

            // Discography.
            ui.add_space(SECTION_GAP);
            heading(ui, &palette, &gettext(locale, "Discography"));
            ui.add_space(4.0);
            let labels: Vec<_> = DiscographyFilter::ALL
                .iter()
                .map(|f| (*f, f.label(locale)))
                .collect();
            let options: Vec<(DiscographyFilter, &str)> = labels
                .iter()
                .map(|(filter, label)| (*filter, label.as_ref()))
                .collect();
            if let Some(filter) = widgets::chips(ui, &palette, &options, page.filter) {
                app.actions.push(Action::SetDiscographyFilter {
                    artist_id: id.to_string(),
                    filter,
                });
            }
            ui.add_space(2.0);
            // Reserve the previous list's height while a new category loads.
            // Its cards disappear immediately so they always match the chip.
            let height_id = ui.make_persistent_id(("discography-height", id));
            let list = page.albums.get(page.filter.groups());
            let loading = list.is_none_or(|list| !list.loaded_once && list.error.is_none());
            let previous = ui
                .ctx()
                .data(|data| data.get_temp::<(f32, usize)>(height_id));
            let discography = ui.scope(|ui| {
                if loading {
                    ui.set_min_height(previous.map_or(0.0, |(height, _)| height));
                }
                match list {
                    Some(list) if !loading => {
                        let mut seen = std::collections::HashSet::new();
                        let albums: Vec<_> = list
                            .items
                            .iter()
                            .filter(|album| seen.insert(album.name.to_lowercase()))
                            .collect();
                        widgets::grid(ui, |ui| {
                            for album in &albums {
                                let subtitle = format!(
                                    "{} • {}",
                                    album.year().unwrap_or(""),
                                    app.album_kind_label(album)
                                );
                                let context_here = app.current_context_uri().as_deref()
                                    == Some(album.uri.as_str());
                                let playing_here = context_here && app.believed_playing();
                                let card_art = app.art_px(widgets::CARD_ART);
                                let card = widgets::card(
                                    ui,
                                    app,
                                    pick_image(&album.images, card_art),
                                    &album.name,
                                    subtitle.trim_start_matches(" • "),
                                    widgets::CardCover::square(playing_here),
                                );
                                widgets::set_album_drag(
                                    ui.ctx(),
                                    &card.response,
                                    &album.uri,
                                    &album.name,
                                    pick_image(&album.images, card_art),
                                );
                                if card.play {
                                    if context_here {
                                        app.actions.push(Action::TogglePlay);
                                    } else {
                                        app.actions.push(Action::PlayContext {
                                            uri: album.uri.clone(),
                                            offset_uri: None,
                                            offset_index: None,
                                        });
                                    }
                                }
                                if card.clicked {
                                    app.actions
                                        .push(Action::Open(Page::Album(album.id.clone())));
                                } else if widgets::rested_on(ui, &card.response) {
                                    app.actions.push(Action::PreloadAlbum(album.id.clone()));
                                }
                                fastframe_ui::Menu::new()
                                    .id(ui.make_persistent_id(("discography-menu", &album.uri)))
                                    .show_context(&card.response, |ui| {
                                        widgets::context_menu_items(
                                            ui,
                                            app,
                                            &album.uri,
                                            &album.name,
                                            None,
                                        )
                                    });
                            }
                        });
                        if list.loading {
                            widgets::loading_row(ui, &palette, app.locale);
                        } else if let Some(error) = &list.error {
                            let error = error.clone();
                            widgets::error_row(ui, app, &error, None);
                        } else if list.items.is_empty() {
                            theme::subtle(
                                ui,
                                &palette,
                                &gettext(locale, "Nothing in this category."),
                            );
                        } else if list.can_load_more() {
                            ui.add_space(8.0);
                            if theme::soft_button(
                                ui,
                                &palette,
                                None,
                                &gettext(locale, "Load more"),
                                false,
                            )
                            .clicked()
                            {
                                app.actions
                                    .push(Action::LoadMoreArtistAlbums(id.to_string()));
                            }
                        }
                        albums.len()
                    }
                    _ => {
                        let count = previous.map_or(6, |(_, count)| count.max(1));
                        widgets::grid(ui, |ui| {
                            widgets::skeleton_cards_filling(
                                ui,
                                &palette,
                                app.locale,
                                count,
                                false,
                                previous.map_or(0.0, |(height, _)| height),
                            )
                        });
                        count
                    }
                }
            });
            if !loading {
                ui.ctx().data_mut(|data| {
                    data.insert_temp(
                        height_id,
                        (discography.response.rect.height(), discography.inner),
                    );
                });
            }

            // Related.
            if let Loadable::Loaded(related) = &page.related
                && !related.is_empty()
            {
                let artist_label = gettext(locale, "Artist");
                let title = gettext(locale, "Fans also like");
                ui.add_space(SECTION_GAP);
                heading(ui, &palette, &title);
                widgets::shelf_cards(ui, &palette, locale, "related", |ui| {
                    for artist in related {
                        let context_here =
                            app.current_context_uri().as_deref() == Some(artist.uri.as_str());
                        let playing_here = context_here && app.believed_playing();
                        let card_art = app.art_px(widgets::CARD_ART);
                        let card = widgets::card(
                            ui,
                            app,
                            pick_image(&artist.images, card_art),
                            &artist.name,
                            &artist_label,
                            widgets::CardCover::portrait(playing_here),
                        );
                        if card.play {
                            if context_here {
                                app.actions.push(Action::TogglePlay);
                            } else {
                                app.actions.push(Action::PlayContext {
                                    uri: artist.uri.clone(),
                                    offset_uri: None,
                                    offset_index: None,
                                });
                            }
                        }
                        if card.clicked {
                            app.actions
                                .push(Action::Open(Page::Artist(artist.id.clone())));
                        }
                        fastframe_ui::Menu::new()
                            .id(ui.make_persistent_id(("related-artist-menu", &artist.uri)))
                            .show_context(&card.response, |ui| {
                                widgets::context_menu_items(
                                    ui,
                                    app,
                                    &artist.uri,
                                    &artist.name,
                                    None,
                                )
                            });
                    }
                });
            }

            about(app, ui, artist);
        }
        Loadable::Loading | Loadable::NotLoaded => {
            if let Some(artist) = &preview {
                artist_hero(app, ui, artist, tint);
            } else {
                ui.add_space(40.0);
            }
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
                if let Some(artist) = &preview {
                    ui.add_enabled_ui(false, |ui| artist_actions(app, ui, artist));
                }
                widgets::skeleton_rows(ui, &palette, app.locale, 5);
            }
        }
        Loadable::Failed(error) => {
            let error = error.clone();
            if let Some(artist) = &preview {
                artist_hero(app, ui, artist, tint);
            } else {
                ui.add_space(40.0);
            }
            if !app.network_reachable
                || error.contains("network error")
                || error.contains("Network connection error")
            {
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
                if let Some(artist) = &preview {
                    ui.add_enabled_ui(false, |ui| artist_actions(app, ui, artist));
                }
                widgets::error_row(ui, app, &error, Some(Page::Artist(id.to_string())));
            }
        }
    }
    app.artist_pages.insert(id.to_string(), page);
}

/// The space above a section of the page, beside the gap every widget has.
pub(super) const SECTION_GAP: f32 = 24.0;

/// A section's heading on an artist's page and a listener's profile.
pub(super) fn heading(ui: &mut egui::Ui, palette: &theme::Palette, label: &str) {
    theme::text(ui, label, theme::bold(21.0), palette.text);
}

/// The artist's popular songs: five, or all Spotify gives on request.
fn popular(app: &mut App, ui: &mut egui::Ui, id: &str, artist: &Artist, page: &ArtistPage) {
    let palette = app.palette;
    let locale = app.locale;
    heading(ui, &palette, &gettext(locale, "Popular"));
    ui.add_space(2.0);
    match &page.top_tracks {
        Loadable::Loaded(tracks) if !tracks.is_empty() => {
            let uris: Arc<[String]> = tracks
                .iter()
                .map(|track| track.uri.clone())
                .collect::<Vec<_>>()
                .into();
            let context = RowContext::Uris(Arc::clone(&uris));
            let items: Vec<PlayableItem> =
                tracks.iter().cloned().map(PlayableItem::Track).collect();
            let limit = if page.show_all_top { items.len() } else { 5 };
            let show_plays = app.has_play_counts(&artist.uri);
            let thin = app.settings.tracklist_compact;
            ui.add_enabled_ui(app.network_reachable, |ui| {
                if !app.network_reachable {
                    ui.multiply_opacity(0.55);
                }
                ui.spacing_mut().item_spacing.y = 0.0;
                for (index, item) in items.iter().take(limit).enumerate() {
                    let row = TrackRow {
                        index,
                        number: Some(index + 1),
                        item,
                        context: &context,
                        show_cover: !thin,
                        show_album: false,
                        added_at: None,
                        added_by: None,
                        added_by_id: None,
                        show_added_by: false,
                        show_plays,
                        show_released: false,
                        show_duration: true,
                        compact: false,
                        thin,
                        shift: 0.0,
                        picked: false,
                        picked_songs: &[],
                        picked_positions: &[],
                        position: None,
                        show_saved_heart: true,
                    };
                    if thin {
                        widgets::track_row(ui, app, row);
                    } else {
                        popular_row(app, ui, &row);
                    }
                }
            });
            if items.len() > 5
                && see_more(
                    ui,
                    &palette,
                    &if page.show_all_top {
                        gettext(locale, "Show less")
                    } else {
                        gettext(locale, "See more")
                    },
                )
            {
                app.actions.push(Action::ToggleShowAllTop(id.to_string()));
            }
        }
        Loadable::Loaded(_) => {
            theme::subtle(ui, &palette, &gettext(locale, "No popular songs to show."));
        }
        Loadable::Loading | Loadable::NotLoaded => widgets::skeleton_rows(ui, &palette, locale, 5),
        Loadable::Failed(error) => {
            let error = error.clone();
            widgets::error_row(ui, app, &error, None);
        }
    }
}

/// The quiet line under the popular songs that shows more or fewer of them;
/// true when it was clicked.
fn see_more(ui: &mut egui::Ui, palette: &theme::Palette, label: &str) -> bool {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        theme::semibold(13.0),
        Color32::PLACEHOLDER,
    );
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(24.0, 20.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let t = crate::motion::hover(ui.ctx(), response.id, response.hovered());
    let color = crate::motion::blend(palette.secondary, palette.text, t);
    ui.painter()
        .galley(rect.min + vec2(12.0, 10.0), galley, color);
    theme::focus_ring(ui, &response);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// A popular song: taller than a song list's row, its play count set right
/// against the heart. It plays, drags and opens its menu as every song row
/// does.
fn popular_row(app: &mut App, ui: &mut egui::Ui, row: &TrackRow<'_>) {
    const HEIGHT: f32 = 54.0;
    let palette = app.palette;
    let id = ui
        .unique_id()
        .with(("popular-row", row.item.uri(), row.index));
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), HEIGHT));
    let response = ui.interact(rect, id, Sense::click_and_drag());
    widgets::row_widget_info(ui, app, row, &response);
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if !ui.is_rect_visible(rect) && !response.has_focus() && !response.clicked() {
        return;
    }
    widgets::start_row_drag(ui, app, row, &response);
    let look = widgets::row_look(ui, app, row, rect, &response);
    widgets::paint_row_fill(ui, &palette, rect, false, look.hovered, true);
    let opacity = ui.opacity();
    if widgets::row_faded(row, &look) {
        ui.multiply_opacity(widgets::UNAVAILABLE_ROW_OPACITY);
    }
    let cell = |left: f32, width: f32| {
        Rect::from_min_size(pos2(left, rect.top()), vec2(width, rect.height()))
    };
    let number = cell(rect.left() + 8.0, 30.0);
    let spinner = Some(id.with("spinner"));
    widgets::number_cell(ui, app, row, &look, number, spinner);
    let cover = cell(number.right() + 4.0, 42.0);
    widgets::cover_cell(ui, app, row, &look, cover, false, None);

    let more = cell(rect.right() - 8.0 - 36.0, 36.0);
    let duration = cell(more.left() - 52.0, 52.0);
    let heart = cell(duration.left() - 36.0, 36.0);
    let mut title_right = heart.left() - 8.0;
    // The title needs the room more than the play count does.
    if row.show_plays && rect.width() > 430.0 {
        if let Some(plays) = app.play_counts.get(row.item.uri()) {
            ui.painter().text(
                pos2(title_right, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                util::format_count(*plays),
                theme::regular(13.0),
                palette.secondary,
            );
        }
        title_right -= 110.0;
    }
    let title_left = cover.right() + 12.0;
    let title = Rect::from_min_max(
        pos2(title_left, rect.top()),
        pos2(title_right.max(title_left), rect.bottom()),
    );
    widgets::title_cell(ui, id.with("title"), app, row, &look, title, true);
    widgets::heart_cell(ui, app, row, &look, heart, id.with("heart"));
    widgets::duration_cell(ui, &palette, row, duration);
    widgets::more_cell(
        ui,
        app,
        row,
        &look,
        more,
        id.with("row-menu"),
        id.with("more"),
    );
    ui.set_opacity(opacity);
    widgets::row_clicks(ui, app, row, &look, &response, Some(number), false);
    crate::autoscroll::row(ui, &response);
}

/// Draws the Liked Songs sub-page for a single artist: their liked tracks in
/// liked order, playable and shuffleable like an ordinary track list.
pub fn liked_songs(app: &mut App, ui: &mut egui::Ui, id: &str) {
    let key = Page::ArtistLikedSongs(id.to_string());
    let palette = app.palette;
    let locale = app.locale;
    let revision = app.library.liked.revision;
    let names = app.user_names_revision;
    let items = if let Some(items) = table_items_hit(app, &key, revision, revision, names) {
        items
    } else {
        let rows = app
            .library
            .liked
            .items
            .iter()
            .filter(|saved| {
                saved
                    .track
                    .artists
                    .iter()
                    .any(|artist| artist.id.as_deref() == Some(id))
            })
            .map(liked_row)
            .collect();
        remember_table_items(app, key.clone(), revision, revision, names, rows)
    };
    let artist = app
        .artist_pages
        .get(id)
        .and_then(|page| page.artist.get())
        .or_else(|| app.known_artist(id))
        .cloned();
    let artist_name = artist
        .as_ref()
        .map(|a| a.name.clone())
        .or_else(|| {
            items.first().and_then(|(item, _, _)| match item {
                PlayableItem::Track(track) => track
                    .artists
                    .iter()
                    .find(|a| a.id.as_deref() == Some(id))
                    .map(|a| a.name.clone()),
                _ => None,
            })
        })
        .unwrap_or_default();
    let liked_title = if artist_name.is_empty() {
        gettext(locale, "Liked Songs").into_owned()
    } else {
        gettext(locale, "Liked songs by {artist}").replace("{artist}", &artist_name)
    };
    let mut byline = Vec::new();
    if !artist_name.is_empty() {
        byline.push((artist_name, Some(Page::Artist(id.to_string()))));
    }
    // More of them may be waiting in the songs not loaded yet.
    if app.liked_songs_counted() {
        let count = u32::try_from(items.len()).unwrap_or(u32::MAX);
        byline.push((
            songs_and_duration(locale, count, total_duration(&items)),
            None,
        ));
    }
    let images = artist
        .as_ref()
        .map(|a| hero_images(&a.images, None, false, HeroArt::of(app)))
        .unwrap_or_default();
    hero(
        app,
        ui,
        Hero {
            images,
            album_uri: None,
            liked: artist.as_ref().is_none_or(|a| a.images.is_empty()),
            kind: gettext(locale, "Liked Songs"),
            title: &liked_title,
            description: None,
            byline: byline.into_iter().map(Into::into).collect(),
            byline_tooltip: None,
            avatar: None,
            round: artist.as_ref().is_some_and(|a| !a.images.is_empty()),
        },
    );
    let context_uri = format!("spotifast:artist-liked:{id}");
    let filter_id = ui.make_persistent_id(("artist-liked-filter", id));
    let mut filter = ui
        .data(|data| data.get_temp::<String>(filter_id))
        .unwrap_or_default();
    let needle = filter.trim().to_lowercase();
    let sort = app.table_sorts.get(&key).copied();
    let table_view = prepare_table_view(
        ui,
        app,
        &key,
        &items,
        ViewOptions {
            needle: &needle,
            sort,
            plays_shown_rows: true,
        },
        revision,
    );
    let view_uris = table_view.view_uris.as_ref().map(Arc::clone);
    let actions = Actions {
        play_uri: Some(context_uri.clone()),
        view: view_uris,
        saved: None,
        saved_icons: (Icon::Heart, Icon::HeartFilled),
        saved_tooltips: Default::default(),
        owned_playlist: None,
        reload: None,
        name: &liked_title,
        save_radio: None,
        duplicates: None,
        plays_shown_rows: true,
    };
    if !app.network_reachable {
        disabled_actions_row(app, ui, actions, Some(&mut filter));
    } else {
        actions_row(app, ui, actions, Some(&mut filter));
    }
    ui.data_mut(|data| data.insert_temp(filter_id, filter.clone()));
    if items.is_empty() && !app.network_reachable && !app.liked_songs_counted() {
        widgets::empty_state(
            ui,
            &palette,
            Icon::WifiOff,
            &gettext(locale, "You're offline"),
            &gettext(
                locale,
                "Spotifast will reconnect automatically when your connection returns.",
            ),
        );
        return;
    }
    if items.is_empty() && app.liked_songs_counted() && !app.library.liked.loading {
        theme::subtle(
            ui,
            &palette,
            &gettext(locale, "No liked songs by this artist."),
        );
        return;
    }
    let uris: Arc<[String]> = items
        .iter()
        .map(|(item, _, _)| item.uri().to_string())
        .collect::<Vec<_>>()
        .into();
    let error = app.library.liked.error.clone();
    let can_load_more = app.library.liked.can_load_more() && app.network_reachable;
    // With no song of theirs yet the table has no end to scroll to, so ask
    // for the next songs here until one turns up.
    let searching = items.is_empty() && can_load_more && error.is_none();
    if searching {
        app.actions.push(Action::LoadMore(key.clone()));
    }
    let loading = app.library.liked.loading || searching;
    table(
        app,
        ui,
        Table {
            items: &items,
            row_offset: 0,
            pagination: None,
            context: RowContext::View {
                uris,
                context_uri,
                editable_playlist: None,
            },
            editable_playlist_name: None,
            show_album: true,
            show_cover: true,
            show_added: true,
            show_added_by: false,
            show_plays: false,
            page: key,
            loading,
            error: error.as_deref(),
            can_load_more,
            filter: &filter,
            items_revision: revision,
            plays_shown_rows: true,
        },
    );
}

fn artist_liked_count_label(locale: Locale, count: usize) -> String {
    let n = u32::try_from(count).unwrap_or(u32::MAX);
    ngettext(
        locale,
        // Translators: {count} is the number of liked songs by this artist.
        "You've liked {count} song",
        "You've liked {count} songs",
        n,
    )
    .replace("{count}", &util::format_count(count as u64))
}

/// The listener's liked songs by the artist, under their own heading.
fn your_liked_songs(app: &mut App, ui: &mut egui::Ui, artist: &Artist, count: Option<usize>) {
    heading(ui, &app.palette, &gettext(app.locale, "Your liked songs"));
    ui.add_space(2.0);
    liked_songs_row(app, ui, artist, count);
}

/// The way to the artist's liked songs. `count` is `None` while more of them
/// may be waiting in Liked Songs that are not loaded.
fn liked_songs_row(app: &mut App, ui: &mut egui::Ui, artist: &Artist, count: Option<usize>) {
    let palette = app.palette;
    let locale = app.locale;
    let title = gettext(locale, "Liked Songs");
    let subtitle = count.map(|count| artist_liked_count_label(locale, count));
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().min(440.0), 92.0),
        egui::Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            ui.is_enabled(),
            match &subtitle {
                Some(subtitle) => format!("{title}: {subtitle}"),
                None => title.to_string(),
            },
        )
    });
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    ui.painter().rect_filled(
        rect,
        theme::RADIUS as f32,
        if response.hovered() || response.has_focus() {
            palette.text.gamma_multiply(0.08)
        } else {
            egui::Color32::TRANSPARENT
        },
    );
    let avatar =
        egui::Rect::from_min_size(rect.min + egui::vec2(10.0, 10.0), egui::Vec2::splat(72.0));
    widgets::paint_cover(
        ui,
        &palette,
        pick_image(&artist.images, app.art_px(72.0)),
        avatar,
        36.0,
        Icon::User,
        Some(app.backend.art()),
    );
    // Small heart badge in the avatar's bottom-right corner.
    let badge_center = avatar.right_bottom() - egui::vec2(11.0, 11.0);
    ui.painter()
        .circle_filled(badge_center, 13.0, palette.accent);
    theme::paint_icon(
        ui,
        Icon::HeartFilled,
        egui::Rect::from_center_size(badge_center, egui::Vec2::splat(18.0)),
        14.0,
        palette.on_accent,
    );
    let left = avatar.right() + 14.0;
    let right = rect.right() - 12.0;
    let title_top = if subtitle.is_some() { 27.0 } else { 37.0 };
    let lines = [
        Some((
            title.as_ref(),
            title_top,
            theme::semibold(15.0),
            palette.text,
        )),
        subtitle
            .as_deref()
            .map(|text| (text, 49.0, theme::regular(13.0), palette.secondary)),
    ];
    for (text, y, font, color) in lines.into_iter().flatten() {
        let galley = widgets::ellipsized(ui, text, font, color, (right - left).max(1.0), 1);
        let x = if galley.job.halign == egui::Align::RIGHT {
            right
        } else {
            left
        };
        ui.painter()
            .galley(egui::pos2(x, rect.top() + y), galley, color);
    }
    if response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        app.actions
            .push(Action::Open(Page::ArtistLikedSongs(artist.id.clone())));
    }
}

fn upcoming_release(
    app: &mut App,
    ui: &mut egui::Ui,
    release: &crate::prerelease::UpcomingRelease,
) {
    let palette = app.palette;
    let heading = gettext(app.locale, "Release countdown");
    self::heading(ui, &palette, &heading);
    ui.add_space(4.0);
    let album_label = gettext(app.locale, "Album");
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().min(440.0), 96.0),
        egui::Sense::click_and_drag(),
    );
    widgets::set_album_drag(
        ui.ctx(),
        &response,
        &release.uri,
        &release.name,
        pick_image(&release.images, app.art_px(88.0)),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            ui.is_enabled(),
            format!("{heading}: {}", release.name),
        )
    });
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    ui.painter().rect_filled(
        rect,
        theme::RADIUS as f32,
        if response.hovered() || response.has_focus() {
            palette.surface_hover
        } else {
            egui::Color32::TRANSPARENT
        },
    );
    let cover = egui::Rect::from_min_size(rect.min + egui::vec2(0.0, 4.0), egui::Vec2::splat(88.0));
    widgets::paint_cover(
        ui,
        &palette,
        pick_image(&release.images, app.art_px(88.0)),
        cover,
        4.0,
        Icon::Music,
        Some(app.backend.art()),
    );
    let left = cover.right() + 12.0;
    let right = rect.right() - 12.0;
    for (text, y, font, color) in [
        (
            release.name.as_str(),
            28.0,
            theme::semibold(16.0),
            palette.text,
        ),
        (
            album_label.as_ref(),
            52.0,
            theme::regular(13.0),
            palette.secondary,
        ),
    ] {
        let galley = widgets::ellipsized(ui, text, font, color, (right - left).max(1.0), 1);
        let x = if galley.job.halign == egui::Align::RIGHT {
            right
        } else {
            left
        };
        ui.painter()
            .galley(egui::pos2(x, rect.top() + y), galley, color);
    }
    if response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(&release.name)
        .clicked()
    {
        app.actions.push(Action::OpenLink(release.uri.clone()));
    }
}

/// The hero: the artist's banner over its full width, or else their photo
/// fading in from the right, with the name, their place in the world and
/// what Spotify counts over it. It reaches past the page's padding to the
/// edges of the pane.
fn artist_hero(app: &mut App, ui: &mut egui::Ui, artist: &Artist, tint: Option<Color32>) {
    let palette = app.palette;
    let locale = app.locale;
    let look = app
        .artist_looks
        .get(&artist.uri)
        .cloned()
        .unwrap_or_default();
    let (content, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), HERO_HEIGHT - PAGE_TOP),
        Sense::hover(),
    );
    let area = Rect::from_min_max(
        content.min - vec2(PAGE_PADDING, PAGE_TOP),
        content.max + vec2(PAGE_PADDING, 0.0),
    );
    if !ui.is_rect_visible(area) {
        // The text's Ui keeps its place among the page's automatic ids.
        ui.skip_ahead_auto_ids(1);
        return;
    }
    let art = Some(app.backend.art());
    // A banner is at most about two and a half times as wide as it is high.
    let banner_size = vec2(area.width().max(area.height() * 2.5), area.height());
    let banner = look
        .banner
        .as_deref()
        .and_then(|url| Some((url, widgets::cover_copy(ui, url, banner_size, art)?)));
    let photo_area = area.with_min_x(area.right() - area.width() * 0.62);
    // The card's small photo stands in until the large one is there.
    let photo = if banner.is_some() {
        None
    } else {
        [
            (photo_area.size(), photo_area.width()),
            (Vec2::splat(widgets::CARD_ART), widgets::CARD_ART),
        ]
        .into_iter()
        .find_map(|(size, points)| {
            let url = pick_image(&artist.images, app.art_px(points))?;
            Some((url, widgets::cover_copy(ui, url, size, art)?))
        })
    };
    let over_banner = banner.is_some();
    let picture = match (&banner, &photo) {
        (Some((url, texture)), _) => {
            let uv = cropped(texture.size, area.size(), vec2(0.5, 0.15));
            egui::Image::new(*texture).uv(uv).paint_at(ui, area);
            widgets::paint_vertical_gradient(
                ui,
                area.with_min_y(area.top() + area.height() * 0.3),
                Color32::TRANSPARENT,
                Color32::from_black_alpha(170),
            );
            Some((*url, *url, area))
        }
        (None, Some((url, texture))) => {
            let uv = cropped(texture.size, photo_area.size(), vec2(0.5, 0.28));
            ui.painter().add(faded_in(texture.id, photo_area, uv));
            // It ends in the colour the page goes on with under the hero.
            let foot = super::artist_wash(&palette, tint).map_or(palette.window, |(_, foot)| foot);
            widgets::paint_vertical_gradient(
                ui,
                area.with_min_y(area.top() + area.height() * 0.4),
                Color32::TRANSPARENT,
                foot,
            );
            let largest = pick_image(&artist.images, u32::MAX).unwrap_or(*url);
            Some((largest, *url, photo_area))
        }
        (None, None) => None,
    };
    // Clicking the picture shows it enlarged (#586).
    if let Some((url, shown, area)) = picture {
        let response = ui.interact(
            area.intersect(content.expand2(vec2(PAGE_PADDING, 0.0))),
            ui.unique_id().with("artist-picture"),
            Sense::click(),
        );
        let label = gettext(locale, "Enlarge cover");
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.as_ref()));
        theme::focus_ring(ui, &response);
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            app.actions.push(Action::ShowDialog(Dialog::CoverArt {
                url: url.to_string(),
                shown: Some(shown.to_string()),
                title: artist.name.clone(),
            }));
        }
    }

    let (color, soft) = if over_banner {
        (Color32::WHITE, Color32::from_white_alpha(0xd0))
    } else {
        (palette.text, palette.text.gamma_multiply(0.82))
    };
    let title = hero_title(ui, &artist.name, area.width(), content.width(), color);
    let listeners = app.play_counts.get(&artist.uri).copied();
    let mut byline: Vec<String> = artist_byline(locale, artist, listeners)
        .into_iter()
        .map(|(text, _)| text)
        .collect();
    let listeners = listeners.is_some().then(|| byline.remove(0));
    let rank = look.rank.map(|rank| rank_label(locale, rank));
    let counted = rank.is_some() || listeners.is_some();
    let mut height = title.size().y;
    if counted {
        height += 10.0 + 26.0;
    }
    if !byline.is_empty() {
        height += 6.0 + 20.0;
    }
    let top = content.bottom() - 24.0 - height;
    let mut text = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_max(pos2(content.left(), top), content.max))
            .layout(egui::Layout::top_down(Align::Min)),
    );
    let ui = &mut text;
    ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
    ui.add(egui::Label::new(title).selectable(false));
    if counted {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.set_min_height(26.0);
            if let Some(rank) = &rank {
                let fill = if over_banner || palette.dark {
                    Color32::from_white_alpha(0x26)
                } else {
                    palette.text.gamma_multiply(0.1)
                };
                rank_chip(ui, rank, color, fill);
            }
            if let Some(listeners) = listeners {
                theme::text(ui, listeners, theme::medium(14.0), soft);
            }
        });
    }
    if !byline.is_empty() {
        ui.add_space(6.0);
        theme::text(ui, byline.join(" • "), theme::regular(13.5), soft);
    }
}

/// The name in a hero: as large as the page's width asks for, smaller when
/// it would not fit one line, and on a second line only when it is still too
/// long at the smallest size.
pub(super) fn hero_title(
    ui: &egui::Ui,
    name: &str,
    page_width: f32,
    width: f32,
    color: Color32,
) -> Arc<egui::Galley> {
    let size = (page_width * 0.08).clamp(40.0, 88.0).floor();
    let natural = ui
        .painter()
        .layout_no_wrap(name.to_owned(), theme::bold(size), color)
        .size()
        .x;
    let size = if natural > width {
        (size * width / natural).floor().max(32.0)
    } else {
        size
    };
    widgets::ellipsized(ui, name, theme::bold(size), color, width.max(1.0), 2)
}

/// "#357 in the world".
fn rank_label(locale: Locale, rank: u64) -> String {
    gettext(
        locale,
        // Translators: {rank} is the artist's place among all artists on
        // Spotify by monthly listeners, such as 357.
        "#{rank} in the world",
    )
    .replace("{rank}", &util::format_count(rank))
}

fn rank_chip(ui: &mut egui::Ui, label: &str, color: Color32, fill: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::semibold(13.0), color);
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(20.0, 8.0), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label));
    ui.painter().rect_filled(rect, 12.0, fill);
    ui.painter()
        .galley(rect.min + vec2(10.0, 4.0), galley, color);
}

/// The part of a picture `image` in size that covers an area of `size`, with
/// `focus` saying which part stays when it must be cut: 0 its left or top,
/// 1 its right or bottom.
fn cropped(image: Vec2, size: Vec2, focus: Vec2) -> Rect {
    let scale = (size.x / image.x.max(1.0)).max(size.y / image.y.max(1.0));
    let shown = vec2(
        (size.x / (image.x.max(1.0) * scale)).min(1.0),
        (size.y / (image.y.max(1.0) * scale)).min(1.0),
    );
    Rect::from_min_size(((Vec2::splat(1.0) - shown) * focus).to_pos2(), shown)
}

/// A picture that comes in from nothing at its left edge over the first
/// three fifths of its width.
fn faded_in(texture: egui::TextureId, rect: Rect, uv: Rect) -> egui::Shape {
    let mut mesh = egui::Mesh::with_texture(texture);
    for (across, color) in [
        (0.0, Color32::TRANSPARENT),
        (0.6, Color32::WHITE),
        (1.0, Color32::WHITE),
    ] {
        for down in [0.0, 1.0] {
            let at = vec2(across, down);
            mesh.vertices.push(egui::epaint::Vertex {
                pos: rect.min + at * rect.size(),
                uv: uv.min + at * uv.size(),
                color,
            });
        }
    }
    for left in [0, 2] {
        mesh.add_triangle(left, left + 1, left + 2);
        mesh.add_triangle(left + 1, left + 3, left + 2);
    }
    egui::Shape::mesh(mesh)
}

/// A gradient that darkens to the foot of a card and keeps within its round
/// lower corners, out to the softened pixels of the photo's own edge there,
/// which would otherwise shine through as light specks.
fn foot_shade(rect: Rect, radius: f32, bottom: Color32) -> egui::Shape {
    const STEPS: u32 = 6;
    const SOFT_EDGE: f32 = 0.6;
    let mut mesh = egui::Mesh::default();
    let mut row = |inset: f32, y: f32| {
        let t = ((y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
        let color = bottom.gamma_multiply(t);
        mesh.colored_vertex(pos2(rect.left() + inset, y), color);
        mesh.colored_vertex(pos2(rect.right() - inset, y), color);
    };
    row(0.0, rect.top());
    for step in 0..=STEPS {
        let angle = std::f32::consts::FRAC_PI_2 * step as f32 / STEPS as f32;
        let reach = radius + SOFT_EDGE;
        row(
            (radius - reach * angle.cos()).max(0.0),
            rect.bottom() - (radius - reach * angle.sin()).max(0.0),
        );
    }
    for left in (0..=STEPS).map(|row| row * 2) {
        mesh.add_triangle(left, left + 1, left + 2);
        mesh.add_triangle(left + 1, left + 3, left + 2);
    }
    egui::Shape::mesh(mesh)
}

/// The place in the world as the About card says it: the number large, the
/// words around it small, whichever side a language puts them on.
fn large_rank(ui: &egui::Ui, locale: Locale, rank: u64, width: f32) -> Arc<egui::Galley> {
    let template = gettext(locale, "#{rank} in the world");
    let (before, after) = template.split_once("{rank}").unwrap_or(("#", ""));
    let format = |font_id| egui::TextFormat {
        font_id,
        color: Color32::WHITE,
        valign: Align::BOTTOM,
        ..Default::default()
    };
    let large = || format(theme::bold(34.0));
    let small = || format(theme::medium(14.0));
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    let sign = before.trim() == "#";
    job.append(before, 0.0, if sign { large() } else { small() });
    job.append(&util::format_count(rank), 0.0, large());
    job.append(after, 0.0, small());
    ui.painter().layout_job(job)
}

/// The artist's photo with their place in the world, their listeners and the
/// start of their biography over it, which a click opens in full. Left out
/// for an artist Spotify says nothing about.
fn about(app: &mut App, ui: &mut egui::Ui, artist: &Artist) {
    let look = app
        .artist_looks
        .get(&artist.uri)
        .cloned()
        .unwrap_or_default();
    let listeners = app.play_counts.get(&artist.uri).copied();
    let biography = app.artist_biographies.get(&artist.uri).cloned();
    if look.rank.is_none() && look.about.is_none() && listeners.is_none() && biography.is_none() {
        return;
    }
    let palette = app.palette;
    let locale = app.locale;
    let title = gettext(locale, "About the artist");
    ui.add_space(SECTION_GAP);
    heading(ui, &palette, &title);
    ui.add_space(2.0);

    let width = ui.available_width();
    let inner = (width - 48.0).max(1.0);
    let base: f32 = if look.about.is_some() { 420.0 } else { 320.0 };
    let key = egui::Id::unique(("artist-biography", &artist.uri));
    let expanded = ui.data(|data| data.get_temp::<bool>(key).unwrap_or(false));
    let words = biography.as_deref().map(|text| {
        widgets::ellipsized(
            ui,
            text,
            theme::regular(14.0),
            Color32::from_white_alpha(0xc8),
            inner.min(560.0),
            if expanded { usize::MAX } else { BIOGRAPHY_ROWS },
        )
    });
    let longer = words.as_ref().is_some_and(|words| expanded || words.elided);
    let listeners = listeners.map(|listeners| monthly_listeners_label(locale, listeners));
    let said: Vec<String> = [
        look.rank.map(|rank| rank_label(locale, rank)),
        listeners.clone(),
        biography.clone(),
    ]
    .into_iter()
    .flatten()
    .collect();
    let lines: Vec<(Arc<egui::Galley>, f32)> = [
        look.rank
            .map(|rank| (large_rank(ui, locale, rank, inner), 4.0)),
        listeners.map(|text| {
            let font = theme::bold(15.0);
            let galley = widgets::ellipsized(ui, &text, font, Color32::WHITE, inner, 1);
            (galley, 8.0)
        }),
        words.map(|words| (words, 0.0)),
    ]
    .into_iter()
    .flatten()
    .collect();
    let text_height: f32 = lines
        .iter()
        .enumerate()
        .map(|(index, (galley, gap))| {
            let last = index + 1 == lines.len();
            galley.size().y + if last { 0.0 } else { *gap }
        })
        .sum();
    // A long biography makes the card taller and leaves some photo over it.
    let height = base.max(text_height + 96.0);
    let sense = if longer {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    let toggle = if expanded {
        gettext(locale, "Show less")
    } else {
        gettext(locale, "See more")
    };
    response.widget_info(|| {
        let said = said.join(". ");
        if longer {
            let label = format!("{toggle}: {said}");
            egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label)
        } else {
            egui::WidgetInfo::labeled(egui::Role::Label, true, said)
        }
    });
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if ui.is_rect_visible(rect) {
        let radius = f32::from(theme::RADIUS);
        // White text needs a dark card in the light theme too.
        ui.painter()
            .rect_filled(rect, radius, Color32::from_gray(0x28));
        let photo = look
            .about
            .as_deref()
            .or_else(|| pick_image(&artist.images, app.art_px(width)));
        // Asked for at the closed card's size, so opening it does not make
        // another copy.
        let size = vec2(width, base);
        let art = Some(app.backend.art());
        if let Some(texture) = photo.and_then(|url| widgets::cover_copy(ui, url, size, art)) {
            let uv = cropped(texture.size, rect.size(), vec2(0.5, 0.25));
            egui::Image::new(texture)
                .uv(uv)
                .corner_radius(theme::RADIUS)
                .paint_at(ui, rect);
        }
        let shaded = if expanded {
            ui.painter()
                .rect_filled(rect, radius, Color32::from_black_alpha(130));
            rect
        } else {
            rect.with_min_y(rect.top() + rect.height() * 0.3)
        };
        ui.painter()
            .add(foot_shade(shaded, radius, Color32::from_black_alpha(0xdd)));
        let mut y = rect.bottom() - 24.0 - text_height;
        for (galley, gap) in lines {
            let x = if galley.job.halign == Align::RIGHT {
                rect.left() + 24.0 + galley.job.wrap.max_width.min(inner)
            } else {
                rect.left() + 24.0
            };
            let below = galley.size().y + gap;
            ui.painter().galley(pos2(x, y), galley, Color32::WHITE);
            y += below;
        }
        theme::focus_ring(ui, &response);
    }
    if longer
        && response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    {
        ui.data_mut(|data| data.insert_temp(key, !expanded));
    }
}

/// "1,234,567 monthly listeners".
fn monthly_listeners_label(locale: Locale, listeners: u64) -> String {
    listeners_label(locale, listeners, &util::format_count(listeners))
}

/// "1.2M monthly listeners", for a narrow card whose artist page says the
/// whole number.
pub(super) fn short_listeners_label(locale: Locale, listeners: u64) -> String {
    listeners_label(locale, listeners, &util::short_count(listeners))
}

fn listeners_label(locale: Locale, listeners: u64, shown: &str) -> String {
    ngettext(
        locale,
        // Translators: {count} is the number of people who listened
        // to an artist in the last 28 days, as Spotify counts them.
        "{count} monthly listener",
        "{count} monthly listeners",
        u32::try_from(listeners).unwrap_or(u32::MAX),
    )
    .replace("{count}", shown)
}

/// What the follow button says.
pub(super) fn follow_label(locale: Locale, following: bool) -> std::borrow::Cow<'static, str> {
    if following {
        pgettext(locale, "artist", "Following")
    } else {
        pgettext(locale, "artist", "Follow")
    }
}

/// Monthly listeners, which Spotify's playback session reads with the
/// popular songs' play counts, then followers and genres.
fn artist_byline(
    locale: Locale,
    artist: &Artist,
    monthly_listeners: Option<u64>,
) -> Vec<(String, Option<Page>)> {
    let mut byline = Vec::new();
    if let Some(listeners) = monthly_listeners {
        byline.push((monthly_listeners_label(locale, listeners), None));
    }
    if let Some(followers) = &artist.followers {
        byline.push((
            ngettext(
                locale,
                // Translators: {count} is the number of people who follow an artist.
                "{count} follower",
                "{count} followers",
                u32::try_from(followers.total).unwrap_or(u32::MAX),
            )
            .replace("{count}", &util::format_count(followers.total)),
            None,
        ));
    }
    if !artist.genres.is_empty() {
        byline.push((
            artist
                .genres
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
            None,
        ));
    }
    byline
}

fn artist_actions(app: &mut App, ui: &mut egui::Ui, artist: &Artist) {
    let palette = app.palette;
    let locale = app.locale;
    let following = app.is_saved(&artist.uri).unwrap_or(false);
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 20.0;
        let context_here = app.current_context_uri().as_deref() == Some(artist.uri.as_str());
        let playing_here = context_here && app.believed_playing();
        if app.play_wait_shown(&artist.uri) {
            theme::circle_spinner(
                ui,
                54.0,
                palette.accent,
                palette.on_accent,
                &gettext(locale, "Starting…"),
            );
        } else {
            let button = theme::circle_button(
                ui,
                if playing_here {
                    Icon::PauseFilled
                } else {
                    Icon::PlayFilled
                },
                54.0,
                palette.accent,
                palette.accent_hover,
                palette.on_accent,
                &if playing_here {
                    gettext(locale, "Pause")
                } else {
                    gettext(locale, "Play")
                },
            );
            // A play already on its way is not asked for again.
            let pending = app.play_pending(&artist.uri);
            if widgets::play_pressed(&button, pending) {
                if context_here {
                    app.actions.push(Action::TogglePlay);
                } else if !pending {
                    app.actions.push(Action::PlayContext {
                        uri: artist.uri.clone(),
                        offset_uri: None,
                        offset_index: None,
                    });
                }
            }
        }
        let shuffle = app.playing_context_shuffle();
        let (color, hover, label) = if shuffle {
            (
                palette.accent,
                palette.accent_hover,
                gettext(locale, "Shuffle off"),
            )
        } else {
            (palette.secondary, palette.text, gettext(locale, "Shuffle"))
        };
        if theme::icon_button(ui, Icon::Shuffle, 24.0, color, hover, &label).clicked() {
            app.actions.push(Action::SetShuffle(!shuffle));
        }
        if follow_pill(ui, &palette, &follow_label(locale, following)).clicked() {
            app.actions.push(Action::ToggleSaved(artist.uri.clone()));
        }
        let more = theme::icon_button(
            ui,
            Icon::Ellipsis,
            24.0,
            palette.secondary,
            palette.text,
            &gettext(locale, "More"),
        );
        fastframe_ui::Menu::new().show(&more, |ui| {
            widgets::context_menu_items(ui, app, &artist.uri, &artist.name, None)
        });
    });
    ui.add_space(SECTION_GAP);
}

/// The outlined Follow button of an artist's page and a listener's profile.
pub(super) fn follow_pill(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    label: &str,
) -> egui::Response {
    const HEIGHT: f32 = 32.0;
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::semibold(14.0), palette.text);
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 32.0, HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let t = crate::motion::hover(ui.ctx(), response.id, response.hovered());
    let edge = crate::motion::blend(palette.text.gamma_multiply(0.44), palette.text, t);
    ui.painter().rect_stroke(
        Rect::from_center_size(rect.center(), rect.size() * (1.0 + 0.03 * t)),
        HEIGHT / 2.0 * (1.0 + 0.03 * t),
        egui::Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    let at = rect.center() - galley.size() / 2.0;
    ui.painter().galley(at, galley, palette.text);
    theme::focus_ring(ui, &response);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::Followers;

    #[test]
    fn the_byline_leads_with_monthly_listeners_once_spotify_gives_them() {
        let artist = Artist {
            followers: Some(Followers { total: 1_200 }),
            genres: vec!["indie".into()],
            ..Artist::default()
        };
        let texts = |listeners| {
            artist_byline(Locale::English, &artist, listeners)
                .into_iter()
                .map(|(text, _)| text)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            texts(Some(8_123_456)),
            ["8,123,456 monthly listeners", "1,200 followers", "indie"]
        );
        assert_eq!(texts(None), ["1,200 followers", "indie"]);
        assert_eq!(
            short_listeners_label(Locale::English, 8_123_456),
            "8.1M monthly listeners"
        );
    }

    #[test]
    fn a_picture_is_cut_to_the_hero_around_its_focus() {
        // A wide banner in a narrower area loses its sides evenly.
        let uv = cropped(vec2(2000.0, 500.0), vec2(1000.0, 500.0), vec2(0.5, 0.15));
        assert_eq!(uv, Rect::from_min_max(pos2(0.25, 0.0), pos2(0.75, 1.0)));
        // A square photo in a wide one keeps what is near its top.
        let uv = cropped(vec2(640.0, 640.0), vec2(800.0, 400.0), vec2(0.5, 0.25));
        assert_eq!(uv, Rect::from_min_max(pos2(0.0, 0.125), pos2(1.0, 0.625)));
    }

    #[test]
    fn the_rank_reads_as_a_place_in_the_world() {
        assert_eq!(rank_label(Locale::English, 357), "#357 in the world");
        assert_eq!(rank_label(Locale::English, 1_204), "#1,204 in the world");
    }

    #[test]
    fn artist_liked_count_label_handles_singular_and_plural() {
        assert_eq!(
            artist_liked_count_label(Locale::English, 1),
            "You've liked 1 song"
        );
        assert_eq!(
            artist_liked_count_label(Locale::English, 12),
            "You've liked 12 songs"
        );
    }

    #[test]
    fn artist_liked_page_round_trips_encoding() {
        let page = Page::ArtistLikedSongs("art123".into());
        assert_eq!(page.encode(), "artist-liked:art123");
        assert_eq!(Page::decode("artist-liked:art123"), Some(page));
    }
}
