//! The Search page.

use std::sync::Arc;

use egui::{Align, CornerRadius, Layout, Rect, Sense, Vec2, pos2, vec2};

use crate::api::models::{
    Album, Artist, ArtistRef, PlayableItem, Playlist, SearchResults, Show, Track, join_names,
    pick_image,
};
use crate::app::App;
use crate::i18n::{Locale, gettext};
use crate::model::{Action, Loadable, Page, RowContext, SearchFilter};
use crate::settings::{RecentItem, RecentSearch};
use crate::theme::{self, Icon};

use super::widgets::{self, TrackRow};

/// How tall the list under the search field gets, and how narrow: a field
/// squeezed by a small window still has a list that can be read.
const LIST_HEIGHT: f32 = 560.0;
const LIST_MIN_WIDTH: f32 = 280.0;
/// The list's own space round its rows, and its line.
const LIST_PADDING: i8 = 6;
const LIST_EDGE: f32 = 2.0 * (LIST_PADDING as f32 + 1.0);
const RECENT_ROW: f32 = 54.0;
const MATCH_ROW: f32 = 44.0;
const LIST_HEADING: f32 = 32.0;
/// The line under the typed search while it has no matches.
const LIST_STATUS: f32 = 36.0;
/// The button that clears the recent searches, with its space.
const LIST_FOOT: f32 = 42.0;
const FORGET_BUTTON: f32 = 32.0;

/// A row of the list under the search field.
struct Suggestion {
    title: String,
    /// The second line: what it is, and who made it.
    byline: String,
    /// What a screen reader says.
    name: String,
    image: Option<String>,
    /// A plain search, which has a magnifier instead of a cover.
    plain: bool,
    round: bool,
    pick: Vec<Action>,
    /// Takes the row out of the recent searches it belongs to.
    forget: Option<Action>,
}

impl Suggestion {
    /// What an item offers, remembered as a recent search when picked.
    fn item(locale: Locale, item: RecentItem) -> Option<Self> {
        let open = open_item(&item.uri)?;
        let byline = second_line(locale, &item);
        Some(Self {
            title: item.name.clone(),
            name: format!("{}, {byline}", item.name),
            byline,
            image: item.image.clone(),
            plain: false,
            round: crate::util::uri_kind(&item.uri) == Some("artist"),
            pick: vec![Action::RememberSearchItem(item), Action::EndSearchRun, open],
            forget: None,
        })
    }

    fn recent(locale: Locale, recent: RecentSearch) -> Option<Self> {
        match recent {
            RecentSearch::Query(query) => {
                let byline = gettext(locale, "Search").into_owned();
                Some(Self {
                    title: query.clone(),
                    name: format!("{query}, {byline}"),
                    byline,
                    image: None,
                    plain: true,
                    round: true,
                    pick: vec![Action::Search(query.clone())],
                    forget: Some(Action::ForgetSearch(query)),
                })
            }
            RecentSearch::Item(item) => {
                let forget = Action::ForgetSearchItem(item.uri.clone());
                let mut row = Self::item(locale, item)?;
                row.forget = Some(forget);
                Some(row)
            }
        }
    }
}

/// What picking an item does: a song plays on its own, as a song among the
/// results does, and anything else opens its page.
fn open_item(uri: &str) -> Option<Action> {
    if crate::util::uri_kind(uri) == Some("track") {
        return Some(Action::PlayUris {
            uris: vec![uri.to_string()],
            index: 0,
        });
    }
    Page::from_uri(uri).map(Action::Open)
}

fn second_line(locale: Locale, item: &RecentItem) -> String {
    let (line, maker) = match crate::util::uri_kind(&item.uri) {
        Some("track") => {
            // Translators: Precedes the song's artist names, which follow as links.
            return format!("{}{}", gettext(locale, "Song • "), item.byline);
        }
        // Translators: {artists} is the album's artist names.
        Some("album") => (gettext(locale, "Album • {artists}"), "{artists}"),
        // Translators: {owner} is the name of the playlist's owner.
        Some("playlist") => (gettext(locale, "Playlist • {owner}"), "{owner}"),
        // Translators: {publisher} is the podcast's publisher.
        Some("show") => (gettext(locale, "Podcast • {publisher}"), "{publisher}"),
        _ => return gettext(locale, "Artist").into_owned(),
    };
    line.replace(maker, &item.byline)
}

/// The cover size recent searches and matches are fetched at.
const LIST_ART: f32 = 42.0;

fn recent_item(
    app: &App,
    uri: &str,
    name: &str,
    byline: String,
    images: &[crate::api::models::Image],
) -> RecentItem {
    RecentItem {
        uri: uri.to_string(),
        name: name.to_string(),
        byline,
        image: pick_image(images, app.art_px(LIST_ART)).map(str::to_string),
        place: 0,
    }
}

fn track_item(app: &App, track: &Track) -> RecentItem {
    let images = track.album.as_ref().map(|album| album.images.as_slice());
    let images = images.unwrap_or_default();
    recent_item(app, &track.uri, &track.name, track.artist_names(), images)
}

fn artist_item(app: &App, artist: &Artist) -> RecentItem {
    let byline = String::new();
    recent_item(app, &artist.uri, &artist.name, byline, &artist.images)
}

fn album_item(app: &App, album: &Album) -> RecentItem {
    let byline = join_names(album.artists.iter().map(|artist| artist.name.as_str()));
    recent_item(app, &album.uri, &album.name, byline, &album.images)
}

fn playlist_item(app: &App, playlist: &Playlist) -> RecentItem {
    let byline = playlist.owner_name().to_string();
    recent_item(app, &playlist.uri, &playlist.name, byline, &playlist.images)
}

fn show_item(app: &App, show: &Show) -> RecentItem {
    let byline = show.publisher.clone();
    recent_item(app, &show.uri, &show.name, byline, &show.images)
}

/// The matches the list offers from what Spotify answered.
fn matches(app: &App, data: &SearchResults) -> Vec<Suggestion> {
    let locale = app.locale;
    let mut items = Vec::new();
    // Keep the first songs and artists in view together. Scrolling reaches
    // the other matches from the same Spotify result.
    for (start, take) in [(0, 3), (3, usize::MAX)] {
        if let Some(tracks) = &data.tracks {
            let some = tracks.items.iter().skip(start).take(take);
            items.extend(some.map(|track| track_item(app, track)));
        }
        if let Some(artists) = &data.artists {
            let some = artists.items.iter().skip(start).take(take);
            items.extend(some.map(|artist| artist_item(app, artist)));
        }
    }
    if let Some(albums) = &data.albums {
        items.extend(albums.items.iter().map(|album| album_item(app, album)));
    }
    if let Some(lists) = &data.playlists {
        items.extend(lists.items.iter().map(|list| playlist_item(app, list)));
    }
    if let Some(shows) = &data.shows {
        items.extend(shows.items.iter().map(|show| show_item(app, show)));
    }
    let mut rows: Vec<_> = items
        .into_iter()
        .filter_map(|item| Suggestion::item(locale, item))
        .collect();
    if let Some(episodes) = &data.episodes {
        let byline = gettext(locale, "Episode").into_owned();
        rows.extend(episodes.items.iter().map(|episode| Suggestion {
            title: episode.name.clone(),
            byline: byline.clone(),
            name: format!("{}, {byline}", episode.name),
            image: pick_image(&episode.images, app.art_px(LIST_ART)).map(str::to_string),
            plain: false,
            round: false,
            pick: vec![
                Action::EndSearchRun,
                Action::PlayUris {
                    uris: vec![episode.uri.clone()],
                    index: 0,
                },
            ],
            forget: None,
        }));
    }
    rows
}

/// Where the list keeps whether it is open, and the row the arrow keys mark.
fn list_id(field: egui::Id) -> egui::Id {
    field.with("results")
}

fn list_open(ctx: &egui::Context) -> bool {
    let key = list_id(egui::Id::unique("global-search"));
    ctx.data(|data| data.get_temp::<(bool, Option<usize>)>(key))
        .is_some_and(|(open, _)| open)
}

/// The list under the search field: the recent searches while it is empty,
/// and while typing the search itself with what it finds. The field owns the
/// popup, so dismissing it needs no navigation or scroll restoration.
pub(super) fn suggestions(
    app: &mut App,
    ui: &egui::Ui,
    field: &egui::Response,
    width: f32,
    changed: bool,
) {
    use egui::{Key, Modifiers};
    let ctx = ui.ctx();
    let key = list_id(field.id);
    let arriving = key.with("arrive");
    let (mut open, mut marked) =
        ctx.data(|d| d.get_temp::<(bool, Option<usize>)>(key).unwrap_or_default());
    let enter = field.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter));
    if field.has_focus() || changed || enter {
        open = true;
    }
    if changed {
        marked = None;
    }
    let locale = app.locale;
    let query = app.search.query.trim().to_string();
    let typed = !query.is_empty();
    let escape = ctx.input(|i| i.key_pressed(Key::Escape));
    if escape && open {
        field.surrender_focus();
    }
    open &= !escape && app.dialog.is_none();
    // A link opens what it points at, so there is nothing to suggest.
    if open && typed && crate::link::parse(&query).is_some() {
        if enter {
            app.actions.push(Action::Search(app.search.query.clone()));
        }
        open = false;
    }
    let mut rows = Vec::new();
    let current = app.search.committed == query;
    if open && typed {
        rows.push(Suggestion {
            title: query.clone(),
            byline: String::new(),
            // Translators: {query} is the text typed into the Go to box.
            name: gettext(locale, "Search Spotify for “{query}”").replace("{query}", &query),
            image: None,
            plain: true,
            round: false,
            pick: vec![Action::Search(app.search.query.clone())],
            forget: None,
        });
        if current {
            if let Some(data) = app.search.results.get() {
                rows.extend(matches(app, data));
            }
        } else if app.search.typed_at.is_none() {
            // The field came back with a query whose matches made way for
            // the search page's.
            app.search.typed_at = Some(std::time::Instant::now());
            ctx.request_repaint();
        }
    } else if open {
        let recents = app.settings.recent_searches().into_iter();
        rows.extend(recents.filter_map(|recent| Suggestion::recent(locale, recent)));
    }
    if rows.is_empty() {
        ctx.data_mut(|d| d.insert_temp(key, (false, None::<usize>)));
        ctx.animate_bool_with_time(arriving, false, 0.0);
        return;
    }
    marked = marked.map(|row| row.min(rows.len() - 1));
    let pressed = |key| field.has_focus() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    let down = pressed(Key::ArrowDown);
    let up = pressed(Key::ArrowUp);
    if down || up {
        marked = Some(match marked {
            Some(row) if up => row.saturating_sub(1),
            Some(row) => (row + 1).min(rows.len() - 1),
            None if up => rows.len() - 1,
            None => 0,
        });
    }
    let mut forget = None;
    // With text in the field Delete edits it.
    if !typed
        && let Some(row) = marked
        && pressed(Key::Delete)
    {
        forget = rows[row].forget.clone();
    }
    // Enter without a marked row searches for what was typed.
    let mut pick = match marked {
        Some(row) if enter => Some(row),
        None if enter && typed => Some(0),
        _ => None,
    };
    let palette = app.palette;
    let t = ctx.animate_bool_with_time(arriving, true, crate::motion::seconds(ctx, 0.14));
    let arrived = t * (2.0 - t);
    let room = ctx.content_rect();
    // The field's text lies inside its pill, clear of the icon and the cross.
    let pill = Rect::from_min_max(
        pos2(field.rect.left() - 34.0, field.rect.center().y - 17.0),
        pos2(field.rect.right() + 30.0, field.rect.center().y + 17.0),
    );
    let width = width
        .max(LIST_MIN_WIDTH)
        .min((room.width() - 24.0).max(1.0));
    let pos = pos2(
        pill.left()
            .min(room.right() - width - 12.0)
            .max(room.left() + 12.0),
        pill.bottom() + 6.0,
    );
    let bare = typed && rows.len() == 1;
    let row_height = if typed { MATCH_ROW } else { RECENT_ROW };
    let around = if !typed {
        LIST_HEADING + LIST_FOOT
    } else if bare {
        LIST_STATUS
    } else {
        0.0
    };
    // Leave the transport accessible.
    let height = (room.bottom() - pos.y - theme::PLAYER_BAR_HEIGHT - 26.0)
        .clamp(MATCH_ROW + LIST_EDGE, LIST_HEIGHT);
    let height = (rows.len() as f32 * row_height + around).min(height - LIST_EDGE);
    let mut clear = false;
    let area = egui::Area::new(key)
        .order(egui::Order::Foreground)
        .fade_in(false)
        .fixed_pos(pos - vec2(0.0, 6.0 * (1.0 - arrived)))
        .show(ctx, |ui| {
            ui.multiply_opacity(arrived);
            let frame = widgets::menu_frame(&palette).inner_margin(LIST_PADDING);
            frame.show(ui, |ui| {
                ui.set_width(width - LIST_EDGE);
                ui.set_height(height);
                let list = egui::ScrollArea::vertical()
                    .id_salt(query.as_str())
                    .max_height(height)
                    .auto_shrink([false, false]);
                let edge = widgets::EdgeList::new(ui, LIST_PADDING).height(height);
                edge.show(ui, list, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if !typed {
                        let size = vec2(ui.available_width(), LIST_HEADING);
                        let (rect, heading) = ui.allocate_exact_size(size, Sense::hover());
                        let text = gettext(locale, "Recent searches");
                        heading.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Label, true, &*text)
                        });
                        crate::bidi::paint_line(
                            ui.painter(),
                            rect.left() + 8.0,
                            rect.right() - 8.0,
                            rect.top() + 17.0,
                            &text,
                            theme::bold(14.0),
                            palette.text,
                        );
                    }
                    for (index, row) in rows.iter().enumerate() {
                        let on = marked == Some(index);
                        let (response, dismissed) = suggestion_row(app, ui, row, row_height, on);
                        if on && (up || down) {
                            response.scroll_to_me(None);
                        }
                        if dismissed {
                            forget = row.forget.clone();
                        } else if response.clicked() {
                            pick = Some(index);
                        }
                    }
                    if bare {
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            if current && let Some(error) = &app.search.error {
                                ui.label(error);
                            } else if !current
                                || app.search.catalogue_pending
                                || app.search.playlists_pending
                                || app.search.typed_at.is_some()
                            {
                                theme::spinner(ui, 18.0, palette.accent);
                            } else {
                                // Translators: {query} is the text the user searched for.
                                let none = gettext(locale, "No results for “{query}”");
                                ui.label(none.replace("{query}", &query));
                            }
                        });
                    }
                    if !typed {
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            let label = gettext(locale, "Clear recent searches");
                            clear = theme::soft_button(ui, &palette, None, &label, false).clicked();
                        });
                    }
                });
            });
        });
    let outside = ctx.input(|i| {
        i.pointer.any_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !area.response.rect.contains(p) && !pill.contains(p))
    });
    if let Some(row) = pick {
        app.actions.append(&mut rows[row].pick);
        field.surrender_focus();
        open = false;
    } else if clear || forget.is_some() {
        app.actions.extend(forget);
        if clear {
            app.actions.push(Action::ClearRecentSearches);
        }
        // The list stays, with the field ready for the next search.
        field.request_focus();
    } else if outside
        || (!field.has_focus()
            && !enter
            && !ctx.input(|i| i.pointer.any_down() || i.pointer.any_released()))
    {
        open = false;
    } else if enter {
        field.request_focus();
    }
    ctx.data_mut(|d| d.insert_temp(key, (open, if open { marked } else { None })));
}

/// Draws a row of the list `marked` by the arrow keys or not, and answers
/// its response and whether its remove button was pressed.
fn suggestion_row(
    app: &App,
    ui: &mut egui::Ui,
    row: &Suggestion,
    height: f32,
    marked: bool,
) -> (egui::Response, bool) {
    let palette = app.palette;
    let size = vec2(ui.available_width(), height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), marked, &row.name)
    });
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let lit = marked || ui.rect_contains_pointer(rect);
    let mut dismissed = false;
    let mut right = rect.right() - 8.0;
    if row.forget.is_some() {
        let cell = Rect::from_center_size(
            pos2(right - FORGET_BUTTON / 2.0, rect.center().y),
            Vec2::splat(FORGET_BUTTON),
        );
        dismissed = theme::icon_button_in_cell(
            ui,
            response.id.with("forget"),
            cell,
            Icon::X,
            16.0,
            palette.secondary,
            palette.text,
            !lit,
            &format!("Remove {}", row.title),
        )
        .clicked();
        right = cell.left() - 8.0;
    }
    if !ui.is_rect_visible(rect) {
        return (response, dismissed);
    }
    let fill = palette.text.gamma_multiply(0.1);
    widgets::paint_hover_fill(ui, response.id.with("row"), rect, fill, lit);
    let side = LIST_ART.min(height - 8.0);
    let art = Rect::from_center_size(
        pos2(rect.left() + 8.0 + side / 2.0, rect.center().y),
        Vec2::splat(side),
    );
    if row.plain {
        // Among the recent searches the magnifier stands on a round ground,
        // as tall as the covers round it.
        if row.round {
            let ground = palette.text.gamma_multiply(0.08);
            ui.painter().circle_filled(art.center(), side / 2.0, ground);
        }
        theme::paint_icon(ui, Icon::Search, art, 18.0, palette.secondary);
    } else {
        widgets::paint_cover(
            ui,
            &palette,
            row.image.as_deref(),
            art,
            if row.round { side / 2.0 } else { 5.0 },
            if row.round { Icon::User } else { Icon::Music },
            Some(app.backend.art()),
        );
    }
    let (font, color) = match (row.plain, row.byline.is_empty()) {
        // What is being typed stands back behind what it finds.
        (true, true) => (theme::regular(14.0), palette.secondary),
        (true, false) => (theme::semibold(14.0), palette.text),
        _ => (theme::medium(14.0), palette.text),
    };
    let left = art.right() + 12.0;
    let line = |text: &str, offset: f32, font, color| {
        let galley = widgets::ellipsized(ui, text, font, color, (right - left).max(1.0), 1);
        let x = if galley.job.halign == Align::RIGHT {
            right
        } else {
            left
        };
        let y = rect.center().y + offset - galley.size().y / 2.0;
        ui.painter().galley(pos2(x, y), galley, color);
    };
    if row.byline.is_empty() {
        line(&row.title, 0.0, font, color);
    } else {
        line(&row.title, -9.0, font, color);
        line(&row.byline, 9.0, theme::regular(12.5), palette.secondary);
    }
    (response, dismissed)
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    // The list closed without a search: the next one starts from the page's.
    if app.search.page.is_some() && !list_open(ui.ctx()) {
        app.actions.push(Action::RestoreSearchPage);
    }
    let query = app.search.page_query().to_string();
    if query.is_empty() {
        nothing_searched(app, ui);
        return;
    }
    // While the field looks for something else, the page shows its own.
    let (shown, error, pending) = match &app.search.page {
        Some(page) => (page.results.clone(), page.error.clone(), false),
        None => (
            app.search.results.clone(),
            app.search.error.clone(),
            app.search.catalogue_pending || app.search.playlists_pending,
        ),
    };
    ui.add_space(4.0);
    let chips = ui.next_auto_id();
    widgets::chip_row(ui, chips, palette.window, |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for filter in SearchFilter::ALL {
            let label = filter.label(app.locale);
            let chip = fastframe_ui::Button::new(&*label)
                .selected(filter == app.search.filter)
                .size(fastframe_ui::Size::Medium)
                .style(&crate::look::SOFT);
            let chip = ui.add(chip);
            if chip.clicked() {
                chip.scroll_to_me(None);
                app.actions.push(Action::SetSearchFilter(filter));
            }
        }
    });
    ui.add_space(12.0);
    if pending {
        widgets::loading_row(ui, &palette, app.locale);
    }
    if let Some(error) = &error {
        widgets::error_row(ui, app, error, None);
    }
    let results = match shown {
        Loadable::Loaded(results) => results,
        Loadable::Loading | Loadable::NotLoaded => {
            if !pending {
                widgets::skeleton_rows(ui, &palette, app.locale, 6);
            }
            return;
        }
        Loadable::Failed(failure) => {
            if error.is_none() {
                widgets::error_row(ui, app, &failure, None);
            }
            return;
        }
    };
    if results.is_empty() && (pending || error.is_some()) {
        return;
    }
    if results.is_empty() {
        widgets::empty_state(
            ui,
            &palette,
            Icon::Search,
            // Translators: {query} is the text the user searched for.
            &gettext(app.locale, "No results for “{query}”").replace("{query}", &query),
            &gettext(app.locale, "Check the spelling, or try fewer words."),
        );
        return;
    }
    match app.search.filter {
        SearchFilter::All => all(app, ui, &results, &query),
        SearchFilter::Songs => songs(app, ui, &results, usize::MAX),
        SearchFilter::Artists => artists_grid(app, ui, &results),
        SearchFilter::Albums => albums_grid(app, ui, &results),
        SearchFilter::Playlists => playlists_grid(app, ui, &results),
        SearchFilter::Podcasts => shows_grid(app, ui, &results),
        SearchFilter::Episodes => episodes(app, ui, &results, usize::MAX),
    }
    if app.search.filter != SearchFilter::All {
        // Spotify answers a personal app ten of each kind at a time; a page
        // filtered to one kind continues as it scrolls, as library lists do.
        if app.search.more.is_some() {
            widgets::loading_row(ui, &palette, app.locale);
        }
        let can_load = app.can_load_more_search().is_some();
        widgets::load_more_when_near_end(ui, app, Page::Search, can_load);
    }
}

/// The page before any search. The recent searches are in the field's list.
fn nothing_searched(app: &App, ui: &mut egui::Ui) {
    let palette = app.palette;
    ui.add_space(6.0);
    if app.network_reachable {
        widgets::empty_state(
            ui,
            &palette,
            Icon::Search,
            &gettext(app.locale, "Search Spotify"),
            &gettext(
                app.locale,
                "Find songs, artists, albums, playlists, and podcasts.",
            ),
        );
    } else {
        widgets::empty_state(
            ui,
            &palette,
            Icon::WifiOff,
            &gettext(app.locale, "You're offline"),
            &gettext(
                app.locale,
                "Connect to the internet to search songs, artists, and playlists.",
            ),
        );
    }
}

/// How wide the page is before the best match stands beside the songs, and
/// the space between the two.
const SIDE_BY_SIDE: f32 = 820.0;
const COLUMN_GAP: f32 = 32.0;

fn all(app: &mut App, ui: &mut egui::Ui, results: &SearchResults, query: &str) {
    let palette = app.palette;
    let locale = app.locale;
    let query = query.to_lowercase();
    let top_artist = results
        .artists
        .as_ref()
        .and_then(|page| page.items.first())
        .filter(|artist| {
            artist.name.to_lowercase() == query
                || results.tracks.as_ref().is_none_or(|t| t.items.is_empty())
        });
    let top_art = app.art_px(TOP_RESULT_ART);
    let wide = ui.available_width() > SIDE_BY_SIDE;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = COLUMN_GAP;
        let top_width = if wide {
            // One part to the songs' one and a half.
            (ui.available_width() - COLUMN_GAP) / 2.5
        } else {
            ui.available_width()
        };
        ui.vertical(|ui| {
            ui.set_width(top_width);
            theme::section_title(ui, &palette, &gettext(locale, "Top result"));
            ui.add_space(4.0);
            if let Some(artist) = top_artist {
                let item = artist_item(app, artist);
                top_result(
                    app,
                    ui,
                    pick_image(&artist.images, top_art),
                    item,
                    TopResultSubtitle::Text(&gettext(locale, "Artist")),
                    true,
                    Some(Page::Artist(artist.id.clone())),
                    |ui, app| {
                        widgets::context_menu_items(ui, app, &artist.uri, &artist.name, None);
                    },
                );
            } else if let Some(track) = results.tracks.as_ref().and_then(|page| page.items.first())
            {
                let page = track
                    .album
                    .as_ref()
                    .map(|album| Page::Album(album.id.clone()));
                let item = track_item(app, track);
                top_result(
                    app,
                    ui,
                    track.image(top_art),
                    item,
                    TopResultSubtitle::SongArtists(&track.artists),
                    false,
                    page,
                    |ui, app| {
                        widgets::item_menu(
                            ui,
                            app,
                            &PlayableItem::Track(track.clone()),
                            None,
                            None,
                        );
                    },
                );
            } else if let Some(album) = results.albums.as_ref().and_then(|page| page.items.first())
            {
                let item = album_item(app, album);
                top_result(
                    app,
                    ui,
                    pick_image(&album.images, top_art),
                    item,
                    TopResultSubtitle::Text(
                        // Translators: {artists} is the album's artist names.
                        &gettext(locale, "Album • {artists}").replace(
                            "{artists}",
                            &join_names(album.artists.iter().map(|a| a.name.as_str())),
                        ),
                    ),
                    false,
                    Some(Page::Album(album.id.clone())),
                    |ui, app| {
                        widgets::context_menu_items(ui, app, &album.uri, &album.name, None);
                    },
                );
            } else if let Some(playlist) = results
                .playlists
                .as_ref()
                .and_then(|page| page.items.first())
            {
                let item = playlist_item(app, playlist);
                top_result(
                    app,
                    ui,
                    pick_image(&playlist.images, top_art),
                    item,
                    TopResultSubtitle::Text(
                        // Translators: {owner} is the name of the playlist's owner.
                        &gettext(locale, "Playlist • {owner}")
                            .replace("{owner}", playlist.owner_name()),
                    ),
                    false,
                    Some(Page::Playlist(playlist.id.clone())),
                    |ui, app| {
                        let owned = app.user_id().is_some_and(|id| playlist.owned_by(id));
                        widgets::context_menu_items(
                            ui,
                            app,
                            &playlist.uri,
                            &playlist.name,
                            owned.then_some(playlist),
                        );
                    },
                );
            } else if let Some(show) = results.shows.as_ref().and_then(|page| page.items.first()) {
                let item = show_item(app, show);
                top_result(
                    app,
                    ui,
                    pick_image(&show.images, top_art),
                    item,
                    TopResultSubtitle::Text(
                        // Translators: {publisher} is the podcast's publisher.
                        &gettext(locale, "Podcast • {publisher}")
                            .replace("{publisher}", &show.publisher),
                    ),
                    false,
                    Some(Page::Show(show.id.clone())),
                    |ui, app| {
                        widgets::context_menu_items(ui, app, &show.uri, &show.name, None);
                    },
                );
            }
        });
        if wide {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                songs(app, ui, results, 4);
            });
        }
    });
    if !wide {
        ui.add_space(12.0);
        songs(app, ui, results, 4);
    }
    ui.add_space(8.0);
    shelf_artists(app, ui, results);
    shelf_albums(app, ui, results);
    shelf_playlists(app, ui, results);
    shelf_shows(app, ui, results);
    if results
        .episodes
        .as_ref()
        .is_some_and(|page| !page.items.is_empty())
    {
        theme::section_title(ui, &palette, &gettext(locale, "Episodes"));
        ui.add_space(4.0);
        episodes(app, ui, results, 4);
    }
}

enum TopResultSubtitle<'a> {
    Text(&'a str),
    SongArtists(&'a [ArtistRef]),
}

/// The top result's cover size, the space round what it shows, and the
/// height that leaves it.
const TOP_RESULT_ART: f32 = 96.0;
const TOP_RESULT_PADDING: f32 = 18.0;
const TOP_RESULT_HEIGHT: f32 = 2.0 * TOP_RESULT_PADDING + TOP_RESULT_ART + 70.0;
const TOP_RESULT_PLAY: f32 = 48.0;

#[allow(clippy::too_many_arguments)]
fn top_result(
    app: &mut App,
    ui: &mut egui::Ui,
    image: Option<&str>,
    item: RecentItem,
    subtitle: TopResultSubtitle<'_>,
    round: bool,
    page: Option<Page>,
    menu: impl FnOnce(&mut fastframe_ui::MenuUi<'_>, &mut App),
) {
    let palette = app.palette;
    let mut subtitle_clicked = false;
    let mut play = false;
    let size = vec2(ui.available_width(), TOP_RESULT_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = ui.rect_contains_pointer(rect);
        let lit = crate::motion::hover(ui.ctx(), response.id.with("card"), hovered);
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(theme::RADIUS),
            palette.text.gamma_multiply(0.06 + 0.05 * lit),
        );
        let image_rect = Rect::from_min_size(
            rect.min + Vec2::splat(TOP_RESULT_PADDING),
            Vec2::splat(TOP_RESULT_ART),
        );
        let text_clip = Rect::from_min_max(
            pos2(image_rect.left(), image_rect.bottom()),
            pos2(rect.right() - TOP_RESULT_PADDING, rect.bottom()),
        );
        // The cover grows a little under the pointer, its text stays put.
        let cover = image_rect.scale_from_center(1.0 + 0.025 * lit);
        let radius = if round { cover.width() / 2.0 } else { 8.0 };
        widgets::paint_shadow(ui, &palette, cover, radius);
        widgets::paint_cover(
            ui,
            &palette,
            image,
            cover,
            radius,
            if round { Icon::User } else { Icon::Music },
            Some(app.backend.art()),
        );
        let painter = ui.painter().with_clip_rect(text_clip);
        crate::bidi::paint_line(
            &painter,
            text_clip.left(),
            text_clip.right(),
            text_clip.top() + 32.0,
            &item.name,
            theme::bold(26.0),
            palette.text,
        );
        match subtitle {
            TopResultSubtitle::SongArtists(artists) => {
                let subtitle_rect = Rect::from_min_max(
                    pos2(text_clip.left(), text_clip.top() + 51.0),
                    pos2(text_clip.right(), text_clip.top() + 71.0),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(subtitle_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                child.set_clip_rect(subtitle_rect.intersect(ui.clip_rect()));
                child.spacing_mut().item_spacing.x = 0.0;
                theme::text(
                    &mut child,
                    // Translators: Precedes the song's artist names, which follow as links.
                    gettext(app.locale, "Song • ").as_ref(),
                    theme::regular(13.5),
                    palette.secondary,
                );
                subtitle_clicked = widgets::artist_links(
                    &mut child,
                    app,
                    artists,
                    theme::regular(13.5),
                    palette.secondary,
                );
            }
            TopResultSubtitle::Text(subtitle) => {
                crate::bidi::paint_line(
                    &painter,
                    text_clip.left(),
                    text_clip.right(),
                    text_clip.top() + 61.0,
                    subtitle,
                    theme::regular(13.5),
                    palette.secondary,
                );
            }
        }
        if lit > 0.0 {
            // It rises into place as it comes in.
            let inset = TOP_RESULT_PADDING + TOP_RESULT_PLAY / 2.0;
            let center = pos2(
                rect.right() - inset,
                rect.bottom() - inset + 8.0 * (1.0 - lit),
            );
            let faint = |color: egui::Color32| color.gamma_multiply(lit);
            play = theme::circle_button_in_cell(
                ui,
                response.id.with("play"),
                Rect::from_center_size(center, Vec2::splat(TOP_RESULT_PLAY)),
                Icon::PlayFilled,
                TOP_RESULT_PLAY * (0.9 + 0.1 * lit),
                faint(palette.accent),
                faint(palette.accent_hover),
                faint(palette.on_accent),
                &gettext(app.locale, "Play"),
            )
            .clicked();
        }
    }
    let open = response.clicked() && !subtitle_clicked && !play;
    if play {
        app.actions.push(if item.uri.starts_with("spotify:track:") {
            Action::PlayUris {
                uris: vec![item.uri.clone()],
                index: 0,
            }
        } else {
            Action::PlayContext {
                uri: item.uri.clone(),
                offset_uri: None,
                offset_index: None,
            }
        });
        app.actions.push(Action::RememberSearchItem(item));
    } else if open && let Some(page) = page {
        app.actions.push(Action::RememberSearchItem(item));
        app.actions.push(Action::Open(page));
    }
    fastframe_ui::Menu::new().show_context(&response, |ui| menu(ui, app));
}

fn songs(app: &mut App, ui: &mut egui::Ui, results: &SearchResults, limit: usize) {
    let palette = app.palette;
    let Some(page) = &results.tracks else {
        return;
    };
    if page.items.is_empty() {
        return;
    }
    theme::section_title(ui, &palette, &gettext(app.locale, "Songs"));
    ui.add_space(4.0);
    let items: Vec<PlayableItem> = page
        .items
        .iter()
        .cloned()
        .map(PlayableItem::Track)
        .collect();
    for (index, item) in items.iter().take(limit).enumerate() {
        // A search result plays on its own, and Spotify continues with what
        // follows it (autoplay), as the Spotify apps do; the other results are
        // not a queue. A one-song list loads as that song's own context.
        let context = RowContext::Uris(Arc::from([item.uri().to_string()]));
        let before = app.actions.len();
        widgets::track_row(
            ui,
            app,
            TrackRow {
                index,
                number: None,
                item,
                context: &context,
                show_cover: true,
                show_album: limit == usize::MAX,
                added_at: None,
                added_by: None,
                added_by_id: None,
                show_added_by: false,
                show_plays: false,
                show_released: false,
                show_duration: true,
                compact: limit != usize::MAX,
                thin: false,
                shift: 0.0,
                picked: false,
                picked_songs: &[],
                picked_positions: &[],
                position: None,
                show_saved_heart: false,
            },
        );
        let played = app.actions[before..]
            .iter()
            .any(|action| matches!(action, Action::PlayFromRow { .. }));
        if played && let PlayableItem::Track(track) = item {
            let picked = track_item(app, track);
            app.actions.push(Action::RememberSearchItem(picked));
        }
    }
}

fn artist_card(app: &mut App, ui: &mut egui::Ui, artist: &Artist) {
    let context_here = app.playing_context_uri().as_deref() == Some(artist.uri.as_str());
    let playing_here = context_here && app.believed_playing();
    let card_art = app.art_px(widgets::CARD_ART);
    let card = widgets::card(
        ui,
        app,
        pick_image(&artist.images, card_art),
        &artist.name,
        &gettext(app.locale, "Artist"),
        widgets::CardCover::portrait(playing_here),
    );
    if card.play || card.clicked {
        let picked = artist_item(app, artist);
        app.actions.push(Action::RememberSearchItem(picked));
    }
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
        .id(ui.make_persistent_id(("search-artist-menu", &artist.uri)))
        .show_context(&card.response, |ui| {
            widgets::context_menu_items(ui, app, &artist.uri, &artist.name, None);
        });
}

fn shelf_artists(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let palette = app.palette;
    let Some(page) = &results.artists else { return };
    if page.items.is_empty() {
        return;
    }
    widgets::shelf(
        ui,
        &palette,
        app.locale,
        "search-artists",
        &gettext(app.locale, "Artists"),
        |ui| {
            for artist in &page.items {
                artist_card(app, ui, artist);
            }
        },
    );
}

fn artists_grid(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let Some(page) = &results.artists else { return };
    widgets::grid(ui, |ui| {
        for artist in &page.items {
            artist_card(app, ui, artist);
        }
    });
}

fn album_card(app: &mut App, ui: &mut egui::Ui, album: &Album) {
    let subtitle = format!(
        "{} • {}",
        album.year().unwrap_or(""),
        join_names(album.artists.iter().map(|a| a.name.as_str()))
    );
    let context_here = app.playing_context_uri().as_deref() == Some(album.uri.as_str());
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
    if card.play || card.clicked {
        let picked = album_item(app, album);
        app.actions.push(Action::RememberSearchItem(picked));
    }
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
        .id(ui.make_persistent_id(("search-album-menu", &album.uri)))
        .show_context(&card.response, |ui| {
            widgets::context_menu_items(ui, app, &album.uri, &album.name, None);
        });
}

fn shelf_albums(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let palette = app.palette;
    let Some(page) = &results.albums else { return };
    if page.items.is_empty() {
        return;
    }
    widgets::shelf(
        ui,
        &palette,
        app.locale,
        "search-albums",
        &gettext(app.locale, "Albums"),
        |ui| {
            for album in &page.items {
                album_card(app, ui, album);
            }
        },
    );
}

fn albums_grid(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let Some(page) = &results.albums else { return };
    widgets::grid(ui, |ui| {
        for album in &page.items {
            album_card(app, ui, album);
        }
    });
}

fn playlist_card(app: &mut App, ui: &mut egui::Ui, playlist: &Playlist) {
    let context_here = app.playing_context_uri().as_deref() == Some(playlist.uri.as_str());
    let playing_here = context_here && app.believed_playing();
    let card_art = app.art_px(widgets::CARD_ART);
    let card = widgets::card(
        ui,
        app,
        pick_image(&playlist.images, card_art),
        &playlist.name,
        // Translators: {owner} is the name of the playlist's owner.
        &gettext(app.locale, "By {owner}").replace("{owner}", playlist.owner_name()),
        widgets::CardCover::square(playing_here),
    );
    if card.play || card.clicked {
        let picked = playlist_item(app, playlist);
        app.actions.push(Action::RememberSearchItem(picked));
    }
    if card.play {
        if context_here {
            app.actions.push(Action::TogglePlay);
        } else {
            app.actions.push(Action::PlayContext {
                uri: playlist.uri.clone(),
                offset_uri: None,
                offset_index: None,
            });
        }
    }
    if card.clicked {
        app.actions
            .push(Action::Open(Page::Playlist(playlist.id.clone())));
    }
    fastframe_ui::Menu::new()
        .id(ui.make_persistent_id(("search-playlist-menu", &playlist.uri)))
        .show_context(&card.response, |ui| {
            let owned = app.user_id().is_some_and(|id| playlist.owned_by(id));
            widgets::context_menu_items(
                ui,
                app,
                &playlist.uri,
                &playlist.name,
                owned.then_some(playlist),
            );
        });
}

fn shelf_playlists(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let palette = app.palette;
    let Some(page) = &results.playlists else {
        return;
    };
    if page.items.is_empty() {
        return;
    }
    widgets::shelf(
        ui,
        &palette,
        app.locale,
        "search-playlists",
        &gettext(app.locale, "Playlists"),
        |ui| {
            for playlist in &page.items {
                playlist_card(app, ui, playlist);
            }
        },
    );
}

fn playlists_grid(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let Some(page) = &results.playlists else {
        return;
    };
    widgets::grid(ui, |ui| {
        for playlist in &page.items {
            playlist_card(app, ui, playlist);
        }
    });
}

fn show_card(app: &mut App, ui: &mut egui::Ui, show: &Show) {
    let card_art = app.art_px(widgets::CARD_ART);
    let card = widgets::card(
        ui,
        app,
        pick_image(&show.images, card_art),
        &show.name,
        &show.publisher,
        widgets::CardCover::default(),
    );
    if card.clicked {
        let picked = show_item(app, show);
        app.actions.push(Action::RememberSearchItem(picked));
        app.actions.push(Action::Open(Page::Show(show.id.clone())));
    }
    fastframe_ui::Menu::new()
        .id(ui.make_persistent_id(("search-show-menu", &show.uri)))
        .show_context(&card.response, |ui| {
            widgets::context_menu_items(ui, app, &show.uri, &show.name, None);
        });
}

fn shelf_shows(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let palette = app.palette;
    let Some(page) = &results.shows else { return };
    if page.items.is_empty() {
        return;
    }
    widgets::shelf(
        ui,
        &palette,
        app.locale,
        "search-shows",
        &gettext(app.locale, "Podcasts"),
        |ui| {
            for show in &page.items {
                show_card(app, ui, show);
            }
        },
    );
}

fn shows_grid(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let Some(page) = &results.shows else { return };
    widgets::grid(ui, |ui| {
        for show in &page.items {
            show_card(app, ui, show);
        }
    });
}

fn episodes(app: &mut App, ui: &mut egui::Ui, results: &SearchResults, limit: usize) {
    let Some(page) = &results.episodes else {
        return;
    };
    for episode in page.items.iter().take(limit) {
        super::show::episode_row(app, ui, episode, None);
    }
}

#[allow(dead_code)]
fn align_right(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.with_layout(Layout::right_to_left(Align::Center), add);
}
