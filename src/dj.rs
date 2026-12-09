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

/// The DJ's own playlist, which starts it.
const CONTEXT_URI: &str = "spotify:playlist:37i9dQZF1EYkqdzj48dyYq";

/// The session a running DJ reports as its context.
const SESSION_URL: &str = "hm://lexicon-session-provider/";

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
