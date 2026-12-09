//! Spotify's DJ as it shows here: its context, which chooses its own songs,
//! and the lines it speaks between them.
//!
//! The DJ plays from its own playlist, and while it runs a device may
//! report the session it resolved instead, a `hm://lexicon-session-provider/`
//! URL. Either way the songs it lines up are its own to choose, so Next up
//! lists none of them, as Spotify's apps do (see `docs/_reference/queue.md`).
//!
//! A device that plays the DJ's spoken lines as items of their own, such as
//! Soloist, names each one `spotify:media:` and the ID of the song it
//! introduces. The player bar shows such an item as the DJ speaking, never as
//! a song.
//!
//! Soloist loads the DJ's playlist as the empty shell it is, so a start on
//! Soloist is sent the session itself (`play_on_soloist`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use librespot_core::session::Session;
use serde_json::{Value, json};

/// The DJ's own playlist, which starts it.
const CONTEXT_URI: &str = "spotify:playlist:37i9dQZF1EYkqdzj48dyYq";

/// The session a running DJ reports as its context.
const SESSION_URL: &str = "hm://lexicon-session-provider/";

/// Where the metadata of the DJ's playlist names its session.
const SESSION_KEY: &str = "lexicon_context_url";

/// How long Soloist may take to tell it plays the DJ after a play sent to it.
const DIRECT_WAIT: Duration = Duration::from_secs(8);
/// How often what Soloist tells is looked at meanwhile.
const DIRECT_POLL: Duration = Duration::from_millis(250);
/// The plays tried in turn, each handing Soloist more of the session.
const DIRECT_PLAYS: u8 = 3;

/// A spoken line, named after the song it introduces.
const LINE_PREFIX: &str = "spotify:media:";

/// The title the player bar shows while the DJ speaks. "DJ" is Spotify's
/// name for the feature, so it is not translated.
pub(crate) const TITLE: &str = "DJ";

/// Whether a context URI, or the URL of a running session, is the DJ.
pub(crate) fn is_dj_context(uri_or_url: &str) -> bool {
    uri_or_url == CONTEXT_URI || uri_or_url.starts_with(SESSION_URL)
}

/// Whether a playing item is one of the DJ's spoken lines.
pub(crate) fn is_dj_line(uri: &str) -> bool {
    uri.starts_with(LINE_PREFIX)
}

/// The line the DJ speaks around a song, named as Soloist and the Connect
/// cluster name it: `spotify:media:` and the song's ID. The built-in player
/// speaks a line inside the song itself, so only the song is reported.
pub(crate) fn line_for(song_uri: &str) -> String {
    let id = song_uri.rsplit(':').next().unwrap_or_default();
    format!("{LINE_PREFIX}{id}")
}

/// Starts the DJ on Soloist with a play sent straight to it over the
/// streaming session, where the Web API can name only the empty playlist.
/// Three plays are tried in turn, each waiting for Soloist to tell it plays
/// the DJ: the session's address alone, then with the next set as a page to
/// load, then with that set's songs in the play. Returns whether Soloist
/// took one. Setting `cancelled` sends no further play.
pub(crate) async fn play_on_soloist(
    engine: &crate::player::Engine,
    device: &str,
    cancelled: &AtomicBool,
) -> bool {
    let session = engine.session();
    // The playlist is an empty shell whose metadata names the session.
    let shell = match session.spclient().get_context(CONTEXT_URI).await {
        Ok(shell) => shell,
        Err(error) => {
            log::warn!("DJ direct play: its playlist could not be read: {error}");
            return false;
        }
    };
    let Some(address) = shell.metadata.get(SESSION_KEY).cloned() else {
        log::warn!("DJ direct play: its playlist names no session");
        return false;
    };
    let metadata = json!(shell.metadata);
    for play in 1..=DIRECT_PLAYS {
        if cancelled.load(Ordering::Relaxed) {
            log::info!("DJ direct play: left for a newer play");
            return false;
        }
        let (context, told) = match direct_context(session, play, &address, &metadata).await {
            Ok(context) => context,
            Err(error) => {
                log::warn!("DJ direct play {play}: nothing to send: {error}");
                continue;
            }
        };
        log::info!("DJ direct play {play} to Soloist: {told}");
        let sent = Instant::now();
        let body = crate::sonos::context_play(context);
        if let Err(error) = crate::sonos::command(session, device, &body).await {
            log::warn!("DJ direct play {play}: not accepted: {error}");
            continue;
        }
        if soloist_plays(engine, device, sent, cancelled).await {
            log::info!(
                "DJ direct play {play}: Soloist plays DJ after {} ms",
                sent.elapsed().as_millis()
            );
            return true;
        }
        log::warn!(
            "DJ direct play {play}: Soloist does not play DJ after {} ms",
            sent.elapsed().as_millis()
        );
    }
    false
}

/// The context of direct play `play`, and what it holds in words for the log.
async fn direct_context(
    session: &Session,
    play: u8,
    address: &str,
    metadata: &Value,
) -> Result<(Value, String), String> {
    let mut context = json!({ "uri": CONTEXT_URI, "url": address, "metadata": metadata });
    if play == 1 {
        return Ok((context, format!("url {address}, no pages")));
    }
    // The session holds every set since it began; the address after the
    // last one asks for a new set.
    let running = session
        .spclient()
        .get_context_url(address)
        .await
        .map_err(|error| format!("the session could not be read: {error}"))?;
    let next_set = running
        .pages
        .last()
        .and_then(|page| page.next_page_url.clone())
        .ok_or("the session names no next set")?;
    if play == 2 {
        context["pages"] = json!([{ "page_url": next_set }]);
        return Ok((context, format!("url {address}, page_url {next_set}")));
    }
    let page = session
        .spclient()
        .get_context_page(&next_set)
        .await
        .map_err(|error| format!("the next set could not be read: {error}"))?;
    let tracks: Vec<Value> = page
        .tracks
        .iter()
        .map(|track| {
            json!({
                "uri": track.uri.as_deref().unwrap_or_default(),
                "uid": track.uid.as_deref().unwrap_or_default(),
                "metadata": track.metadata,
            })
        })
        .collect();
    if tracks.is_empty() {
        return Err("the next set is empty".into());
    }
    let told = format!(
        "url {address}, {} items in the play, next_page_url {}",
        tracks.len(),
        page.next_page_url.as_deref().unwrap_or("none")
    );
    let mut set = json!({ "tracks": tracks, "metadata": page.metadata });
    if let Some(next) = &page.next_page_url {
        set["next_page_url"] = json!(next);
    }
    context["pages"] = json!([set]);
    Ok((context, told))
}

/// Waits for Soloist to tell, after `sent`, that it plays the DJ.
async fn soloist_plays(
    engine: &crate::player::Engine,
    device: &str,
    sent: Instant,
    cancelled: &AtomicBool,
) -> bool {
    while sent.elapsed() < DIRECT_WAIT {
        if cancelled.load(Ordering::Relaxed) {
            return false;
        }
        if engine.plays_dj(device, sent) {
            return true;
        }
        tokio::time::sleep(DIRECT_POLL).await;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dj_is_its_playlist_or_its_running_session() {
        assert!(is_dj_context("spotify:playlist:37i9dQZF1EYkqdzj48dyYq"));
        assert!(is_dj_context("hm://lexicon-session-provider/session/abc"));
        assert!(!is_dj_context("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"));
        assert!(!is_dj_context("spotify:album:37i9dQZF1EYkqdzj48dyYq"));
        assert!(!is_dj_context(""));
    }

    #[test]
    fn a_spoken_line_is_a_media_item() {
        assert!(is_dj_line("spotify:media:4uLU6hMCjMI75M1A2tKUQC"));
        assert!(!is_dj_line("spotify:track:4uLU6hMCjMI75M1A2tKUQC"));
        assert!(!is_dj_line("spotify:episode:4uLU6hMCjMI75M1A2tKUQC"));
        let line = line_for("spotify:track:4uLU6hMCjMI75M1A2tKUQC");
        assert_eq!(line, "spotify:media:4uLU6hMCjMI75M1A2tKUQC");
        assert!(is_dj_line(&line));
    }
}
