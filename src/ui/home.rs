//! The Home page.

use std::sync::Arc;

use egui::{Color32, CornerRadius, Rect, Sense, Vec2, pos2, vec2};

use crate::api::models::{
    Album, Artist, Episode, PlayHistory, PlayableItem, Playlist, Show, Track, pick_image,
};
use crate::app::App;
use crate::i18n::gettext;
use crate::model::{Action, HomeFilter, Loadable, Page, RowContext, TopPeriod};
use crate::theme::{self, Icon};

use super::widgets::{self, TrackRow};

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    if !app.network_reachable {
        let space = ((ui.available_height() - 160.0) / 2.0).max(48.0);
        ui.add_space(space);
        ui.vertical_centered(|ui| {
            theme::icon(ui, Icon::WifiOff, 54.0, palette.dim);
            ui.add_space(16.0);
            theme::text(
                ui,
                gettext(app.locale, "You're offline"),
                theme::bold(28.0),
                palette.text,
            );
            ui.add_space(8.0);
            theme::text(
                ui,
                gettext(
                    app.locale,
                    "Spotifast will reconnect automatically when your connection returns.",
                ),
                theme::regular(14.0),
                palette.secondary,
            );
        });
        return;
    }
    let filter = app.home.filter;
    if filter != HomeFilter::Podcasts {
        quick_access(app, ui);
        ui.add_space(12.0);
        new_releases(app, ui);
        if app.settings.home.made_for_you.visible {
            made_for_you(app, ui);
        }
        recently_played(app, ui);
        jump_back_in(app, ui);
        if app.settings.home.made_for_you.visible {
            top_mixes(app, ui);
        }
    } else {
        // No tiles to take the page's own colour from.
        ui.ctx().data_mut(|data| data.remove::<HomeHue>(hue_id()));
    }
    if filter != HomeFilter::Music {
        podcast_shelves(app, ui);
    }
    if filter != HomeFilter::Podcasts {
        top_tracks(app, ui);
        your_playlists(app, ui);
        top_artists(app, ui);
        stations(app, ui);
        albums_you_love(app, ui);
    }
    if filter != HomeFilter::Music {
        podcast_shows(app, ui);
    }
    if filter != HomeFilter::Podcasts && app.settings.home.recommendations.visible {
        recommendations(app, ui);
    }
    let_go_of_hue(ui.ctx());
}

/// The chips that narrow Home to its music or podcasts. They stay in place
/// while the shelves scroll under them.
pub fn filters(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let (all, music, podcasts) = (
        gettext(app.locale, "All"),
        gettext(app.locale, "Music"),
        gettext(app.locale, "Podcasts"),
    );
    let options = [
        (HomeFilter::All, all.as_ref()),
        (HomeFilter::Music, music.as_ref()),
        (HomeFilter::Podcasts, podcasts.as_ref()),
    ];
    if let Some(filter) = widgets::chips(ui, &palette, &options, app.home.filter) {
        app.actions.push(Action::SetHomeFilter(filter));
    }
}

/// What colours the page behind Home's tiles: the tile or card under the
/// pointer, or else the first tile.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum HomeHue {
    Liked,
    Cover(String),
}

fn hue_id() -> egui::Id {
    egui::Id::unique("home-hue")
}

/// The cover the pointer is on, and when it left it. Written by whichever
/// tile or card the pointer is over, and read by the next frame's [`tint`].
#[derive(Clone)]
struct HomeHover {
    hue: HomeHue,
    left: Option<f64>,
}

fn hover_id() -> egui::Id {
    egui::Id::unique("home-hue-hover")
}

/// How long a cover's colour stays once the pointer has left it, in seconds.
const HOVER_LINGER: f64 = 0.15;

/// Gives the page the colour of a cover under the pointer.
fn hover_hue(ui: &egui::Ui, hue: HomeHue) {
    let ctx = ui.ctx();
    // The page behind was drawn before its cards, so it takes a new colour
    // from the next frame.
    let shown = ctx.data(|data| data.get_temp::<HomeHue>(hover_id().with("shown")));
    if shown.as_ref() != Some(&hue) {
        ctx.request_repaint();
    }
    ctx.data_mut(|data| {
        data.insert_temp(hover_id().with("shown"), hue.clone());
        data.insert_temp(hover_id(), HomeHover { hue, left: None });
    });
}

/// The hue under the pointer. It stays a moment after the pointer leaves, so
/// the gap between two cards does not flash the page's own colour.
fn hovered_hue(ctx: &egui::Context) -> Option<HomeHue> {
    let now = ctx.input(|input| input.time);
    let hover = ctx.data(|data| data.get_temp::<HomeHover>(hover_id()))?;
    let left = hover.left.unwrap_or(now);
    let rest = HOVER_LINGER - (now - left);
    if rest <= 0.0 {
        ctx.data_mut(|data| data.remove::<HomeHover>(hover_id()));
        return None;
    }
    // A cover still under the pointer clears this again when it is drawn.
    let gone = HomeHover {
        left: Some(left),
        ..hover.clone()
    };
    ctx.data_mut(|data| data.insert_temp(hover_id(), gone));
    Some(hover.hue)
}

/// Draws again once a cover the pointer has left lets go of the page. Called
/// after every tile and card had its turn to say it is still pointed at.
fn let_go_of_hue(ctx: &egui::Context) {
    let left = ctx
        .data(|data| data.get_temp::<HomeHover>(hover_id()))
        .and_then(|hover| hover.left);
    if let Some(left) = left {
        let rest = HOVER_LINGER - (ctx.input(|input| input.time) - left);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(rest.max(0.0)));
    }
}

/// A card on Home, whose cover colours the page while the pointer is on it.
fn home_card(
    ui: &mut egui::Ui,
    app: &mut App,
    image: Option<&str>,
    title: &str,
    subtitle: &str,
    cover: widgets::CardCover,
) -> widgets::CardResponse {
    let card = widgets::card(ui, app, image, title, subtitle, cover);
    if let Some(image) = image
        && ui.rect_contains_pointer(card.response.rect)
    {
        hover_hue(ui, HomeHue::Cover(image.to_string()));
    }
    card
}

/// The colour Home's page takes, gliding from one cover's to the next.
pub(super) fn tint(app: &mut App, ctx: &egui::Context) -> Option<Color32> {
    #[derive(Clone, Copy)]
    struct Glide {
        from: Color32,
        to: Color32,
        since: f64,
    }
    const GLIDE: f32 = 0.28;
    let hue = hovered_hue(ctx).or_else(|| ctx.data(|data| data.get_temp::<HomeHue>(hue_id())));
    let target = match hue {
        Some(HomeHue::Liked) => Some(Color32::from_rgb(0x4a, 0x2f, 0xa8)),
        Some(HomeHue::Cover(url)) => app.tint_for(Some(&url)),
        None => app.playing_tint(),
    };
    let id = egui::Id::unique("home-hue-glide");
    let now = ctx.input(|input| input.time);
    let last = ctx.data(|data| data.get_temp::<Glide>(id));
    let seconds = crate::motion::seconds(ctx, GLIDE);
    let shown = |glide: Glide| {
        let t = if seconds <= 0.0 {
            1.0
        } else {
            ((now - glide.since) as f32 / seconds).clamp(0.0, 1.0)
        };
        (
            crate::motion::blend(glide.from, glide.to, t * (2.0 - t)),
            t < 1.0,
        )
    };
    // A cover whose colour is still being read keeps the last one.
    let Some(target) = target.or(last.map(|glide| glide.to)) else {
        return app.playing_tint();
    };
    let glide = match last {
        Some(glide) if glide.to == target => glide,
        Some(glide) => Glide {
            from: shown(glide).0,
            to: target,
            since: now,
        },
        None => Glide {
            from: target,
            to: target,
            since: now - 1.0,
        },
    };
    ctx.data_mut(|data| data.insert_temp(id, glide));
    let (color, moving) = shown(glide);
    if moving {
        ctx.request_repaint();
    }
    Some(color)
}

/// A Home shelf, as every shelf is ([`widgets::shelf`]). True when a linked
/// title was clicked.
fn home_shelf(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    locale: crate::i18n::Locale,
    linked: bool,
    id: &str,
    title: &str,
    cards: impl FnOnce(&mut egui::Ui),
) -> bool {
    if linked {
        widgets::linked_shelf(ui, palette, locale, id, title, cards)
    } else {
        widgets::shelf(ui, palette, locale, id, title, cards);
        false
    }
}

struct Tile {
    image: Option<String>,
    name: String,
    page: Page,
    uri: Option<String>,
    liked: bool,
    owned_playlist: Option<Playlist>,
    /// A song played on its own, which the tile plays and whose menu it
    /// offers, rather than a playlist, album or artist.
    song: Option<crate::api::models::Track>,
}

/// The height of a quick-access tile, and so the side of its cover.
const TILE_HEIGHT: f32 = 52.0;
/// How many quick-access tiles Home shows, as Spotify does.
const TILES: usize = 8;

/// What was played most recently, as Spotify's Home shows it: the playlists,
/// albums, artists and podcasts songs were played from, Liked Songs, and
/// songs played on their own, newest first (#942). Until Spotify's play
/// history arrives, or when it holds fewer, Liked Songs and the first
/// playlists in the Library fill the rest.
fn quick_access_tiles(app: &App) -> Vec<Tile> {
    played_from(app, TILES, true)
}

/// The places songs were last played from, newest first and at most `limit`;
/// with `fill`, the Library makes up for what the history lacks.
fn played_from(app: &App, limit: usize, fill: bool) -> Vec<Tile> {
    let tile_art = app.art_px(TILE_HEIGHT);
    let collection = app
        .user
        .as_ref()
        .map(|user| crate::link::liked_songs_uri(&user.id));
    let liked_tile = || Tile {
        image: None,
        name: gettext(app.locale, "Liked Songs").into_owned(),
        page: Page::LikedSongs,
        uri: collection.clone(),
        liked: true,
        owned_playlist: None,
        song: None,
    };
    let playlist_tile = |playlist: &Playlist| Tile {
        image: pick_image(&playlist.images, tile_art).map(str::to_string),
        name: playlist.name.clone(),
        page: Page::Playlist(playlist.id.clone()),
        uri: Some(playlist.uri.clone()),
        liked: false,
        owned_playlist: app
            .user_id()
            .is_some_and(|id| playlist.owned_by(id))
            .then(|| playlist.clone()),
        song: None,
    };
    let mut tiles: Vec<Tile> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for play in app.home.recently_played.get().into_iter().flatten() {
        if tiles.len() == limit {
            break;
        }
        let track = &play.track;
        let context = play.context.as_ref().map(|context| context.uri.as_str());
        let tile = match context.map(|uri| (uri, uri.rsplit(':').next().unwrap_or(""))) {
            Some((uri, _)) if uri.ends_with(":collection") => Some(liked_tile()),
            Some((uri, id)) if uri.starts_with("spotify:playlist:") => {
                app.known_playlist(id).map(playlist_tile)
            }
            Some((uri, id)) if uri.starts_with("spotify:album:") => app
                .known_album(id)
                .or(track.album.as_ref().filter(|album| album.id == id))
                .map(|album| Tile {
                    image: pick_image(&album.images, tile_art).map(str::to_string),
                    name: album.name.clone(),
                    page: Page::Album(album.id.clone()),
                    uri: Some(uri.to_string()),
                    liked: false,
                    owned_playlist: None,
                    song: None,
                }),
            Some((uri, id)) if uri.starts_with("spotify:artist:") => {
                app.known_artist(id).map(|artist| Tile {
                    image: pick_image(&artist.images, tile_art).map(str::to_string),
                    name: artist.name.clone(),
                    page: Page::Artist(artist.id.clone()),
                    uri: Some(uri.to_string()),
                    liked: false,
                    owned_playlist: None,
                    song: None,
                })
            }
            Some((uri, id)) if uri.starts_with("spotify:show:") => {
                app.known_show(id).map(|show| Tile {
                    image: pick_image(&show.images, tile_art).map(str::to_string),
                    name: show.name.clone(),
                    page: Page::Show(show.id.clone()),
                    uri: Some(uri.to_string()),
                    liked: false,
                    owned_playlist: None,
                    song: None,
                })
            }
            // A song played on its own, or from somewhere Home cannot name.
            _ => track
                .album
                .as_ref()
                .filter(|album| !album.id.is_empty())
                .map(|album| Tile {
                    image: track.image(tile_art).map(str::to_string),
                    name: track.name.clone(),
                    page: Page::Album(album.id.clone()),
                    uri: Some(track.uri.clone()),
                    liked: false,
                    owned_playlist: None,
                    song: Some(track.clone()),
                }),
        };
        if let Some(tile) = tile
            && seen.insert(tile.page.clone())
        {
            tiles.push(tile);
        }
    }
    if !fill {
        return tiles;
    }
    let library = app.library.playlists.get().into_iter().flatten();
    for tile in std::iter::once(liked_tile()).chain(library.map(playlist_tile)) {
        if tiles.len() == limit {
            break;
        }
        if seen.insert(tile.page.clone()) {
            tiles.push(tile);
        }
    }
    tiles
}

fn quick_access(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let tiles = quick_access_tiles(app);
    let available = ui.available_width();
    let columns = if available < 900.0 { 2 } else { 4 };
    let gap = 8.0;
    let tile_width = (available - gap * (columns as f32 - 1.0)) / columns as f32;
    let rows = tiles.len().div_ceil(columns);
    let hue = |tile: &Tile| {
        if tile.liked {
            Some(HomeHue::Liked)
        } else {
            tile.image.clone().map(HomeHue::Cover)
        }
    };
    let page_hue = tiles.first().and_then(hue);
    for row in 0..rows {
        if row > 0 {
            ui.add_space(gap - ui.spacing().item_spacing.y);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for column in 0..columns {
                let Some(Tile {
                    image,
                    name,
                    page,
                    uri,
                    liked,
                    owned_playlist,
                    song,
                }) = tiles.get(row * columns + column)
                else {
                    break;
                };
                let (rect, response) =
                    ui.allocate_exact_size(vec2(tile_width, TILE_HEIGHT), Sense::click_and_drag());
                if let Some(uri) = uri
                    .as_deref()
                    .filter(|uri| crate::util::uri_kind(uri) == Some("album"))
                {
                    widgets::set_album_drag(ui.ctx(), &response, uri, name, image.as_deref());
                }
                if ui.is_rect_visible(rect) {
                    let hovered = ui.rect_contains_pointer(rect);
                    if hovered && let Some(hue) = hue(&tiles[row * columns + column]) {
                        hover_hue(ui, hue);
                    }
                    let shown = crate::motion::hover(ui.ctx(), response.id, hovered);
                    // See-through, so the page's colour shows in the tiles.
                    let fill = palette.text.gamma_multiply(0.09 + 0.10 * shown);
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(theme::RADIUS), fill);
                    let cover = Rect::from_min_size(rect.min, Vec2::splat(TILE_HEIGHT));
                    if *liked {
                        super::sidebar::liked_cover(ui, cover, f32::from(theme::RADIUS));
                    } else {
                        widgets::paint_cover(
                            ui,
                            &palette,
                            image.as_deref(),
                            cover,
                            f32::from(theme::RADIUS),
                            Icon::Music,
                            Some(app.backend.art()),
                        );
                    }
                    let play_room = if hovered && uri.is_some() { 50.0 } else { 10.0 };
                    let text_rect = Rect::from_min_max(
                        pos2(cover.right() + 10.0, rect.top()),
                        pos2(rect.right() - play_room, rect.bottom()),
                    );
                    let galley = widgets::ellipsized(
                        ui,
                        name,
                        theme::bold(13.5),
                        palette.text,
                        text_rect.width().max(1.0),
                        2,
                    );
                    paint_text(
                        ui,
                        &galley,
                        text_rect,
                        rect.center().y - galley.size().y / 2.0,
                    );
                    if shown > 0.0
                        && let Some(uri) = uri
                    {
                        let here = tile_plays(app, uri, song.is_some());
                        let playing_here = here && app.believed_playing();
                        let button = Rect::from_center_size(
                            pos2(rect.right() - 26.0, rect.center().y),
                            Vec2::splat(32.0),
                        );
                        let faint = |color: Color32| color.gamma_multiply(shown);
                        if theme::circle_button_in_cell(
                            ui,
                            response.id.with("play"),
                            button,
                            if playing_here {
                                Icon::PauseFilled
                            } else {
                                Icon::PlayFilled
                            },
                            32.0 * (0.8 + 0.2 * shown),
                            faint(palette.accent),
                            faint(palette.accent_hover),
                            faint(palette.on_accent),
                            &gettext(app.locale, if playing_here { "Pause" } else { "Play" }),
                        )
                        .clicked()
                        {
                            if here {
                                app.actions.push(Action::TogglePlay);
                            } else if song.is_some() {
                                app.actions.push(Action::PlayUris {
                                    uris: vec![uri.clone()],
                                    index: 0,
                                });
                            } else {
                                app.actions.push(Action::PlayContext {
                                    uri: uri.clone(),
                                    offset_uri: None,
                                    offset_index: None,
                                });
                            }
                        }
                    }
                }
                if response.clicked() {
                    app.actions.push(Action::Open(page.clone()));
                }
                if !liked && let Some(uri) = uri {
                    fastframe_ui::Menu::new()
                        .id(ui.make_persistent_id(("quick-access-menu", uri)))
                        .show_context(&response, |ui| match song {
                            Some(track) => widgets::item_menu(
                                ui,
                                app,
                                &PlayableItem::Track(track.clone()),
                                None,
                                None,
                            ),
                            None => widgets::context_menu_items(
                                ui,
                                app,
                                uri,
                                name,
                                owned_playlist.as_ref(),
                            ),
                        });
                }
            }
        });
    }
    ui.ctx().data_mut(|data| match page_hue {
        Some(hue) => {
            data.insert_temp(hue_id(), hue);
        }
        None => data.remove::<HomeHue>(hue_id()),
    });
}

/// Whether a tile's button pauses and resumes what plays. A song's own tile
/// does while that song is the one playing, not for the recommendations that
/// follow it, though Spotify still names the song as what they play from.
fn tile_plays(app: &App, uri: &str, song: bool) -> bool {
    if song {
        app.is_current_song(uri)
    } else {
        app.current_context_uri().as_deref() == Some(uri)
    }
}

/// Paints wrapped text at its own side of `room`, right-to-left text on the
/// right.
fn paint_text(ui: &egui::Ui, galley: &Arc<egui::Galley>, room: Rect, top: f32) {
    let x = match galley.job.halign {
        egui::Align::RIGHT => room.right(),
        egui::Align::Center => room.center().x,
        _ => room.left(),
    };
    ui.painter()
        .galley(pos2(x, top), Arc::clone(galley), Color32::PLACEHOLDER);
}

/// Plays `uri` from a card, or pauses and resumes it when it is what plays.
fn play_context(app: &mut App, uri: &str) {
    if app.current_context_uri().as_deref() == Some(uri) {
        app.actions.push(Action::TogglePlay);
    } else {
        app.actions.push(Action::PlayContext {
            uri: uri.to_string(),
            offset_uri: None,
            offset_index: None,
        });
    }
}

fn plays_here(app: &App, uri: &str) -> bool {
    app.current_context_uri().as_deref() == Some(uri) && app.believed_playing()
}

/// The places played from before those on the tiles.
fn jump_back_in(app: &mut App, ui: &mut egui::Ui) {
    const MOST: usize = 24;
    let palette = app.palette;
    let places: Vec<Tile> = played_from(app, TILES + MOST, false)
        .into_iter()
        .skip(TILES)
        .filter(|tile| !tile.liked && tile.song.is_none() && tile.uri.is_some())
        .collect();
    if places.len() < 3 {
        return;
    }
    let title = gettext(app.locale, "Jump back in");
    home_shelf(ui, &palette, app.locale, false, "jump-back", &title, |ui| {
        for place in &places {
            let Some(uri) = &place.uri else { continue };
            let artist = matches!(place.page, Page::Artist(_));
            let kind = match place.page {
                Page::Artist(_) => gettext(app.locale, "Artist"),
                Page::Album(_) => gettext(app.locale, "Album"),
                Page::Show(_) => gettext(app.locale, "Podcast"),
                _ => gettext(app.locale, "Playlist"),
            };
            let playing = plays_here(app, uri);
            let cover = if artist {
                widgets::CardCover::portrait(playing)
            } else {
                widgets::CardCover::square(playing)
            };
            let card = home_card(ui, app, place.image.as_deref(), &place.name, &kind, cover);
            if card.play {
                play_context(app, uri);
            }
            if card.clicked {
                app.actions.push(Action::Open(place.page.clone()));
            }
            fastframe_ui::Menu::new()
                .id(ui.make_persistent_id(("home-jump-back-menu", uri)))
                .show_context(&card.response, |ui| {
                    widgets::context_menu_items(
                        ui,
                        app,
                        uri,
                        &place.name,
                        place.owned_playlist.as_ref(),
                    );
                });
        }
    });
}

/// The playlists the account made, in the Library's order.
fn your_playlists(app: &mut App, ui: &mut egui::Ui) {
    const MOST: usize = 24;
    let palette = app.palette;
    let Some(user) = app.user_id().map(str::to_string) else {
        return;
    };
    let playlists: Vec<Playlist> = app
        .library
        .playlists
        .get()
        .into_iter()
        .flatten()
        .filter(|playlist| playlist.owned_by(&user))
        .take(MOST)
        .cloned()
        .collect();
    if playlists.is_empty() {
        return;
    }
    let title = gettext(app.locale, "Your playlists");
    home_shelf(
        ui,
        &palette,
        app.locale,
        false,
        "your-playlists",
        &title,
        |ui| {
            playlist_cards(app, ui, "home-your_playlists-menu", &playlists);
        },
    );
}

/// Whether an album's name marks it as Christmas music.
fn is_christmas(name: &str) -> bool {
    const WORDS: [&str; 8] = [
        "christmas",
        "xmas",
        "kerst",
        "weihnacht",
        "navidad",
        "natale",
        "noël",
        "santa claus",
    ];
    let name = name.to_lowercase();
    WORDS.iter().any(|word| name.contains(word))
}

/// The albums the listener plays most: those of the top songs of the last
/// half year, which count double, and of the last month, and of the songs
/// played lately. An album only saved long ago is not among them, singles
/// are left out, and Christmas albums show in December only.
fn loved_albums(
    half_year: &[Track],
    month: &[Track],
    recent: &[PlayHistory],
    december: bool,
) -> Vec<Album> {
    const MOST: usize = 24;
    let rank = |index: usize| 60_usize.saturating_sub(index).max(1);
    let ranked = |tracks: &[Track], weight: usize| {
        let albums = tracks.iter().enumerate();
        albums
            .filter_map(|(index, track)| Some((track.album.clone()?, weight * rank(index))))
            .collect::<Vec<_>>()
    };
    let mut plays = ranked(half_year, 2);
    plays.extend(ranked(month, 1));
    plays.extend(
        recent
            .iter()
            .filter_map(|play| Some((play.track.album.clone()?, 12))),
    );
    let mut albums: Vec<(Album, usize)> = Vec::new();
    for (album, score) in plays {
        if album.id.is_empty()
            || album.images.is_empty()
            || album.is_single_release()
            || (!december && is_christmas(&album.name))
        {
            continue;
        }
        match albums.iter_mut().find(|(known, _)| known.id == album.id) {
            Some((_, total)) => *total += score,
            None => albums.push((album, score)),
        }
    }
    albums.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
    albums
        .into_iter()
        .take(MOST)
        .map(|(album, _)| album)
        .collect()
}

/// The albums played most.
fn albums_you_love(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    // Home reads only the period its top songs show. Ask for the half year
    // once as well, which says more about taste than the last weeks do.
    let asked = egui::Id::unique("home-half-year-asked");
    if app.user_id().is_some() && ui.data(|data| data.get_temp::<bool>(asked)).is_none() {
        ui.data_mut(|data| data.insert_temp(asked, true));
        app.refresh_top_tracks(TopPeriod::MediumTerm);
    }
    let top = |period: TopPeriod| {
        let tracks = app.home.top_tracks_by_period[period.index()].get();
        tracks.map_or(&[][..], Vec::as_slice)
    };
    let albums = loved_albums(
        top(TopPeriod::MediumTerm),
        top(TopPeriod::ShortTerm),
        app.home
            .recently_played
            .get()
            .map_or(&[][..], Vec::as_slice),
        jiff::ZonedDateTime::now().month() == 12,
    );
    if albums.len() < 4 {
        return;
    }
    let title = gettext(app.locale, "Albums you love");
    home_shelf(
        ui,
        &palette,
        app.locale,
        false,
        "loved-albums",
        &title,
        |ui| {
            for album in &albums {
                release_card(app, ui, "home-loved_albums-menu", album);
            }
        },
    );
}

/// A radio station Home offers: an artist's, or a song's.
#[derive(Clone, Debug, PartialEq)]
struct Station {
    uri: String,
    name: String,
    /// The song the station is for, or the one that suggested the artist.
    song: Track,
}

impl Station {
    fn is_song(&self) -> bool {
        self.uri == self.song.uri
    }
}

/// Stations from the songs played most, one per artist, in turn with other
/// artists on them than `shown`, the ones Home already lists.
fn station_picks<'a>(songs: impl Iterator<Item = &'a Track>, shown: &[Artist]) -> Vec<Station> {
    const EACH: usize = 10;
    let mut for_songs: Vec<Station> = Vec::new();
    let mut for_artists: Vec<Station> = Vec::new();
    let mut led = std::collections::HashSet::new();
    let mut seen = std::collections::HashSet::new();
    for song in songs {
        let lead = song.artists.first().map(|artist| artist.name.clone());
        if for_songs.len() < EACH
            && crate::util::station_uri(&song.uri).is_some()
            && led.insert(lead)
        {
            for_songs.push(Station {
                uri: song.uri.clone(),
                name: song.name.clone(),
                song: song.clone(),
            });
        }
        for artist in &song.artists {
            let Some(uri) = &artist.uri else { continue };
            if for_artists.len() < EACH
                && crate::util::station_uri(uri).is_some()
                && !shown.iter().any(|known| known.uri == *uri)
                && seen.insert(uri.clone())
            {
                for_artists.push(Station {
                    uri: uri.clone(),
                    name: artist.name.clone(),
                    song: song.clone(),
                });
            }
        }
    }
    let (mut songs, mut artists) = (for_songs.into_iter(), for_artists.into_iter());
    let mut picks = Vec::new();
    loop {
        let (song, artist) = (songs.next(), artists.next());
        if song.is_none() && artist.is_none() {
            return picks;
        }
        picks.extend(song);
        picks.extend(artist);
    }
}

/// Radio stations to try, with Spotify's own radio covers. A card opens its
/// station's page.
fn stations(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let songs = app
        .home
        .top_tracks_by_period
        .iter()
        .filter_map(Loadable::get)
        .flatten();
    let shown = app.home.top_artists.get().map_or(&[][..], Vec::as_slice);
    let stations = station_picks(songs, shown);
    if stations.is_empty() {
        return;
    }
    let title = gettext(app.locale, "Recommended stations");
    home_shelf(ui, &palette, app.locale, false, "stations", &title, |ui| {
        for station in &stations {
            let card_art = app.art_px(widgets::CARD_ART);
            // Without a radio cover, the artist's portrait or the song's own.
            let cover = crate::util::radio_cover(&station.uri)
                .filter(|cover| !app.backend.art().has_failed(cover))
                .or_else(|| {
                    let id = crate::util::uri_id(&station.uri)?;
                    let artist = app.known_artist(id).filter(|_| !station.is_song())?;
                    pick_image(&artist.images, card_art).map(str::to_string)
                })
                .or_else(|| station.song.image(card_art).map(str::to_string));
            let card = home_card(
                ui,
                app,
                cover.as_deref(),
                &station.name,
                &gettext(app.locale, "Radio"),
                widgets::CardCover::default(),
            );
            if card.clicked {
                app.actions.push(if station.is_song() {
                    Action::OpenSongRadio {
                        uri: station.uri.clone(),
                        track: Box::new(station.song.clone()),
                    }
                } else {
                    Action::Open(Page::Radio(station.uri.clone()))
                });
            }
            fastframe_ui::Menu::new()
                .id(ui.make_persistent_id(("home-stations-menu", &station.uri)))
                .show_context(&card.response, |ui| {
                    if station.is_song() {
                        let song = PlayableItem::Track(station.song.clone());
                        widgets::item_menu(ui, app, &song, None, None);
                    } else {
                        widgets::context_menu_items(ui, app, &station.uri, &station.name, None);
                    }
                });
        }
    });
}

/// Renders session Home cards or approximate fallback cards in the same shelf.
fn made_for_you(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let (playlists, loading, failure) = match &app.home.made_for_you {
        Loadable::Loaded(playlists) => (playlists.clone(), false, None),
        Loadable::Loading | Loadable::NotLoaded => (Vec::new(), true, None),
        Loadable::Failed(error) => (Vec::new(), false, Some(error.clone())),
    };
    if playlists.is_empty() && !loading && failure.is_none() {
        return;
    }
    home_shelf(
        ui,
        &palette,
        app.locale,
        false,
        "made-for-you",
        &gettext(app.locale, "Made for you"),
        |ui| {
            if playlists.is_empty() && loading {
                widgets::skeleton_cards(ui, &palette, app.locale, 7, false);
            } else if playlists.is_empty()
                && let Some(message) = &failure
            {
                widgets::error_row(ui, app, message, Some(Page::Home));
            }
            playlist_cards(app, ui, "home-made_for_you-menu", &playlists);
        },
    );
}

fn top_mixes(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let Some(playlists) = app
        .home
        .top_mixes
        .get()
        .filter(|playlists| !playlists.is_empty())
        .cloned()
    else {
        return;
    };
    home_shelf(
        ui,
        &palette,
        app.locale,
        false,
        "top-mixes",
        &gettext(app.locale, "Your top mixes"),
        |ui| playlist_cards(app, ui, "home-top_mixes-menu", &playlists),
    );
}

/// How many of `count` new releases show as large cards, each `large` wide
/// with `gap` after it, in a row `width` wide. The large card never grows:
/// another one takes the room that the small cards leave empty.
fn large_releases(count: usize, width: f32, large: f32, gap: f32) -> usize {
    let small = widgets::CARD_WIDTH + widgets::CARD_GAP / 2.0;
    let mut best = (1, f32::INFINITY);
    for cards in 1..=count {
        let used = cards as f32 * (large + gap) - gap;
        let rest = width - used;
        if rest < 0.0 {
            break;
        }
        let others = (count - cards) as f32;
        let empty = if others > 0.0 {
            // The small cards need a column at least one of them wide.
            if rest - gap < widgets::CARD_WIDTH {
                continue;
            }
            (rest - gap - others * small).max(0.0)
        } else {
            rest
        };
        if empty < best.1 {
            best = (cards, empty);
        }
        // Less than half a card is no gap to fill.
        if empty < small / 2.0 {
            break;
        }
    }
    best.0
}

/// The latest releases from followed artists. A card opens its release;
/// the title opens the page that plays all their songs, newest first.
fn new_releases(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let (albums, loading, failure) = match &app.home.new_releases {
        Loadable::Loaded(albums) => (albums.clone(), false, None),
        Loadable::Loading | Loadable::NotLoaded => (Vec::new(), true, None),
        Loadable::Failed(error) => (Vec::new(), false, Some(error.clone())),
    };
    if albums.is_empty() && !loading && failure.is_none() {
        return;
    }
    if albums.is_empty() {
        release_shelf(app, ui, &albums, loading, failure.as_deref());
        return;
    }
    let card_height = widgets::card_row_height(ui);
    let width = ui.available_width();
    // The newest ones large, beside the rest where there is room.
    if albums.len() < 2 || width < 820.0 {
        let (rect, _) = ui.allocate_exact_size(
            vec2(width, FEATURE_HEAD + 12.0 + card_height),
            Sense::hover(),
        );
        feature(app, ui, &albums[0], rect);
        if albums.len() > 1 {
            release_shelf(app, ui, &albums[1..], false, None);
        } else {
            ui.add_space(12.0);
        }
        return;
    }
    let gap = 32.0;
    let large = ((width - gap) / 2.5).max(330.0);
    let featured = large_releases(albums.len(), width, large, gap);
    let title = gettext(app.locale, "New releases");
    // Without small cards beside them, the title goes over the large ones.
    if featured == albums.len() {
        ui.add_space(8.0);
        let font = theme::bold(widgets::SHELF_TITLE);
        if theme::link(ui, &*title, font, palette.text).clicked() {
            app.actions.push(Action::Open(Page::NewReleases));
        }
        ui.add_space(6.0);
    }
    let (rect, _) = ui.allocate_exact_size(
        vec2(width, FEATURE_HEAD + 6.0 + card_height),
        Sense::hover(),
    );
    for (index, album) in albums[..featured].iter().enumerate() {
        let left = rect.left() + index as f32 * (large + gap);
        let at = rect.with_min_x(left).with_max_x(left + large);
        feature(app, ui, album, at);
    }
    if featured == albums.len() {
        ui.add_space(12.0);
        return;
    }
    let column = rect.with_min_x(rect.left() + featured as f32 * (large + gap));
    let mut head = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("new-releases-head")
            .max_rect(Rect::from_min_max(
                column.min,
                pos2(column.right(), column.top() + FEATURE_HEAD),
            ))
            .layout(egui::Layout::bottom_up(egui::Align::Min)),
    );
    if theme::link(
        &mut head,
        &*title,
        theme::bold(widgets::SHELF_TITLE),
        palette.text,
    )
    .clicked()
    {
        app.actions.push(Action::Open(Page::NewReleases));
    }
    // The first cover lines up with the title over it.
    let mut cards = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("new-releases-cards")
            .max_rect(Rect::from_min_max(
                pos2(
                    column.left() - widgets::CARD_PAD,
                    column.top() + FEATURE_HEAD + 2.0,
                ),
                column.max,
            ))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    widgets::shelf_cards(&mut cards, &palette, app.locale, "new-releases", |ui| {
        for album in &albums[featured..] {
            release_card(app, ui, "home-new-releases-menu", album);
        }
    });
    ui.add_space(12.0);
}

/// The height of the line over the large new release and the shelf beside it.
const FEATURE_HEAD: f32 = 50.0;

fn release_shelf(
    app: &mut App,
    ui: &mut egui::Ui,
    albums: &[Album],
    loading: bool,
    failure: Option<&str>,
) {
    let palette = app.palette;
    let title = gettext(app.locale, "New releases");
    let open = home_shelf(
        ui,
        &palette,
        app.locale,
        true,
        "new-releases",
        &title,
        |ui| {
            if albums.is_empty() && loading {
                widgets::loading_row(ui, &palette, app.locale);
            } else if albums.is_empty()
                && let Some(message) = failure
            {
                widgets::error_row(ui, app, message, Some(Page::Home));
            }
            for album in albums {
                release_card(app, ui, "home-new-releases-menu", album);
            }
        },
    );
    if open {
        app.actions.push(Action::Open(Page::NewReleases));
    }
}

/// A new release as one large card in its cover's colour, under the
/// name of the artist it is from.
fn feature(app: &mut App, ui: &mut egui::Ui, album: &Album, rect: Rect) {
    const PAD: f32 = 12.0;
    let palette = app.palette;
    let locale = app.locale;
    let artist = album.artists.first().cloned();
    let face = artist
        .as_ref()
        .and_then(|artist| artist.id.as_deref())
        .and_then(|id| app.known_artist(id))
        .and_then(|artist| pick_image(&artist.images, app.art_px(FEATURE_HEAD)))
        .map(str::to_string);
    let mut left = rect.left();
    if let Some(face) = &face {
        let round = Rect::from_min_size(rect.min, Vec2::splat(FEATURE_HEAD));
        widgets::paint_cover(
            ui,
            &palette,
            Some(face),
            round,
            FEATURE_HEAD / 2.0,
            Icon::User,
            Some(app.backend.art()),
        );
        left = round.right() + 12.0;
    }
    let mut head = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("feature-head", &album.uri))
            .max_rect(Rect::from_min_max(
                pos2(left, rect.top()),
                pos2(rect.right(), rect.top() + FEATURE_HEAD),
            ))
            .layout(egui::Layout::bottom_up(egui::Align::Min)),
    );
    head.spacing_mut().item_spacing.y = 2.0;
    head.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
    let name = artist.as_ref().map_or("", |artist| artist.name.as_str());
    let link = theme::link(
        &mut head,
        name,
        theme::bold(widgets::SHELF_TITLE),
        palette.text,
    );
    if link.clicked()
        && let Some(id) = artist.as_ref().and_then(|artist| artist.id.clone())
    {
        app.actions.push(Action::Open(Page::Artist(id)));
    }
    theme::text(
        &mut head,
        gettext(locale, "New release from"),
        theme::regular(13.0),
        palette.secondary,
    );

    // Level with the covers on the shelf beside it.
    let card = Rect::from_min_max(
        pos2(rect.left(), rect.top() + FEATURE_HEAD + 12.0),
        pos2(rect.right(), rect.bottom() - 6.0),
    );
    let image = pick_image(&album.images, app.art_px(176.0)).map(str::to_string);
    let id = ui.make_persistent_id(("feature", &album.uri));
    let response = ui.interact(card, id, Sense::click_and_drag());
    let kind = album.kind_label(locale);
    let artists =
        crate::api::models::join_names(album.artists.iter().map(|artist| artist.name.as_str()));
    let line = if artists.is_empty() {
        kind.into_owned()
    } else {
        format!("{kind} • {artists}")
    };
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            ui.is_enabled(),
            format!("{}, {line}", album.name),
        )
    });
    widgets::set_album_drag(
        ui.ctx(),
        &response,
        &album.uri,
        &album.name,
        image.as_deref(),
    );
    let mut acted = false;
    if ui.is_rect_visible(card) {
        let hovered = ui.rect_contains_pointer(card);
        if hovered && let Some(image) = &image {
            hover_hue(ui, HomeHue::Cover(image.clone()));
        }
        let warm = crate::motion::hover(ui.ctx(), id, hovered);
        let tone = tone(app, image.as_deref());
        let mix = |share: f32| crate::motion::blend(palette.window, tone, share);
        ui.painter().add(widgets::rounded_gradient(
            card,
            f32::from(theme::RADIUS),
            vec2(1.0, 0.36),
            mix(0.55 + 0.15 * warm),
            mix(0.18 + 0.10 * warm),
        ));
        let side = (card.height() - 2.0 * PAD).min(card.width() * 0.45);
        let cover = Rect::from_min_size(card.min + Vec2::splat(PAD), Vec2::splat(side));
        widgets::paint_shadow(ui, &palette, cover, f32::from(theme::RADIUS));
        widgets::paint_cover(
            ui,
            &palette,
            image.as_deref(),
            cover,
            f32::from(theme::RADIUS),
            Icon::Music,
            Some(app.backend.art()),
        );
        let text = Rect::from_min_max(
            pos2(cover.right() + 18.0, card.top() + PAD + 8.0),
            pos2(card.right() - PAD - 4.0, card.bottom() - PAD - 2.0),
        );
        let small = widgets::ellipsized(
            ui,
            &line,
            theme::regular(13.0),
            palette.text.gamma_multiply(0.8),
            text.width().max(1.0),
            1,
        );
        paint_text(ui, &small, text, text.top());
        let title = widgets::ellipsized(
            ui,
            &album.name,
            theme::bold(25.0),
            palette.text,
            text.width().max(1.0),
            3,
        );
        paint_text(ui, &title, text, text.top() + small.size().y + 6.0);

        let saved = app.is_saved(&album.uri) == Some(true);
        let cell = Rect::from_center_size(
            pos2(text.left() + 12.0, text.bottom() - 24.0),
            Vec2::splat(32.0),
        );
        let (icon, color, hover, tooltip) = if saved {
            (
                Icon::CircleCheck,
                palette.accent,
                palette.accent_hover,
                gettext(locale, "Remove from Your Library"),
            )
        } else {
            (
                Icon::CirclePlus,
                palette.text.gamma_multiply(0.8),
                palette.text,
                gettext(locale, "Save to Your Library"),
            )
        };
        if theme::icon_button_in_cell(
            ui,
            id.with("save"),
            cell,
            icon,
            24.0,
            color,
            hover,
            false,
            &tooltip,
        )
        .clicked()
        {
            acted = true;
            app.actions.push(Action::ToggleSaved(album.uri.clone()));
        }
        let playing = plays_here(app, &album.uri);
        if theme::circle_button_in_cell(
            ui,
            id.with("play"),
            Rect::from_center_size(
                pos2(text.right() - 24.0, text.bottom() - 24.0),
                Vec2::splat(48.0),
            ),
            if playing {
                Icon::PauseFilled
            } else {
                Icon::PlayFilled
            },
            48.0,
            palette.accent,
            palette.accent_hover,
            palette.on_accent,
            &gettext(locale, if playing { "Pause" } else { "Play" }),
        )
        .clicked()
        {
            acted = true;
            play_context(app, &album.uri);
        }
    }
    theme::focus_ring(ui, &response);
    if response.clicked() && !acted {
        app.actions
            .push(Action::Open(Page::Album(album.id.clone())));
    }
    fastframe_ui::Menu::new()
        .id(ui.make_persistent_id(("home-feature-menu", &album.uri)))
        .show_context(&response, |ui| {
            widgets::context_menu_items(ui, app, &album.uri, &album.name, None);
        });
}

/// A cover's own colour, or the surface colour until it is known.
fn tone(app: &mut App, image: Option<&str>) -> Color32 {
    let plain = app.palette.surface_active;
    app.tint_for(image).unwrap_or(plain)
}

fn release_card(app: &mut App, ui: &mut egui::Ui, menu: &str, album: &Album) {
    let artists =
        crate::api::models::join_names(album.artists.iter().map(|artist| artist.name.as_str()));
    let subtitle = if artists.is_empty() {
        album.kind_label(app.locale).into_owned()
    } else {
        format!("{} • {artists}", album.kind_label(app.locale))
    };
    let context_here = app.current_context_uri().as_deref() == Some(album.uri.as_str());
    let playing_here = context_here && app.believed_playing();
    let card_art = app.art_px(widgets::CARD_ART);
    let card = home_card(
        ui,
        app,
        pick_image(&album.images, card_art),
        &album.name,
        &subtitle,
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
    }
    fastframe_ui::Menu::new()
        .id(ui.make_persistent_id((menu, &album.uri)))
        .show_context(&card.response, |ui| {
            widgets::context_menu_items(ui, app, &album.uri, &album.name, None);
        });
}

fn playlist_cards(app: &mut App, ui: &mut egui::Ui, menu: &str, playlists: &[Playlist]) {
    for playlist in playlists {
        let subtitle = playlist
            .description
            .as_deref()
            .map(crate::util::strip_html)
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| {
                // Translators: {owner} is the name of the playlist's owner.
                gettext(app.locale, "By {owner}").replace("{owner}", playlist.owner_name())
            });
        let playing_context = app.current_context_uri();
        // A device playing DJ may report its session rather than the playlist.
        let context_here = playing_context.as_deref() == Some(playlist.uri.as_str())
            || (playlist.uri == crate::made_for_you::UNSUPPORTED_DJ_URI
                && playing_context
                    .as_deref()
                    .is_some_and(crate::dj::is_dj_context));
        let playing_here = context_here && app.believed_playing();
        let card_art = app.art_px(widgets::CARD_ART);
        let card = home_card(
            ui,
            app,
            pick_image(&playlist.images, card_art),
            &playlist.name,
            &subtitle,
            widgets::CardCover::square(playing_here),
        );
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
        // DJ has no page: opening it starts DJ, or pauses and resumes it.
        if card.clicked {
            app.actions
                .push(Action::Open(Page::Playlist(playlist.id.clone())));
        }
        fastframe_ui::Menu::new()
            .id(ui.make_persistent_id((menu, &playlist.uri)))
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
}

fn recently_played(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let history = match app.home.recently_played.clone() {
        Loadable::Loaded(history) => history,
        Loadable::Loading | Loadable::NotLoaded => {
            home_shelf(
                ui,
                &palette,
                app.locale,
                false,
                "recent",
                &gettext(app.locale, "Recently played"),
                |ui| widgets::skeleton_cards(ui, &palette, app.locale, 7, false),
            );
            return;
        }
        Loadable::Failed(message) => {
            home_shelf(
                ui,
                &palette,
                app.locale,
                false,
                "recent",
                &gettext(app.locale, "Recently played"),
                |ui| {
                    widgets::error_row(ui, app, &message, Some(Page::Home));
                },
            );
            return;
        }
    };
    let mut seen = std::collections::HashSet::new();
    let tracks: Vec<_> = history
        .into_iter()
        .filter(|entry| {
            entry
                .track
                .id
                .as_ref()
                .is_some_and(|id| seen.insert(id.clone()))
        })
        .take(16)
        .collect();
    if tracks.is_empty() {
        return;
    }
    home_shelf(
        ui,
        &palette,
        app.locale,
        false,
        "recent",
        &gettext(app.locale, "Recently played"),
        |ui| {
            for entry in &tracks {
                let track = &entry.track;
                let card_art = app.art_px(widgets::CARD_ART);
                let card = home_card(
                    ui,
                    app,
                    track.image(card_art),
                    &track.name,
                    &track.artist_names(),
                    widgets::CardCover::square(false),
                );
                if card.play {
                    app.actions.push(Action::PlayUris {
                        uris: vec![track.uri.clone()],
                        index: 0,
                    });
                }
                if card.clicked
                    && let Some(album) = &track.album
                    && !album.id.is_empty()
                {
                    app.actions
                        .push(Action::Open(Page::Album(album.id.clone())));
                }
                fastframe_ui::Menu::new()
                    .id(ui.make_persistent_id(("home-recently_played-menu", &track.uri)))
                    .show_context(&card.response, |ui| {
                        widgets::item_menu(
                            ui,
                            app,
                            &PlayableItem::Track(track.clone()),
                            None,
                            None,
                        );
                    });
            }
        },
    );
}

/// Why an episode is on the podcast shelf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EpisodeReason {
    /// Started and not finished, with this much left.
    Continue { left_ms: u32 },
    /// The show's newest episode, recently released and not yet started.
    New,
}

/// How many days after its release an unplayed episode still counts as new.
const NEW_EPISODE_DAYS: i64 = 30;
/// The podcast shelf's card limit, as for Recently played.
const PODCAST_CARDS: usize = 16;

/// The episodes on the podcast shelf: those to continue first, then each
/// show's newest unstarted episode from the last month, each group newest
/// first. `skip` leaves out shows that are audiobooks or no longer saved.
pub(crate) fn podcast_episodes(
    podcasts: &[(Show, Vec<Episode>)],
    skip: impl Fn(&Show) -> bool,
    today: jiff::civil::Date,
) -> Vec<(Show, Episode, EpisodeReason)> {
    let oldest_new = today
        .checked_sub(jiff::Span::new().days(NEW_EPISODE_DAYS))
        .unwrap_or(today);
    let released = |episode: &Episode| {
        episode
            .release_date
            .as_deref()
            .and_then(|date| date.get(..10))
            .and_then(|date| date.parse::<jiff::civil::Date>().ok())
    };
    let mut continuing = Vec::new();
    let mut new = Vec::new();
    for (show, episodes) in podcasts {
        if skip(show) {
            continue;
        }
        for episode in episodes {
            if let Some(resume) = &episode.resume_point
                && !resume.fully_played
                && resume.resume_position_ms > 0
            {
                let left_ms = episode
                    .duration_ms
                    .saturating_sub(resume.resume_position_ms);
                continuing.push((show, episode, EpisodeReason::Continue { left_ms }));
            }
        }
        // Spotify lists a show's episodes newest first.
        if let Some(newest) = episodes.first()
            && newest
                .resume_point
                .as_ref()
                .is_none_or(|resume| !resume.fully_played && resume.resume_position_ms == 0)
            && released(newest).is_some_and(|date| date >= oldest_new)
        {
            new.push((show, newest, EpisodeReason::New));
        }
    }
    for group in [&mut continuing, &mut new] {
        group.sort_by_key(|(_, episode, _)| std::cmp::Reverse(released(episode)));
    }
    let mut seen = std::collections::HashSet::new();
    continuing
        .into_iter()
        .chain(new)
        .filter(|(_, episode, _)| !episode.uri.is_empty() && seen.insert(&episode.uri))
        .take(PODCAST_CARDS)
        .map(|(show, episode, reason)| {
            let mut episode = episode.clone();
            // A show's episode list leaves out the show; menus need it.
            if episode.show.is_none() {
                episode.show = Some(show.clone());
            }
            (show.clone(), episode, reason)
        })
        .collect()
}

/// The episodes to go on with, then the new ones, each as a large card.
fn podcast_shelves(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let episodes = podcast_episodes(
        &app.home.podcasts,
        |show| !podcast_kept(app, show),
        jiff::ZonedDateTime::now().date(),
    );
    let (going, new): (Vec<_>, Vec<_>) = episodes
        .into_iter()
        .partition(|(_, _, reason)| *reason != EpisodeReason::New);
    for (id, title, episodes) in [
        (
            "podcasts-continue",
            gettext(app.locale, "Continue listening"),
            going,
        ),
        ("podcasts-new", gettext(app.locale, "Episodes for you"), new),
    ] {
        if episodes.is_empty() {
            continue;
        }
        home_shelf(ui, &palette, app.locale, false, id, &title, |ui| {
            ui.add_space(widgets::CARD_PAD);
            ui.spacing_mut().item_spacing.x = 14.0;
            for (show, episode, reason) in &episodes {
                episode_card(app, ui, show, episode, *reason);
            }
        });
    }
}

/// Whether Home shows this saved show: a podcast still in the Library.
fn podcast_kept(app: &App, show: &Show) -> bool {
    !app.audiobook_shows.contains(&show.uri) && app.is_saved(&show.uri) != Some(false)
}

/// The saved podcasts themselves.
fn podcast_shows(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let shows: Vec<Show> = app
        .home
        .podcasts
        .iter()
        .map(|(show, _)| show)
        .filter(|show| podcast_kept(app, show))
        .cloned()
        .collect();
    if shows.is_empty() {
        if app.home.filter == HomeFilter::Podcasts {
            ui.add_space(24.0);
            theme::text(
                ui,
                gettext(app.locale, "No podcasts yet"),
                theme::bold(widgets::SHELF_TITLE),
                palette.text,
            );
            theme::subtle(
                ui,
                &palette,
                &gettext(app.locale, "Followed podcasts appear here."),
            );
        }
        return;
    }
    let title = gettext(app.locale, "Your podcasts");
    home_shelf(ui, &palette, app.locale, false, "podcasts", &title, |ui| {
        for show in &shows {
            let card_art = app.art_px(widgets::CARD_ART);
            let card = home_card(
                ui,
                app,
                pick_image(&show.images, card_art),
                &show.name,
                &show.publisher,
                widgets::CardCover::default(),
            );
            if card.clicked {
                app.actions.push(Action::Open(Page::Show(show.id.clone())));
            }
            fastframe_ui::Menu::new()
                .id(ui.make_persistent_id(("home-shows-menu", &show.uri)))
                .show_context(&card.response, |ui| {
                    widgets::context_menu_items(ui, app, &show.uri, &show.name, None);
                });
        }
    });
}

/// One episode as a large card in its cover's colour: why it is here, its
/// title and how its description begins.
fn episode_card(
    app: &mut App,
    ui: &mut egui::Ui,
    show: &Show,
    episode: &Episode,
    reason: EpisodeReason,
) {
    const WIDTH: f32 = 272.0;
    const PAD: f32 = 16.0;
    const SIDE: f32 = WIDTH - 2.0 * PAD;
    let palette = app.palette;
    let locale = app.locale;
    // Only the podcast's paying subscribers can play it (#1361).
    let locked = app.is_subscriber_only(&episode.uri);
    let line = match reason {
        _ if locked => {
            // Translators: {show} is the podcast's name.
            gettext(locale, "Subscribers only • {show}").replace("{show}", &show.name)
        }
        EpisodeReason::Continue { left_ms } => {
            // Translators: {time} is the time left in an episode, such as 12 min; {show} is the podcast's name.
            gettext(locale, "{time} left • {show}")
                .replace("{time}", &crate::util::format_episode_ms(locale, left_ms))
                .replace("{show}", &show.name)
        }
        EpisodeReason::New => {
            // Translators: {show} is the podcast's name.
            gettext(locale, "New • {show}").replace("{show}", &show.name)
        }
    };
    let (rows, title_row, text_row) = ui.fonts_mut(|fonts| {
        (
            fonts.row_height(&theme::regular(12.5)),
            fonts.row_height(&theme::bold(17.0)),
            fonts.row_height(&theme::regular(13.0)),
        )
    });
    let height = PAD + SIDE + 14.0 + rows + 4.0 + 2.0 * title_row + 8.0 + 3.0 * text_row + PAD;
    let (rect, response) = ui.allocate_exact_size(vec2(WIDTH, height), Sense::click_and_drag());
    widgets::note_card_press(&response, false);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            ui.is_enabled(),
            format!("{}, {line}", episode.name),
        )
    });
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    let mut play = false;
    if ui.is_rect_visible(rect) {
        let hovered = ui.rect_contains_pointer(rect);
        let shown = crate::motion::hover(ui.ctx(), response.id, hovered);
        let art = app.art_px(SIDE);
        let image = pick_image(&episode.images, art)
            .or_else(|| pick_image(&show.images, art))
            .map(str::to_string);
        let tone = tone(app, image.as_deref());
        let mix = |share: f32| crate::motion::blend(palette.window, tone, share);
        ui.painter().add(widgets::rounded_gradient(
            rect,
            f32::from(theme::RADIUS),
            vec2(0.0, 1.0),
            mix(0.66 + 0.10 * shown),
            mix(0.26 + 0.08 * shown),
        ));
        let cover = Rect::from_min_size(rect.min + Vec2::splat(PAD), Vec2::splat(SIDE));
        widgets::paint_shadow(ui, &palette, cover, f32::from(theme::RADIUS));
        widgets::paint_cover(
            ui,
            &palette,
            image.as_deref(),
            cover,
            f32::from(theme::RADIUS),
            Icon::Mic,
            Some(app.backend.art()),
        );
        let faded = palette.text.gamma_multiply(0.8);
        let small = widgets::ellipsized(ui, &line, theme::regular(12.5), faded, SIDE, 1);
        let mut top = cover.bottom() + 14.0;
        paint_text(ui, &small, cover, top);
        top += rows + 4.0;
        let title =
            widgets::ellipsized(ui, &episode.name, theme::bold(17.0), palette.text, SIDE, 2);
        paint_text(ui, &title, cover, top);
        top += title.size().y + 8.0;
        let about = crate::util::strip_html(&episode.description);
        if !about.is_empty() {
            let about = widgets::ellipsized(ui, &about, theme::regular(13.0), faded, SIDE, 3);
            paint_text(ui, &about, cover, top);
        }
        if !locked && shown > 0.0 {
            let button = Rect::from_center_size(
                pos2(
                    cover.right() - 32.0,
                    cover.bottom() - 32.0 + 8.0 * (1.0 - shown),
                ),
                Vec2::splat(44.0),
            );
            let faint = |color: Color32| color.gamma_multiply(shown);
            play = theme::circle_button_in_cell(
                ui,
                response.id.with("play"),
                button,
                Icon::PlayFilled,
                44.0 * (0.9 + 0.1 * shown),
                faint(palette.accent),
                faint(palette.accent_hover),
                faint(palette.on_accent),
                &gettext(locale, "Play"),
            )
            .clicked();
        }
    }
    crate::autoscroll::row(ui, &response);
    theme::focus_ring(ui, &response);
    if play {
        app.actions.push(Action::PlayEpisode {
            uri: episode.uri.clone(),
            resume_ms: episode.resume_ms(),
        });
    } else if response.clicked() && !show.id.is_empty() {
        app.actions.push(Action::Open(Page::Show(show.id.clone())));
    }
    fastframe_ui::Menu::new()
        .id(ui.make_persistent_id(("home-podcasts-menu", &episode.uri)))
        .show_context(&response, |ui| {
            widgets::item_menu(ui, app, &PlayableItem::Episode(episode.clone()), None, None);
        });
}

fn top_artists(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let artists = match app.home.top_artists.clone() {
        Loadable::Loaded(artists) => artists,
        Loadable::Loading | Loadable::NotLoaded => {
            home_shelf(
                ui,
                &palette,
                app.locale,
                false,
                "top-artists",
                &gettext(app.locale, "Your top artists"),
                |ui| widgets::skeleton_cards(ui, &palette, app.locale, 7, true),
            );
            return;
        }
        Loadable::Failed(message) => {
            home_shelf(
                ui,
                &palette,
                app.locale,
                false,
                "top-artists",
                &gettext(app.locale, "Your top artists"),
                |ui| {
                    widgets::error_row(ui, app, &message, Some(Page::Home));
                },
            );
            return;
        }
    };
    if artists.is_empty() {
        return;
    }
    home_shelf(
        ui,
        &palette,
        app.locale,
        false,
        "top-artists",
        &gettext(app.locale, "Your top artists"),
        |ui| {
            for artist in &artists {
                let context_here =
                    app.current_context_uri().as_deref() == Some(artist.uri.as_str());
                let playing_here = context_here && app.believed_playing();
                let card_art = app.art_px(widgets::CARD_ART);
                let card = home_card(
                    ui,
                    app,
                    pick_image(&artist.images, card_art),
                    &artist.name,
                    &gettext(app.locale, "Artist"),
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
                    .id(ui.make_persistent_id(("home-top_artists-menu", &artist.uri)))
                    .show_context(&card.response, |ui| {
                        widgets::context_menu_items(ui, app, &artist.uri, &artist.name, None);
                    });
            }
        },
    );
}

/// Songs four to a column, in columns that scroll sideways as a shelf does.
fn song_grid(
    app: &mut App,
    ui: &mut egui::Ui,
    id: &str,
    tracks: &[crate::api::models::Track],
    limit: usize,
) {
    const ROWS: usize = 4;
    const GAP: f32 = 16.0;
    let palette = app.palette;
    let uris: Arc<[String]> = tracks
        .iter()
        .map(|track| track.uri.clone())
        .collect::<Vec<_>>()
        .into();
    let context = RowContext::Uris(Arc::clone(&uris));
    let thin = app.settings.tracklist_compact;
    let row_height = if thin {
        theme::THIN_ROW_HEIGHT
    } else {
        theme::ROW_HEIGHT
    };
    let room = ui.available_width();
    let width = (room * 0.42).max(360.0).min((room - 24.0).max(200.0));
    let tracks = &tracks[..tracks.len().min(limit)];
    let columns = tracks.len().div_ceil(ROWS);
    widgets::shelf_cards(ui, &palette, app.locale, id, |ui| {
        ui.add_space(widgets::CARD_PAD);
        let size = vec2(
            columns as f32 * (width + GAP) - GAP,
            tracks.len().min(ROWS) as f32 * row_height,
        );
        let (grid, _) = ui.allocate_exact_size(size, Sense::hover());
        for (column, songs) in tracks.chunks(ROWS).enumerate() {
            let left = grid.left() + column as f32 * (width + GAP);
            let mut list = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt((id, column))
                    .max_rect(Rect::from_min_max(
                        pos2(left, grid.top()),
                        pos2(left + width, grid.bottom()),
                    ))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            list.spacing_mut().item_spacing.y = 0.0;
            for (row, track) in songs.iter().enumerate() {
                let item = PlayableItem::Track(track.clone());
                widgets::track_row(
                    &mut list,
                    app,
                    TrackRow {
                        index: column * ROWS + row,
                        number: None,
                        item: &item,
                        context: &context,
                        show_cover: !thin,
                        show_album: false,
                        added_at: None,
                        added_by: None,
                        added_by_id: None,
                        show_added_by: false,
                        show_plays: false,
                        show_released: false,
                        show_duration: true,
                        compact: false,
                        thin,
                        shift: 0.0,
                        picked: false,
                        picked_songs: &[],
                        picked_positions: &[],
                        position: None,
                        show_saved_heart: false,
                    },
                );
            }
        }
    });
}

fn top_tracks(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let title = gettext(app.locale, "Your top songs");
    let more = gettext(app.locale, "Show more top songs");

    ui.add_space(widgets::SHELF_GAP);
    if theme::link(ui, &*title, theme::bold(widgets::SHELF_TITLE), palette.text).clicked() {
        app.actions.push(Action::Open(Page::TopSongs));
    }
    ui.add_space(4.0);

    let labels: Vec<_> = TopPeriod::ALL
        .iter()
        .map(|p| (*p, p.label(app.locale)))
        .collect();
    let options: Vec<(TopPeriod, &str)> = labels
        .iter()
        .map(|(period, label)| (*period, label.as_ref()))
        .collect();
    if let Some(period) = widgets::chips(ui, &palette, &options, app.home.top_period) {
        app.actions.push(Action::SetTopPeriod(period));
    }
    ui.add_space(4.0);

    let tracks = match app.home.top_tracks.clone() {
        Loadable::Loaded(tracks) => tracks,
        Loadable::Loading | Loadable::NotLoaded => {
            widgets::loading_row(ui, &palette, app.locale);
            ui.add_space(12.0);
            return;
        }
        Loadable::Failed(message) => {
            widgets::error_row(ui, app, &message, Some(Page::TopSongs));
            ui.add_space(12.0);
            return;
        }
    };
    if tracks.is_empty() {
        return;
    }
    song_grid(app, ui, "top-songs", &tracks, 20);
    if tracks.len() > 10
        && theme::link(ui, &*more, theme::semibold(13.0), palette.secondary).clicked()
    {
        app.actions.push(Action::Open(Page::TopSongs));
    }
}

fn recommendations(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let tracks = app.home.recommendations.clone();
    if matches!(&tracks, Loadable::Loaded(tracks) if tracks.is_empty()) {
        return;
    }
    ui.add_space(widgets::SHELF_GAP);
    theme::text(
        ui,
        gettext(app.locale, "Recommended for you"),
        theme::bold(widgets::SHELF_TITLE),
        palette.text,
    );
    match tracks {
        Loadable::Loaded(tracks) => song_grid(app, ui, "recommended", &tracks, 20),
        Loadable::Loading | Loadable::NotLoaded => {
            widgets::skeleton_rows(ui, &palette, app.locale, 4);
        }
        Loadable::Failed(message) => {
            widgets::error_row(ui, app, &message, Some(Page::Home));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::ResumePoint;

    fn show(id: &str) -> Show {
        Show {
            id: id.into(),
            uri: format!("spotify:show:{id}"),
            name: id.to_uppercase(),
            ..Show::default()
        }
    }

    fn episode(id: &str, date: &str, played: Option<u32>, finished: bool) -> Episode {
        Episode {
            id: id.into(),
            uri: format!("spotify:episode:{id}"),
            duration_ms: 3_600_000,
            release_date: Some(date.into()),
            resume_point: Some(ResumePoint {
                fully_played: finished,
                resume_position_ms: played.unwrap_or(0),
            }),
            ..Episode::default()
        }
    }

    fn ids(shelf: &[(Show, Episode, EpisodeReason)]) -> Vec<&str> {
        shelf
            .iter()
            .map(|(_, episode, _)| episode.id.as_str())
            .collect()
    }

    /// A tile's cover is 60 points. Spotify's 64 pixel rendition would be
    /// blurry even at 100%, so the tile takes the 300 pixel one and scales
    /// it down; at 300% the 300 pixel one still has a quarter more pixels
    /// than the tile shows.
    #[cfg(feature = "demo")]
    #[test]
    fn quick_access_tiles_ask_for_art_the_display_can_show() {
        let root = std::env::temp_dir().join(format!("spotifast-tiles-{}", std::process::id()));
        let mut app = App::new(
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
        crate::demo::populate(&mut app);
        // Only the Library's playlists, so the second tile is the first one.
        app.home.recently_played = Loadable::Loaded(Vec::new());
        let first = app.library.playlists.get().unwrap()[0].images.clone();
        let width = |url: Option<&str>| {
            first
                .iter()
                .find(|image| Some(image.url.as_str()) == url)
                .and_then(|image| image.width)
        };
        app.pixels_per_point = 1.0;
        assert_eq!(
            width(quick_access_tiles(&app)[1].image.as_deref()),
            Some(300)
        );
        app.pixels_per_point = 3.0;
        assert_eq!(
            width(quick_access_tiles(&app)[1].image.as_deref()),
            Some(300)
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Home's tiles follow what was played, newest first: the playlist,
    /// album or Liked Songs a song came from, or the song itself, each once.
    /// The Library's playlists fill what history leaves, and stand in until
    /// it arrives (#942).
    #[cfg(feature = "demo")]
    #[test]
    fn quick_access_tiles_follow_what_was_played() {
        let root =
            std::env::temp_dir().join(format!("spotifast-recent-tiles-{}", std::process::id()));
        let mut app = App::new(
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
        crate::demo::populate(&mut app);
        let history = app.home.recently_played.get().unwrap().clone();
        let tiles = quick_access_tiles(&app);
        assert_eq!(tiles.len(), TILES);
        assert_eq!(
            tiles[0].page,
            Page::Playlist("pl1".into()),
            "played from it"
        );
        let song = &history[2].track;
        assert_eq!(
            tiles[1].uri.as_deref(),
            Some(song.uri.as_str()),
            "played on its own"
        );
        assert!(tiles[1].song.is_some());
        let pages: Vec<_> = tiles.iter().map(|tile| tile.page.clone()).collect();
        assert_eq!(
            pages
                .iter()
                .filter(|page| **page == Page::LikedSongs)
                .count(),
            1
        );
        let unique: std::collections::HashSet<_> = pages.iter().collect();
        assert_eq!(unique.len(), pages.len(), "each once");

        app.home.recently_played = Loadable::Loading;
        let tiles = quick_access_tiles(&app);
        assert_eq!(
            tiles[0].page,
            Page::LikedSongs,
            "the Library until history arrives"
        );
        let first = app.library.playlists.get().unwrap()[0].id.clone();
        assert_eq!(tiles[1].page, Page::Playlist(first));
        assert_eq!(tiles.len(), TILES);
        app.backend.shutdown();
        let _ = std::fs::remove_dir_all(root);
    }

    /// A song started from its tile is the one playing until another song
    /// plays, even while Spotify still names it as the context.
    #[cfg(feature = "demo")]
    #[test]
    fn a_songs_tile_stops_playing_once_recommendations_follow_it() {
        let root =
            std::env::temp_dir().join(format!("spotifast-song-tile-{}", std::process::id()));
        let mut app = App::new(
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
        crate::demo::populate(&mut app);
        let playing = app.current_track_uri().expect("a song plays");
        let started = "spotify:track:started";
        app.remote.as_mut().expect("a snapshot").state.context =
            Some(crate::api::models::Context {
                uri: started.into(),
                ..Default::default()
            });
        assert_eq!(app.playing_context_uri().as_deref(), Some(started));
        assert!(!tile_plays(&app, started, true), "another song plays");
        assert!(tile_plays(&app, &playing, true), "the song playing");
        app.backend.shutdown();
        let _ = std::fs::remove_dir_all(root);
    }

    fn listened(album: &str, kind: &str) -> Track {
        Track {
            uri: format!("spotify:track:{album}-song"),
            name: format!("{album} song"),
            album: Some(Album {
                id: album.into(),
                name: album.into(),
                album_type: Some(kind.into()),
                images: vec![crate::api::models::Image {
                    url: format!("https://i.scdn.co/image/{album}"),
                    ..Default::default()
                }],
                ..Album::default()
            }),
            ..Track::default()
        }
    }

    #[test]
    fn albums_you_love_are_the_ones_played_most() {
        let half_year = ["half", "both", "Merry Christmas"].map(|name| listened(name, "album"));
        let month = [listened("both", "album"), listened("one-song", "single")];
        let recent = [PlayHistory {
            track: listened("lately", "album"),
            played_at: None,
            context: None,
        }];
        let names = |december| {
            loved_albums(&half_year, &month, &recent, december)
                .into_iter()
                .map(|album| album.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(false), ["both", "half", "lately"]);
        assert_eq!(names(true), ["both", "half", "Merry Christmas", "lately"]);
    }

    #[test]
    fn stations_mix_songs_with_artists_home_does_not_list_yet() {
        let artist = |name: &str| crate::api::models::ArtistRef {
            id: Some(name.into()),
            name: name.into(),
            uri: Some(format!("spotify:artist:{name}")),
        };
        let song = |name: &str, artists: &[&str]| Track {
            uri: format!("spotify:track:{name}"),
            name: name.into(),
            artists: artists.iter().map(|name| artist(name)).collect(),
            ..Track::default()
        };
        let songs = [
            song("one", &["known", "guest"]),
            song("two", &["known"]),
            song("three", &["other"]),
        ];
        let shown = [Artist {
            uri: "spotify:artist:known".into(),
            ..Artist::default()
        }];
        let picks: Vec<_> = station_picks(songs.iter(), &shown)
            .into_iter()
            .map(|station| station.name)
            .collect();
        assert_eq!(picks, ["one", "guest", "three", "other"]);
    }

    /// The row at the top of Home has no empty end, and its large card keeps
    /// its size.
    #[test]
    fn another_large_release_fills_what_the_small_ones_leave() {
        let gap = 32.0;
        let small = widgets::CARD_WIDTH + widgets::CARD_GAP / 2.0;
        for width in [820.0_f32, 1000.0, 1300.0, 1700.0, 2400.0] {
            let large = ((width - gap) / 2.5).max(330.0);
            for count in 2..=8 {
                let featured = large_releases(count, width, large, gap);
                let used = featured as f32 * (large + gap) - gap;
                assert!((1..=count).contains(&featured) && used <= width);
                if featured == count {
                    continue;
                }
                let column = width - used - gap;
                assert!(column >= widgets::CARD_WIDTH, "{count} at {width}");
                // One large card was enough only when the others fill it.
                if featured == 1 && count >= 3 && width >= 1000.0 {
                    let empty = column - (count - 1) as f32 * small;
                    assert!(empty < small, "{count} at {width}: {empty}");
                }
            }
        }
        let large = (1300.0 - gap) / 2.5;
        assert_eq!(large_releases(8, 1300.0, large, gap), 1);
        assert_eq!(large_releases(2, 1300.0, large, gap), 2);
        assert_eq!(large_releases(3, 1300.0, large, gap), 2);
    }

    #[test]
    fn a_hovered_cover_keeps_the_page_a_moment_after_the_pointer_leaves() {
        let ctx = egui::Context::default();
        let hue = HomeHue::Cover("cover".into());
        let at = |time: f64, over: bool| {
            let mut shown = None;
            let input = egui::RawInput {
                time: Some(time),
                ..egui::RawInput::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                shown = hovered_hue(ui.ctx());
                if over {
                    hover_hue(ui, hue.clone());
                }
            });
            output.textures_delta.clear();
            shown
        };
        assert_eq!(at(1.0, true), None);
        // The pointer rests without a frame for a while, then leaves.
        assert_eq!(at(9.0, false), Some(hue.clone()));
        assert_eq!(at(9.1, false), Some(hue.clone()));
        assert_eq!(at(9.3, false), None);
    }

    fn today() -> jiff::civil::Date {
        "2026-09-23".parse().unwrap()
    }

    #[test]
    fn episodes_to_continue_come_before_new_ones() {
        let podcasts = vec![
            (
                show("a"),
                vec![
                    episode("a-new", "2026-09-20", None, false),
                    episode("a-started", "2026-09-01", Some(600_000), false),
                    episode("a-done", "2026-08-25", Some(0), true),
                ],
            ),
            (
                show("b"),
                vec![
                    episode("b-started", "2026-09-10", Some(60_000), false),
                    episode("b-old", "2026-09-03", None, false),
                ],
            ),
            (show("c"), vec![episode("c-new", "2026-09-22", None, false)]),
        ];
        let shelf = podcast_episodes(&podcasts, |_| false, today());
        assert_eq!(ids(&shelf), ["b-started", "a-started", "c-new", "a-new"]);
        assert_eq!(shelf[1].2, EpisodeReason::Continue { left_ms: 3_000_000 });
        assert_eq!(shelf[2].2, EpisodeReason::New);
        assert_eq!(
            shelf[0].1.show.as_ref().map(|show| show.id.as_str()),
            Some("b"),
            "the episode menu can go to its podcast"
        );
    }

    #[test]
    fn only_a_recent_unstarted_newest_episode_is_new() {
        let podcasts = vec![
            (show("old"), vec![episode("old", "2026-07-01", None, false)]),
            (
                show("finished"),
                vec![episode("finished", "2026-09-20", Some(0), true)],
            ),
            (
                show("undated"),
                vec![episode("undated", "2026", None, false)],
            ),
            (
                show("second"),
                vec![
                    episode("second-done", "2026-09-21", Some(0), true),
                    episode("second-new", "2026-09-20", None, false),
                ],
            ),
        ];
        assert!(podcast_episodes(&podcasts, |_| false, today()).is_empty());
    }

    #[test]
    fn skipped_shows_leave_the_shelf_and_it_stays_bounded() {
        let podcasts: Vec<_> = (0..20)
            .map(|index| {
                let id = format!("s{index}");
                let started = episode(&format!("{id}-e"), "2026-09-01", Some(1), false);
                (show(&id), vec![started])
            })
            .collect();
        let shelf = podcast_episodes(&podcasts, |show| show.id == "s0", today());
        assert_eq!(shelf.len(), PODCAST_CARDS);
        assert!(!ids(&shelf).contains(&"s0-e"));
    }
}
