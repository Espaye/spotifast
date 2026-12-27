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
//! Older Soloist loads the DJ's playlist as the empty shell it is, so a start on
//! those builds is sent the session itself (`play_on_soloist`).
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
/// How long a device may take to show a jump it was asked for.
const JUMP_WAIT: Duration = Duration::from_secs(5);
/// How long a jump asked for while the DJ speaks waits for a song: the DJ
/// takes the jump during a song only.
const SONG_WAIT: Duration = Duration::from_secs(40);
/// How long a jump waits for a cluster push to show the DJ on its device
/// before it asks without one: a move there may still be landing, or the
/// pushes stopped with a dropped connection while the Web API still shows
/// the DJ playing there.
const UNSEEN_WAIT: Duration = Duration::from_secs(3);
/// Manual presses are only enabled during music. Allow a short push delay.
pub(crate) const JUMP_ANSWER: Duration = UNSEEN_WAIT.saturating_add(JUMP_WAIT);
/// How long a start may take to list the song it opens with.
const OPENING_WAIT: Duration = Duration::from_secs(2);
/// How long a start that opens with the song the DJ was left on may take
/// to get from its welcome to that song's introduction.
const HEARD_WAIT: Duration = Duration::from_secs(20);

/// The title the player bar shows while the DJ starts or its song is still
/// unknown. "DJ" is Spotify's name for the feature, so it is not translated.
pub(crate) const TITLE: &str = "DJ";

/// Who speaks the DJ's lines, under "Up next" in the player bar. It is
/// Spotify's name for the voice, so it is not translated.
pub(crate) const VOICE: &str = "DJ X";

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
/// load, then with that set's songs in the play. A play followed by no
/// cluster push at all is taken as playing, see [`direct_answer`]. Returns
/// whether Soloist took one. Setting `cancelled` sends no further play.
pub(crate) async fn play_on_soloist(
    engine: &crate::player::Engine,
    device: &str,
    cancelled: &AtomicBool,
) -> DirectAnswer {
    let session = engine.session();
    // The playlist is an empty shell whose metadata names the session.
    let shell = match session.spclient().get_context(CONTEXT_URI).await {
        Ok(shell) => shell,
        Err(error) => {
            log::warn!("DJ direct play: its playlist could not be read: {error}");
            return DirectAnswer::Other;
        }
    };
    let Some(address) = shell.metadata.get(SESSION_KEY).cloned() else {
        log::warn!("DJ direct play: its playlist names no session");
        return DirectAnswer::Other;
    };
    let metadata = json!(shell.metadata);
    for play in 1..=DIRECT_PLAYS {
        if cancelled.load(Ordering::Relaxed) {
            log::info!("DJ direct play: left for a newer play");
            return DirectAnswer::Other;
        }
        let (context, told) = match direct_context(session, play, &address, &metadata).await {
            Ok(context) => context,
            Err(error) => {
                log::warn!("DJ direct play {play}: nothing to send: {error}");
                continue;
            }
        };
        if cancelled.load(Ordering::Relaxed) {
            return DirectAnswer::Other;
        }
        log::info!("DJ direct play {play} to Soloist: {told}");
        let sent = Instant::now();
        let body = crate::sonos::context_play(context);
        if let Err(error) = crate::sonos::command(session, device, &body).await {
            log::warn!("DJ direct play {play}: not accepted: {error}");
            continue;
        }
        let plays = soloist_plays(engine, device, sent, cancelled).await;
        if cancelled.load(Ordering::Relaxed) {
            log::info!("DJ direct play: left for a newer play");
            return DirectAnswer::Other;
        }
        match direct_answer(plays, engine.heard_since(sent)) {
            DirectAnswer::Plays => {
                log::info!(
                    "DJ direct play {play}: Soloist plays DJ after {} ms",
                    sent.elapsed().as_millis()
                );
                return DirectAnswer::Plays;
            }
            DirectAnswer::Unheard => {
                log::warn!(
                    "DJ direct play {play}: Spotify took it and no cluster push came in {} ms, \
                     so it is taken as playing; {}",
                    sent.elapsed().as_millis(),
                    engine.last_push()
                );
                return DirectAnswer::Unheard;
            }
            DirectAnswer::Other => log::warn!(
                "DJ direct play {play}: Soloist does not play DJ after {} ms",
                sent.elapsed().as_millis()
            ),
        }
    }
    DirectAnswer::Other
}

/// What a direct play came to once its wait ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum DirectAnswer {
    /// Soloist told it plays the DJ.
    Plays,
    /// No cluster push came in at all, from any device.
    Unheard,
    /// Pushes came in, and none showed Soloist playing the DJ.
    Other,
}

/// What a direct play Spotify took came to: `plays` when Soloist told it
/// plays the DJ, `heard` when any cluster push came in since the play.
/// Silence is not a refusal: this computer's pushes stop with a dropped
/// connection while Soloist plays on, and another play would start the DJ
/// over from its welcome on a Soloist that took the first.
fn direct_answer(plays: bool, heard: bool) -> DirectAnswer {
    match (plays, heard) {
        (true, _) => DirectAnswer::Plays,
        (false, false) => DirectAnswer::Unheard,
        (false, true) => DirectAnswer::Other,
    }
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
        return Ok((context, "no pages".to_string()));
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
        return Ok((context, "next page reference".to_string()));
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
    let told = format!("{} items in the play", tracks.len());
    let mut set = json!({ "tracks": tracks, "metadata": page.metadata });
    if let Some(next) = &page.next_page_url {
        set["next_page_url"] = json!(next);
    }
    context["pages"] = json!([set]);
    Ok((context, told))
}

/// Waits for Soloist to tell, after `sent`, that it plays the DJ.
pub(crate) async fn soloist_plays(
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
    /// Whether it offers the jump signal, which it does during a song,
    /// playing or paused.
    signal: bool,
    /// Whether it is paused, where only a jump the listener asks for goes.
    paused: bool,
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
        let song = next
            .iter()
            .position(starts_set)
            .or_else(|| {
                // No song is marked: the one the first line into another
                // set is named after.
                let line = next
                    .iter()
                    .position(|track| track.provider == JUMP_PROVIDER)?;
                let song = song_of(&next[line].uri)?;
                let after = next[line + 1..]
                    .iter()
                    .position(|track| track.uri == song)?;
                Some(line + 1 + after)
            })
            .or_else(|| {
                // A Sonos marks no song and names no line's kind, and its
                // lines are named after no song: the first song after the
                // first line.
                let line = next.iter().position(|track| is_dj_line(&track.uri))?;
                let after = next[line + 1..]
                    .iter()
                    .position(|track| track.uri.starts_with(SONG_PREFIX))?;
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
            paused: state.is_paused,
            signal: !state.is_buffering
                && !is_dj_line(&state.track.uri)
                && state.signals.iter().any(|signal| signal == JUMP_SIGNAL),
            line: line.map(row),
            song: song.map(|at| row(&next[at])),
        })
    }

    /// A jump asked of a device no push has shown playing the DJ: nothing
    /// is known of its list, so any line or set's first song shows it made.
    fn unseen() -> Self {
        Self {
            from: String::new(),
            signal: false,
            paused: false,
            line: None,
            song: None,
        }
    }

    /// The command that asks the device for the jump: the signal Spotify's
    /// apps send. A skip that names a row of the next set is no second
    /// way: sent while the DJ speaks, Spotify's own player finds nothing
    /// to play and stops.
    fn signal() -> Value {
        json!({ "command": { "endpoint": "signal", "signal_id": JUMP_SIGNAL } })
    }

    /// Whether `state` shows the jump made: the device plays another item,
    /// and it is a line into another set or a set's first song. The jump
    /// is asked during a song. Only a receiver without a named line,
    /// such as Sonos, can give that line a fresh id when it plays it.
    pub(crate) fn landed(&self, state: &PlayerState) -> bool {
        let track = &state.track;
        let named =
            |row: &Option<(String, String)>| row.as_ref().is_some_and(|(uri, _)| *uri == track.uri);
        (is_dj_context(&state.context_uri) || is_dj_context(&state.context_url))
            && track.uid != self.from
            && (track.provider == JUMP_PROVIDER
                || (self.line.is_none() && is_dj_line(&track.uri))
                || track.metadata.contains_key(SET_START)
                || named(&self.line)
                || named(&self.song))
    }
}

/// Makes the DJ playing on `device`, another device than this computer's
/// own player, leave its set for the next one, as the DJ button of
/// Spotify's apps does. The device takes the jump during a song only, so
/// one asked for while the DJ speaks waits for the song the line leads
/// into. The app offers the jump only while the DJ plays, so a device no
/// cluster push shows playing it is asked all the same. Returns whether
/// the jump was made, or, when the device pushes nothing after the
/// signal, whether Spotify took the signal: only a device that tells it
/// plays on counts as no jump.
pub(crate) async fn jump(
    engine: &crate::player::Engine,
    device: &str,
    cancelled: &AtomicBool,
    repeat: Option<&str>,
) -> bool {
    let wait = if repeat.is_some() {
        SONG_WAIT
    } else {
        UNSEEN_WAIT
    };
    let asked = Instant::now();
    let jump = loop {
        if cancelled.load(Ordering::Relaxed) {
            return false;
        }
        // An automatic switch belongs only to the repeated song. A
        // user skip, pause or a change of device ends that permission.
        if let Some(song) = repeat {
            match engine.dj_heard(device, song) {
                Heard::Elsewhere => return false,
                Heard::Welcome | Heard::Introduced => {
                    if asked.elapsed() >= wait {
                        return false;
                    }
                    tokio::time::sleep(DIRECT_POLL).await;
                    continue;
                }
                Heard::Playing => {}
            }
        }
        match engine.dj_jump(device) {
            Some(jump) if jump.paused && repeat.is_some() => return false,
            Some(jump) if jump.signal => break jump,
            Some(_) => {
                if asked.elapsed() > wait {
                    log::warn!("DJ jump: the device offers no jump");
                    return false;
                }
                if asked.elapsed() < DIRECT_POLL {
                    log::info!("DJ jump: the DJ speaks; waiting for its song");
                }
            }
            None if repeat.is_some() || engine.pushed_since(device, asked) => return false,
            None if asked.elapsed() > UNSEEN_WAIT => {
                log::warn!(
                    "DJ jump: no push shows the DJ on the device, asking all the same; {}",
                    engine.last_push()
                );
                break Jump::unseen();
            }
            None => {}
        }
        tokio::time::sleep(DIRECT_POLL).await;
    };
    log::info!(
        "DJ jump by the signal, {} ms after it was asked",
        asked.elapsed().as_millis()
    );
    let sent = Instant::now();
    if cancelled.load(Ordering::Relaxed) {
        return false;
    }
    if let Err(error) = crate::sonos::command(engine.session(), device, &Jump::signal()).await {
        log::warn!("DJ jump: the signal was not accepted: {error}");
        return false;
    }
    while sent.elapsed() < JUMP_WAIT {
        if engine.dj_jumped(device, &jump, sent) {
            log::info!("DJ jump: made after {} ms", sent.elapsed().as_millis());
            return true;
        }
        tokio::time::sleep(DIRECT_POLL).await;
    }
    if !engine.pushed_since(device, sent) {
        log::warn!(
            "DJ jump: Spotify took the signal, and the device pushed nothing in {} ms; {}",
            sent.elapsed().as_millis(),
            engine.last_push()
        );
        return true;
    }
    log::warn!(
        "DJ jump: the device shows no jump after {} ms",
        sent.elapsed().as_millis()
    );
    false
}

/// Where this computer's own player, playing the DJ, skips to for a jump:
/// the first song of the next set in `state`, and how many rows down it is.
pub(crate) fn next_set(state: &PlayerState) -> Option<(String, usize)> {
    state
        .next_tracks
        .iter()
        .enumerate()
        .find(|(_, track)| {
            track.provider != "queue"
                && track.uri.starts_with(SONG_PREFIX)
                && track.metadata.contains_key(SET_START)
        })
        .map(|(index, track)| (track.uri.clone(), index + 1))
}

/// The song a start opens with, as `state` lists it: the one it plays, or
/// the first after the line it speaks. `None` until the device lists one.
pub(crate) fn opening(state: &PlayerState) -> Option<String> {
    let track = &state.track;
    if (!is_dj_context(&state.context_uri) && !is_dj_context(&state.context_url))
        || state.is_paused
        || track.provider == "queue"
    {
        return None;
    }
    if track.uri.starts_with(SONG_PREFIX) {
        return Some(track.uri.clone());
    }
    state
        .next_tracks
        .iter()
        .find(|next| next.provider != "queue" && next.uri.starts_with(SONG_PREFIX))
        .map(|next| next.uri.clone())
}

/// Where a start that opens with the song the DJ was left on stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    /// It speaks its welcome: the song's introduction is still to come.
    Welcome,
    /// It introduces the song, a second time.
    Introduced,
    /// The song plays.
    Playing,
    /// It plays something else, or the device has left the DJ.
    Elsewhere,
}

/// Where `state`, a start that opens with `song`, stands.
pub(crate) fn heard(state: &PlayerState, song: &str) -> Heard {
    let track = &state.track;
    if (!is_dj_context(&state.context_uri) && !is_dj_context(&state.context_url))
        || state.is_paused
        || !state.is_playing
        || track.provider == "queue"
    {
        Heard::Elsewhere
    } else if state.is_buffering {
        Heard::Welcome
    } else if track.uri == song {
        Heard::Playing
    } else if track.uri == line_for(song) && track.provider == "narration/intro" {
        Heard::Introduced
    } else if track.provider == WELCOME_PROVIDER
        || track.uri == "spotify:media:0000000000000000000000"
        || track.uri.is_empty()
    {
        Heard::Welcome
    } else {
        Heard::Elsewhere
    }
}

/// Goes on to the next set where the start just made on `device` opens
/// with `heard`, the song the DJ was left on: it would be introduced, and
/// played, a second time. `next` sends the device a plain Next, which
/// passes over the introduction; the DJ is asked for its next set once a
/// song plays, which is when it takes the jump. A skip that names a row of
/// the next set is no shorter way: sent during the welcome, it stops
/// Spotify's own player. A device that has left the DJ meanwhile is sent
/// nothing.
pub(crate) async fn skip_heard(
    engine: &crate::player::Engine,
    device: &str,
    heard: &str,
    cancelled: &AtomicBool,
    next: Option<impl FnOnce()>,
) {
    let asked = Instant::now();
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return;
        }
        match engine.dj_opening(device) {
            Some(song) if song == heard => break,
            Some(_) => {
                log::info!("DJ start: opens with another song than the one DJ was left on");
                return;
            }
            None if asked.elapsed() > OPENING_WAIT => {
                log::info!("DJ start: Soloist lists no song to open with");
                return;
            }
            None => tokio::time::sleep(DIRECT_POLL).await,
        }
    }
    log::info!("DJ start: opens with the song DJ was left on");
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return;
        }
        match engine.dj_heard(device, heard) {
            Heard::Introduced => {
                // Only the legacy direct route needs a Next. Recent
                // Soloist runs the transition itself, including overlap.
                if let Some(next) = next {
                    log::info!("DJ start: passing the repeated introduction on old Soloist");
                    next();
                }
                break;
            }
            Heard::Playing => break,
            Heard::Welcome if asked.elapsed() < HEARD_WAIT => {
                tokio::time::sleep(DIRECT_POLL).await;
            }
            Heard::Welcome => {
                log::warn!("DJ start: the welcome does not end; the song plays again");
                return;
            }
            Heard::Elsewhere => {
                log::info!("DJ start: the device plays something else");
                return;
            }
        }
    }
    if !jump(engine, device, cancelled, Some(heard)).await {
        log::warn!("DJ start: no jump made; the song plays again");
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
    fn a_jump_is_asked_by_signal_alone_and_during_a_song_only() {
        // #given the DJ on a song
        let jump = Jump::of(&playing()).expect("the DJ plays");

        // #then the device offers the jump, asked by the signal
        assert!(jump.signal);
        let signal = Jump::signal();
        assert_eq!(signal["command"]["endpoint"], "signal");
        assert_eq!(signal["command"]["signal_id"], "jump");

        // #and while the DJ speaks it offers none: the jump waits
        let mut speaking = playing();
        speaking.signals = vec!["interact".into()];
        assert!(!Jump::of(&speaking).expect("the DJ plays").signal);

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

    /// A phone whose pushes this computer lost is asked without its list.
    #[test]
    fn a_jump_asked_without_a_push_is_made_by_any_line_or_set_start() {
        let jump = Jump::unseen();

        // #then a plain song shows no jump
        let mut state = playing();
        state.track = protobuf::MessageField::some(row("spotify:track:b", "ub", "context"));
        assert!(!jump.landed(&state));

        // #and a line into a set, or a set's first song, shows it made
        state.track = protobuf::MessageField::some(row("spotify:media:d", "ld", JUMP_PROVIDER));
        assert!(jump.landed(&state));
        state.track = protobuf::MessageField::some(set_start("spotify:track:d", "ud"));
        assert!(jump.landed(&state));
    }

    /// Each play sent to Soloist starts the DJ over, so silence sends none.
    #[test]
    fn a_direct_play_followed_by_no_push_is_not_sent_again() {
        // #then Soloist telling of the DJ is a start
        assert_eq!(direct_answer(true, true), DirectAnswer::Plays);
        // #and no push at all, from any device, is taken as one too
        assert_eq!(direct_answer(false, false), DirectAnswer::Unheard);
        // #and only pushes showing something else lead to the next play
        assert_eq!(direct_answer(false, true), DirectAnswer::Other);
    }

    /// A Sonos lists the DJ's lines as plain rows, marks no set's first
    /// song, and plays the line into the next set under a new id.
    #[test]
    fn a_jump_on_a_sonos_is_made_once_it_speaks_the_line_into_the_next_set() {
        // #given the DJ on a song on a Sonos
        let mut state = playing();
        state.track = protobuf::MessageField::some(row("spotify:track:a", "ua", "context"));
        state.next_tracks = vec![
            row("spotify:track:b", "ub", "context"),
            row("spotify:media:j", "lj", "context"),
            row("spotify:media:k", "lk", "context"),
            row("spotify:track:d", "ud", "context"),
            row("spotify:track:e", "ue", "context"),
        ];
        let jump = Jump::of(&state).expect("the DJ plays");

        // #then the next set opens with the first song after its lines
        assert_eq!(jump.song, Some(("spotify:track:d".into(), "ud".into())));

        // #and the set's next song is no jump
        state.track = protobuf::MessageField::some(row("spotify:track:b", "ub", "context"));
        assert!(!jump.landed(&state), "a plain Next");

        // #but a line spoken under an id it did not list is
        state.track = protobuf::MessageField::some(row("spotify:media:n", "ln", "context"));
        assert!(jump.landed(&state));
        // #and so is the next set's first song
        state.track = protobuf::MessageField::some(row("spotify:track:d", "ud", "context"));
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
    fn a_dj_repeat_never_skips_a_queued_song_a_pause_or_an_outro() {
        let mut state = playing();
        state.is_playing = true;
        let song = "spotify:track:a";
        let queued = row(song, "uq", "queue");
        state.next_tracks.insert(0, queued.clone());
        let jump = Jump::of(&state).unwrap();
        state.track = protobuf::MessageField::some(row("spotify:media:a", "la", "narration/outro"));
        assert_eq!(opening(&state).as_deref(), Some("spotify:track:b"));
        assert_eq!(heard(&state, song), Heard::Elsewhere);
        assert!(!Jump::of(&state).unwrap().signal);
        assert!(!jump.landed(&state));
        state.track = protobuf::MessageField::some(queued);
        assert_eq!(opening(&state), None);
        assert_eq!(heard(&state, song), Heard::Elsewhere);
        state.track = protobuf::MessageField::some(set_start(song, "ua"));
        state.is_paused = true;
        assert_eq!(heard(&state, song), Heard::Elsewhere);
        let paused = Jump::of(&state).unwrap();
        assert!(paused.paused, "the DJ switches no set by itself");
        assert!(paused.signal, "the DJ button does during a pause");
        state.is_paused = false;
        state.is_playing = false;
        assert_eq!(heard(&state, song), Heard::Elsewhere);
        state.context_uri = "spotify:album:other".into();
        assert_eq!(opening(&state), None);
        assert!(!jump.landed(&state));
    }

    #[test]
    fn a_start_opens_with_the_first_song_it_lists() {
        // #given a start still speaking its welcome
        let mut state = PlayerState {
            context_uri: CONTEXT_URI.into(),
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

        // #then it opens with that song
        assert_eq!(opening(&state), Some("spotify:track:a".to_string()));

        // #and a start already on its song opens with it
        state.track = protobuf::MessageField::some(set_start("spotify:track:a", "ua"));
        assert_eq!(opening(&state), Some("spotify:track:a".to_string()));

        // #and a start that lists no song yet names none
        state.track = protobuf::MessageField::some(row("spotify:media:0", "w", WELCOME_PROVIDER));
        state.next_tracks = vec![row("spotify:meta:node_rules_placeholder", "", "node_rules")];
        assert_eq!(opening(&state), None);
    }

    #[test]
    fn a_start_with_the_song_heard_before_is_followed_to_that_song() {
        let song = "spotify:track:a";
        // #given a start that opens with the song, on its welcome
        let mut state = PlayerState {
            context_uri: CONTEXT_URI.into(),
            is_playing: true,
            ..Default::default()
        };
        state.track = protobuf::MessageField::some(row(
            "spotify:media:0000000000000000000000",
            "w",
            WELCOME_PROVIDER,
        ));
        assert_eq!(heard(&state, song), Heard::Welcome);

        // #then the line that introduces the song is the one to pass over
        state.track = protobuf::MessageField::some(row("spotify:media:a", "la", "narration/intro"));
        assert_eq!(heard(&state, song), Heard::Introduced);

        // #and the song itself is where the DJ takes a jump
        state.track = protobuf::MessageField::some(set_start(song, "ua"));
        assert_eq!(heard(&state, song), Heard::Playing);

        // #and another song, or a device that left the DJ, is left alone
        state.track = protobuf::MessageField::some(row("spotify:track:b", "ub", "context"));
        assert_eq!(heard(&state, song), Heard::Elsewhere);
        state.track = protobuf::MessageField::some(set_start(song, "ua"));
        state.context_uri = "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M".into();
        assert_eq!(heard(&state, song), Heard::Elsewhere);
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
