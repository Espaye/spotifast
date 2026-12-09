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
//!
//! The DJ plays its songs in sets, each opened by a spoken line. The DJ
//! button of Spotify's apps leaves the set playing for the next one, and so
//! does the one here (`jump`). A device playing the DJ lists, among its next
//! tracks, the line that leads into the next set and that set's first song.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use librespot_core::session::Session;
use librespot_protocol::player::{PlayerState, ProvidedTrack};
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

/// A song, as a device names it.
const SONG_PREFIX: &str = "spotify:track:";

/// The signal the DJ button of Spotify's apps sends.
const JUMP_SIGNAL: &str = "jump";
/// What provides the line that leads into another set.
const JUMP_PROVIDER: &str = "narration/jump";
/// What provides the line that opens a start.
const WELCOME_PROVIDER: &str = "narration/welcome";
/// The metadata that marks the first song of a set.
const SET_START: &str = "dj.jump_target";
/// How long a device may take to show a jump before the next way is tried.
const JUMP_WAIT: Duration = Duration::from_secs(5);
/// How long before the end of the line that opens a start a jump is sent,
/// for the device to make it as that line ends.
const JUMP_LEAD: Duration = Duration::from_millis(400);
/// The longest a jump waits for that line to end.
const WELCOME_WAIT: Duration = Duration::from_secs(3);
/// How long a start may take to list the song it opens with.
const OPENING_WAIT: Duration = Duration::from_secs(2);

/// The title the player bar shows while the DJ speaks. "DJ" is Spotify's
/// name for the feature, so it is not translated.
pub(crate) const TITLE: &str = "DJ";

/// Whether a context URI, or the URL of a running session, is the DJ.
pub(crate) fn is_dj_context(uri_or_url: &str) -> bool {
    uri_or_url == CONTEXT_URI || uri_or_url.starts_with(SESSION_URL)
}

/// Whether `page` is the page of the DJ's playlist. The DJ shows as a
/// playlist, as in Spotify's apps, but has no page to open: a click on it
/// starts it, or pauses and resumes it.
pub(crate) fn is_dj_page(page: &crate::model::Page) -> bool {
    matches!(page, crate::model::Page::Playlist(id)
        if CONTEXT_URI.strip_prefix("spotify:playlist:") == Some(id.as_str()))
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

/// What a device playing the DJ tells of a jump to its next set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Jump {
    /// The item it plays, as its uid names it.
    from: String,
    /// Whether it offers the jump signal, which it does during a song.
    signal: bool,
    /// The line that leads into the next set, as a row of its next tracks:
    /// its URI and its uid.
    line: Option<(String, String)>,
    /// That set's first song, likewise.
    song: Option<(String, String)>,
}

impl Jump {
    /// Reads `state`, or `None` when the DJ is not what it plays.
    pub(crate) fn of(state: &PlayerState) -> Option<Self> {
        if !is_dj_context(&state.context_uri) && !is_dj_context(&state.context_url) {
            return None;
        }
        let next = &state.next_tracks;
        let song_of = |line: &str| {
            line.strip_prefix(LINE_PREFIX)
                .map(|id| format!("{SONG_PREFIX}{id}"))
        };
        // The set a line opens is the one playing, not the next: the song
        // the line is named after, or the first song after a welcome.
        let opened = if state.track.provider == WELCOME_PROVIDER {
            next.iter()
                .find(|track| track.uri.starts_with(SONG_PREFIX))
                .map(|track| track.uri.clone())
        } else {
            song_of(&state.track.uri)
        };
        let starts_set = |track: &ProvidedTrack| {
            track.uri.starts_with(SONG_PREFIX)
                && track.metadata.contains_key(SET_START)
                && opened.as_deref() != Some(track.uri.as_str())
        };
        let song = next.iter().position(starts_set).or_else(|| {
            // No song is marked: the one the first line into another set
            // is named after.
            let line = next
                .iter()
                .position(|track| track.provider == JUMP_PROVIDER)?;
            let song = song_of(&next[line].uri)?;
            let after = next[line + 1..]
                .iter()
                .position(|track| track.uri == song)?;
            Some(line + 1 + after)
        });
        // The line that leads into that song is named after it: the one
        // for a jump where there is one, else the one that introduces it.
        let line = song.and_then(|at| {
            let id = next[at].uri.strip_prefix(SONG_PREFIX)?;
            let named = format!("{LINE_PREFIX}{id}");
            let lines = || next[..at].iter().filter(|track| track.uri == named);
            lines()
                .find(|track| track.provider == JUMP_PROVIDER)
                .or_else(|| lines().last())
        });
        let row = |track: &ProvidedTrack| (track.uri.clone(), track.uid.clone());
        Some(Self {
            from: state.track.uid.clone(),
            signal: state.signals.iter().any(|signal| signal == JUMP_SIGNAL),
            line: line.map(row),
            song: song.map(|at| row(&next[at])),
        })
    }

    /// The commands that ask the device for the jump, in the order to try
    /// them, each with its name for the log: the signal Spotify's apps
    /// send, then a skip to the line into the next set, then a skip to
    /// that set's first song.
    fn commands(&self) -> Vec<(&'static str, Value)> {
        let mut commands = Vec::new();
        if self.signal {
            commands.push((
                "the jump signal",
                json!({ "command": { "endpoint": "signal", "signal_id": JUMP_SIGNAL } }),
            ));
        }
        if let Some((uri, uid)) = &self.line {
            commands.push((
                "a skip to the line into the next set",
                crate::sonos::skip_to_body(uri, Some(uid.as_str())),
            ));
        }
        if let Some((uri, uid)) = &self.song {
            commands.push((
                "a skip to the next set's first song",
                crate::sonos::skip_to_body(uri, Some(uid.as_str())),
            ));
        }
        commands
    }

    /// Whether `state` shows the jump made: the device plays another item,
    /// and it is a line into another set or a set's first song.
    pub(crate) fn landed(&self, state: &PlayerState) -> bool {
        let track = &state.track;
        let named = |row: &Option<(String, String)>| {
            row.as_ref().is_some_and(|(uri, _)| *uri == track.uri)
        };
        track.uid != self.from
            && (track.provider == JUMP_PROVIDER
                || track.metadata.contains_key(SET_START)
                || named(&self.line)
                || named(&self.song))
    }
}

/// Makes the DJ playing on `device`, another device than this computer's
/// own player, leave its set for the next one, as the DJ button of
/// Spotify's apps does. The ways are tried in turn, each waiting for the
/// device to show the jump. Returns whether one was made.
pub(crate) async fn jump(engine: &crate::player::Engine, device: &str) -> bool {
    let session = engine.session();
    let mut tried = 0;
    loop {
        // Read again for each try: the device may have moved on meanwhile.
        let Some(jump) = engine.dj_jump(device) else {
            log::warn!("DJ jump: the device does not tell that it plays DJ");
            return false;
        };
        let Some((name, body)) = jump.commands().into_iter().nth(tried) else {
            log::warn!("DJ jump: no way left to try after {tried}: {jump:?}");
            return false;
        };
        tried += 1;
        log::info!("DJ jump by {name}: {jump:?}");
        let sent = Instant::now();
        if let Err(error) = crate::sonos::command(session, device, &body).await {
            log::warn!("DJ jump by {name}: not accepted: {error}");
            continue;
        }
        while sent.elapsed() < JUMP_WAIT {
            if engine.dj_jumped(device, &jump, sent) {
                log::info!(
                    "DJ jump by {name}: made after {} ms",
                    sent.elapsed().as_millis()
                );
                return true;
            }
            tokio::time::sleep(DIRECT_POLL).await;
        }
        log::warn!(
            "DJ jump by {name}: the device shows no jump after {} ms",
            sent.elapsed().as_millis()
        );
    }
}

/// Where this computer's own player, playing the DJ, skips to for a jump:
/// the first song of the next set in `state`, and how many rows down it is.
pub(crate) fn next_set(state: &PlayerState) -> Option<(String, usize)> {
    state
        .next_tracks
        .iter()
        .enumerate()
        .find(|(_, track)| track.uri.starts_with(SONG_PREFIX) && track.metadata.contains_key(SET_START))
        .map(|(index, track)| (track.uri.clone(), index + 1))
}

/// The song a start opens with, as `state` lists it, and how long the line
/// that opens the start has left to play. `age` is how long ago the device
/// told `state`. `None` until the device lists a song.
pub(crate) fn opening(state: &PlayerState, age: Duration) -> Option<(String, Duration)> {
    let track = &state.track;
    if track.uri.starts_with(SONG_PREFIX) {
        return Some((track.uri.clone(), Duration::ZERO));
    }
    let song = state
        .next_tracks
        .iter()
        .find(|next| next.uri.starts_with(SONG_PREFIX))?;
    let left = if track.provider == WELCOME_PROVIDER {
        let left = state.duration - state.position_as_of_timestamp;
        Duration::from_millis(u64::try_from(left).unwrap_or(0)).saturating_sub(age)
    } else {
        Duration::ZERO
    };
    Some((song.uri.clone(), left))
}

/// Jumps to the next set where the start just made on `device` opens with
/// `heard`, the song the DJ was left on: it would be introduced a second
/// time. The jump waits for the line that opens the start to end. A
/// device that has left the DJ meanwhile is sent nothing.
pub(crate) async fn skip_heard(engine: &crate::player::Engine, device: &str, heard: &str) {
    let asked = Instant::now();
    let (song, left) = loop {
        if let Some(opening) = engine.dj_opening(device) {
            break opening;
        }
        if asked.elapsed() > OPENING_WAIT {
            log::info!("DJ start: Soloist lists no song to open with");
            return;
        }
        tokio::time::sleep(DIRECT_POLL).await;
    };
    if song != heard {
        log::info!("DJ start: opens with another song than the one DJ was left on");
        return;
    }
    let wait = left.saturating_sub(JUMP_LEAD).min(WELCOME_WAIT);
    log::info!(
        "DJ start: opens with the song DJ was left on; jumping to the next set in {} ms",
        wait.as_millis()
    );
    tokio::time::sleep(wait).await;
    if !jump(engine, device).await {
        log::warn!("DJ start: no jump made; the song is introduced again");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(uri: &str, uid: &str, provider: &str) -> ProvidedTrack {
        ProvidedTrack {
            uri: uri.into(),
            uid: uid.into(),
            provider: provider.into(),
            ..Default::default()
        }
    }

    fn set_start(uri: &str, uid: &str) -> ProvidedTrack {
        let mut track = row(uri, uid, "context");
        track.metadata.insert(SET_START.into(), "true".into());
        track
    }

    /// The DJ on a song of a set, as Soloist tells it: two more songs, the
    /// line into the next set, and that set.
    fn playing() -> PlayerState {
        let mut state = PlayerState {
            context_uri: CONTEXT_URI.into(),
            signals: vec![JUMP_SIGNAL.into(), "interact".into()],
            next_tracks: vec![
                row("spotify:track:b", "ub", "context"),
                row("spotify:track:c", "uc", "context"),
                row("spotify:media:d", "ld", JUMP_PROVIDER),
                set_start("spotify:track:d", "ud"),
                row("spotify:track:e", "ue", "context"),
            ],
            ..Default::default()
        };
        state.track = protobuf::MessageField::some(set_start("spotify:track:a", "ua"));
        state
    }

    #[test]
    fn a_jump_asks_by_signal_then_by_the_rows_of_the_next_set() {
        // #given the DJ on a song
        let jump = Jump::of(&playing()).expect("the DJ plays");

        // #then the signal is tried first, then the line, then the song
        let commands = jump.commands();
        let names: Vec<&str> = commands.iter().map(|(name, _)| *name).collect();
        assert_eq!(names.len(), 3, "{names:?}");
        assert_eq!(commands[0].1["command"]["endpoint"], "signal");
        assert_eq!(commands[0].1["command"]["signal_id"], "jump");
        assert_eq!(commands[1].1["command"]["endpoint"], "skip_next");
        assert_eq!(commands[1].1["command"]["track"]["uri"], "spotify:media:d");
        assert_eq!(commands[1].1["command"]["track"]["uid"], "ld");
        assert_eq!(commands[2].1["command"]["track"]["uri"], "spotify:track:d");
        assert_eq!(commands[2].1["command"]["track"]["uid"], "ud");

        // #and while the DJ speaks, which offers no signal, only the rows
        let mut speaking = playing();
        speaking.signals = vec!["interact".into()];
        let commands = Jump::of(&speaking).expect("the DJ plays").commands();
        assert_eq!(commands.len(), 2);
        assert_eq!(commands[0].1["command"]["endpoint"], "skip_next");

        // #and nothing that is not the DJ jumps
        let mut other = playing();
        other.context_uri = "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M".into();
        assert_eq!(Jump::of(&other), None);
    }

    #[test]
    fn a_jump_goes_to_the_set_after_the_one_playing_or_being_opened() {
        // #given the last song of a set: its closing line, the line that
        // introduces the next set, that set, and a line into the one after
        let mut state = playing();
        state.next_tracks = vec![
            row("spotify:media:a", "oa", "narration/outro"),
            row("spotify:media:d", "id", "narration/intro"),
            set_start("spotify:track:d", "ud"),
            row("spotify:track:e", "ue", "context"),
            row("spotify:media:f", "lf", JUMP_PROVIDER),
        ];

        // #then the jump goes to the next set by the line that introduces it
        let jump = Jump::of(&state).expect("the DJ plays");
        assert_eq!(jump.line, Some(("spotify:media:d".into(), "id".into())));
        assert_eq!(jump.song, Some(("spotify:track:d".into(), "ud".into())));

        // #given a start still on its welcome, opening with a set's song
        state.track = protobuf::MessageField::some(row("spotify:media:0", "w", WELCOME_PROVIDER));
        state.next_tracks = vec![
            row("spotify:media:a", "ia", "narration/intro"),
            set_start("spotify:track:a", "ua"),
            row("spotify:track:b", "ub", "context"),
            row("spotify:media:d", "ld", JUMP_PROVIDER),
            set_start("spotify:track:d", "ud"),
        ];

        // #then the set being opened is passed over for the one after
        let jump = Jump::of(&state).expect("the DJ plays");
        assert_eq!(jump.line, Some(("spotify:media:d".into(), "ld".into())));
        assert_eq!(jump.song, Some(("spotify:track:d".into(), "ud".into())));

        // #and so it is while the line that introduces that song speaks
        state.track = protobuf::MessageField::some(state.next_tracks.remove(0));
        let jump = Jump::of(&state).expect("the DJ plays");
        assert_eq!(jump.song, Some(("spotify:track:d".into(), "ud".into())));

        // #and where no song is marked, the line into a set names its song
        state.next_tracks = vec![
            row("spotify:track:b", "ub", "context"),
            row("spotify:media:d", "ld", JUMP_PROVIDER),
            row("spotify:track:d", "ud", "context"),
        ];
        let jump = Jump::of(&state).expect("the DJ plays");
        assert_eq!(jump.line, Some(("spotify:media:d".into(), "ld".into())));
        assert_eq!(jump.song, Some(("spotify:track:d".into(), "ud".into())));
    }

    #[test]
    fn a_jump_is_made_once_the_device_plays_into_another_set() {
        let jump = Jump::of(&playing()).expect("the DJ plays");

        // #then the song playing on, or the set's next song, is no jump
        let mut state = playing();
        assert!(!jump.landed(&state));
        state.track = protobuf::MessageField::some(row("spotify:track:b", "ub", "context"));
        assert!(!jump.landed(&state), "a plain Next");

        // #and the line into the next set, or its first song, is one
        state.track = protobuf::MessageField::some(row("spotify:media:d", "ld", JUMP_PROVIDER));
        assert!(jump.landed(&state));
        state.track = protobuf::MessageField::some(set_start("spotify:track:d", "ud"));
        assert!(jump.landed(&state));
        // #and so is the line or first song of a set not listed before
        state.track = protobuf::MessageField::some(row("spotify:media:x", "lx", JUMP_PROVIDER));
        assert!(jump.landed(&state));
    }

    #[test]
    fn this_computers_player_jumps_to_the_first_song_of_the_next_set() {
        assert_eq!(
            next_set(&playing()),
            Some(("spotify:track:d".to_string(), 4))
        );
        let mut state = playing();
        state.next_tracks.truncate(2);
        assert_eq!(next_set(&state), None);
    }

    #[test]
    fn a_start_opens_with_the_first_song_it_lists() {
        // #given a start still speaking its welcome, told 300 ms ago
        let mut state = PlayerState {
            context_uri: CONTEXT_URI.into(),
            duration: 1_900,
            position_as_of_timestamp: 400,
            next_tracks: vec![
                row("spotify:media:a", "la", "narration/intro"),
                set_start("spotify:track:a", "ua"),
            ],
            ..Default::default()
        };
        state.track = protobuf::MessageField::some(row(
            "spotify:media:0000000000000000000000",
            "w",
            WELCOME_PROVIDER,
        ));

        // #then it opens with that song, once the welcome's 1.2 s are over
        assert_eq!(
            opening(&state, Duration::from_millis(300)),
            Some(("spotify:track:a".to_string(), Duration::from_millis(1_200)))
        );

        // #and a start already on its song opens with it, now
        state.track = protobuf::MessageField::some(set_start("spotify:track:a", "ua"));
        assert_eq!(
            opening(&state, Duration::ZERO),
            Some(("spotify:track:a".to_string(), Duration::ZERO))
        );

        // #and a start that lists no song yet names none
        state.track = protobuf::MessageField::some(row("spotify:media:0", "w", WELCOME_PROVIDER));
        state.next_tracks = vec![row(
            "spotify:meta:node_rules_placeholder",
            "",
            "node_rules",
        )];
        assert_eq!(opening(&state, Duration::ZERO), None);
    }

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
