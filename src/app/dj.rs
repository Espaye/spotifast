//! Spotify DJ: its playlist is an empty shell naming a DJ session, so DJ
//! starts as its context alone, never as a list of songs or at a row.
//!
//! Recent Soloist builds, other receivers and the built-in player open the
//! session themselves. Old Soloist builds load an empty playlist instead.
//! For those builds only, Spotifast first sends the session itself,
//! over the streaming session (`crate::dj::play_on_soloist`). Where it
//! takes none of that, the built-in player starts DJ and playback is
//! then moved to Soloist. DJ plays here meanwhile: a paused load does not
//! take playback over from a device still playing, and a move then hands
//! Soloist nothing it can play. Soloist plays through this computer too,
//! so DJ is heard at once and goes on there. A move Soloist does not take
//! is sent once more; after that DJ stays here.

use super::*;

/// How long the built-in player may take to load DJ for Soloist.
const DJ_HANDOFF_WAIT: Duration = Duration::from_secs(20);
/// Time for Spotify to make the built-in player the device playing DJ
/// before playback moves on from it.
const DJ_HANDOFF_SETTLE: Duration = Duration::from_secs(1);
/// How long Soloist may take to take DJ before the move is sent again. It
/// took 7 to 9 s in tests.
const DJ_HANDOFF_RETRY: Duration = Duration::from_secs(10);
/// Moves sent to Soloist before DJ stays on the built-in player.
const DJ_HANDOFF_MOVES: u8 = 2;
/// How long the plays sent straight to Soloist may go unanswered before
/// the built-in player starts DJ. They take up to 30 s by themselves.
const DJ_DIRECT_WAIT: Duration = Duration::from_secs(45);
/// How often DJ is shown starting while Soloist is asked.
const DJ_DIRECT_SHOWN: Duration = Duration::from_millis(500);
/// A second click on DJ this soon after one is the rest of a double click,
/// which is one start or pause, not two.
const DJ_CLICK_GAP: Duration = Duration::from_millis(400);
/// How long a jump asked of DJ may go unanswered before its button takes
/// another: longer than the answer takes, which waits for a song while
/// the DJ speaks.
const DJ_JUMP_WAIT: Duration = crate::dj::JUMP_ANSWER.saturating_add(Duration::from_secs(5));
/// How long the answer to a Play that resumes DJ on one of its spoken
/// lines may take to still be that Play's.
const DJ_LINE_RESUME_WAIT: Duration = Duration::from_secs(15);
/// How long a DJ start may show the DJ in place of what plays: as long as
/// Soloist may take to answer one.
const DJ_START_HOLD: Duration = DJ_DIRECT_WAIT;
/// How long the song DJ was left on may play after a start before it shows:
/// a start that opens with it goes on to the next set as it plays
/// (`crate::dj::skip_heard`), and one that does not plays it on.
const DJ_LEFT_ON_HOLD: Duration = Duration::from_secs(15);

/// How many of the songs DJ goes on to have their details read ahead: a
/// set is about five.
const DJ_SONGS_AHEAD: usize = 6;
/// The same for the songs Previous steps back through.
const DJ_SONGS_BEHIND: usize = 3;

/// A DJ start, until the DJ speaks or plays a song of its own. Until then
/// the player shows the DJ, not the song left playing before, nor the one
/// DJ was left on and moves on from at once (see `App::dj_start_holds`).
pub(super) struct DjStart {
    pub(super) asked: Instant,
    /// The song DJ was left on, where the start moves on from it.
    pub(super) left_on: Option<String>,
    /// The song shown when DJ was started.
    before: Option<String>,
    /// Whether the DJ has spoken since.
    spoke: bool,
    /// Since when the song DJ was left on has played.
    pub(super) left_on_since: Option<Instant>,
}

impl DjStart {
    pub(super) fn new(before: Option<String>) -> Self {
        Self {
            asked: Instant::now(),
            left_on: None,
            before: before.filter(|uri| !crate::dj::is_dj_line(uri)),
            spoke: false,
            left_on_since: None,
        }
    }
}

/// A DJ start sent straight to Soloist, waiting for whether it took it.
pub(super) struct DjDirect {
    /// Soloist's device.
    pub(super) device_id: String,
    /// The start, for the built-in player where Soloist takes none.
    request: PlayRequest,
    asked: Instant,
    /// Tells the plays to stop, and names this start in their answer.
    pub(super) cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// A DJ start for Soloist, loading on the built-in player first.
pub(super) struct DjHandoff {
    /// Soloist's device, which takes playback once DJ has loaded.
    pub(super) device_id: String,
    /// The built-in player's track sequence when the load was sent.
    sequence: u64,
    pub(super) asked: Instant,
    /// When the built-in player reported DJ's first song playing.
    pub(super) loaded: Option<Instant>,
    /// When playback was last moved to Soloist, and how many moves have
    /// been sent.
    pub(super) moved: Option<(Instant, u8)>,
}

/// Whether `uri` is Spotify DJ.
pub(super) fn is_dj(uri: &str) -> bool {
    uri == crate::made_for_you::UNSUPPORTED_DJ_URI
}

/// Whether `request` starts DJ.
pub(super) fn plays_dj(request: &PlayRequest) -> bool {
    request.context_uri.as_deref().is_some_and(is_dj)
}

/// DJ picks its own songs: a start names no row, song or position.
pub(super) fn dj_only(request: &mut PlayRequest) {
    request.uris.clear();
    request.offset_uri = None;
    request.offset_position = None;
    request.position_ms = 0;
}

impl App {
    fn cancel_dj_requests(&mut self) {
        self.dj_work
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.dj_work = Default::default();
        self.dj_jump = None;
    }

    pub(super) fn cancel_dj_work(&mut self) {
        self.cancel_dj_requests();
        self.dj_direct = None;
        self.dj_handoff = None;
        self.dj_start = None;
        self.dj_line_resume = None;
        self.dj_line_skip = None;
    }

    /// The Repeat mode a load on this computer's player carries. DJ plays
    /// on by itself, and the player bar shows no Repeat button while it
    /// does: under Repeat One its first song would play over and over with
    /// nothing in sight to stop it. So DJ loads with Repeat off, and the
    /// mode chosen before it returns with the next play here.
    pub(super) fn load_repeat(&mut self, dj: bool) -> RepeatMode {
        let chosen = self.local_repeat();
        if dj {
            self.dj_repeat_held = Some(chosen);
            return RepeatMode::Off;
        }
        if self.dj_repeat_held.take().is_some() {
            // Shown at once, and held while the engine still reports DJ's
            // Repeat off: it names the mode once the list loads.
            self.repeat_request += 1;
            self.pending_repeat = Some(PendingRepeat {
                player: Target::Local,
                mode: chosen,
                at: Instant::now(),
                request: self.repeat_request,
            });
            self.local.repeat = chosen;
        }
        chosen
    }

    /// Notes the rows DJ keeps out of sight as another list starts. The
    /// queue on show holds them until the device lists the new songs:
    /// shown meanwhile, DJ's songs and spoken lines flashed under the new
    /// list's heading and went again.
    pub(super) fn leave_dj_rows(&mut self, dj: bool) {
        if dj {
            self.dj_rows_left = None;
            return;
        }
        if !self.dj_playing() {
            // A play held and sent again, or another list picked before
            // the device listed the first: the rows are still DJ's.
            if self.dj_rows_left_len() > 0
                && let Some((_, at)) = &mut self.dj_rows_left
            {
                *at = Instant::now();
            }
            return;
        }
        self.dj_rows_left = None;
        let Some(queue) = self.queue.get() else {
            return;
        };
        let shown = self.queued_rows_len().min(queue.queue.len());
        let left: Vec<String> = queue.queue[shown..]
            .iter()
            .map(|item| item.uri().to_owned())
            .collect();
        if !left.is_empty() {
            self.dj_rows_left = Some((left, Instant::now()));
        }
    }

    /// How many rows at the queue's end DJ lined up before the list
    /// started since. None once the queue ends otherwise, which the new
    /// list's own rows do, or once the device had its time to list them.
    pub(super) fn dj_rows_left_len(&self) -> usize {
        let (Some((left, at)), Some(queue)) = (&self.dj_rows_left, self.queue.get()) else {
            return 0;
        };
        let rows = &queue.queue;
        if at.elapsed() < ASSUMED_CONTEXT_HOLD
            && rows.len() >= left.len()
            && rows[rows.len() - left.len()..]
                .iter()
                .map(PlayableItem::uri)
                .eq(left.iter().map(String::as_str))
        {
            left.len()
        } else {
            0
        }
    }

    /// Whether the queue holds rows DJ lined up, kept out of sight: Next
    /// up then never says nothing is queued.
    pub fn hides_dj_rows(&self) -> bool {
        self.dj_playing() || self.dj_rows_left_len() > 0
    }

    /// What a click on DJ does, which shows as a playlist but has no page
    /// to open: it starts DJ, or pauses and resumes it while DJ is what
    /// plays. `None` while a start is already under way, and for the
    /// second click of a double click.
    pub(super) fn dj_click(&mut self) -> Option<Action> {
        let again = self
            .dj_clicked
            .replace(Instant::now())
            .is_some_and(|last| last.elapsed() < DJ_CLICK_GAP);
        let dj = crate::made_for_you::UNSUPPORTED_DJ_URI;
        if again || self.play_pending(dj) || self.dj_direct.is_some() || self.dj_handoff.is_some() {
            return None;
        }
        Some(if self.dj_playing() {
            Action::TogglePlay
        } else {
            Action::PlayContext {
                uri: dj.to_owned(),
                offset_uri: None,
                offset_index: None,
            }
        })
    }

    /// Spotify's DJ button: asks DJ to leave the set it plays for its
    /// next, on the device that plays it. Not while DJ still starts, on
    /// Soloist or here on its way to Soloist: this computer's player
    /// lists no next set then and loads DJ again, and Soloist has no DJ
    /// to move on yet.
    pub(super) fn jump_dj(&mut self) {
        if !self.dj_playing()
            || self.dj_jump_pending()
            || self.dj_line_playing()
            || self.dj_direct.is_some()
            || self.dj_handoff.is_some()
        {
            return;
        }
        let device_id = match self.play_target() {
            Target::Local => self.local_device_id.clone(),
            Target::Remote(device_id) => device_id,
        };
        self.cancel_dj_requests();
        self.dj_jump = Some(Instant::now());
        self.backend.dj_jump(device_id, self.dj_work.clone());
    }

    /// Whether the DJ speaks now. Spotify offers a switch to the next set
    /// only during a song (a device's `jump` signal), so the DJ button
    /// waits for the song the DJ introduces: a press during a line, held
    /// until then, cut that song off as soon as it began.
    pub fn dj_line_playing(&self) -> bool {
        self.now_playing()
            .is_some_and(|now| crate::dj::is_dj_line(&now.uri))
    }

    /// Whether DJ was asked for its next set and has not answered.
    pub fn dj_jump_pending(&self) -> bool {
        self.dj_jump
            .is_some_and(|asked| asked.elapsed() < DJ_JUMP_WAIT)
    }

    /// Shows what Next brings while DJ plays the moment Next is pressed, as
    /// in any list: the row after the one shown in the device's own list,
    /// a song or the line that introduces one, whose cover and lyrics are
    /// read ahead. Returns false where songs queued by hand come first, for
    /// the queue's Next to show them. A skip to the last of those songs
    /// still on its way to another device leaves the queue nothing to
    /// show: the device's list names what follows that song, where a
    /// second Next otherwise showed nothing and held the bar on the song
    /// while the device played on. A list that tells nothing of the item
    /// shown names nothing: the device says what came on.
    pub(super) fn show_dj_next(&mut self, target: &Target) -> bool {
        // This computer's skip, and one held for a move of playback, stay
        // the queue's own.
        let queue_skip = self.queue_skip_in_flight()
            && (matches!(target, Target::Local) || self.held_queue_skip.is_some());
        if !self.dj_playing() || queue_skip {
            return false;
        }
        if self
            .queue
            .get()
            .is_some_and(|queue| self.queued_end(&queue.queue, self.queued_by_hand()) > 0)
        {
            return false;
        }
        let Some(current) = self.current_track_uri() else {
            return true;
        };
        let listed = self.dj_device_list();
        let next = listed.and_then(|view| {
            let row = self.dj_row_after(view, &current, matches!(target, Target::Local))?;
            view.rows
                .get(row)
                .map(|(uri, _)| (uri.clone(), (view.published_at, row)))
        });
        let listed = listed.is_some();
        let Some((next, cursor)) =
            next.filter(|(uri, _)| uri.starts_with("spotify:track:") || crate::dj::is_dj_line(uri))
        else {
            // DJ test build diagnostics
            log::info!(
                "DJ Next after {current}: nothing to show, {}",
                if listed {
                    "the device's list has no song after it"
                } else {
                    "no list from the device"
                }
            );
            return true;
        };
        // The player bar names a song from its details alone.
        let known = crate::dj::is_dj_line(&next) || self.keep_queued_details(&next);
        // DJ test build diagnostics
        log::info!(
            "DJ Next after {current}: shows {next}{}",
            if known {
                ""
            } else {
                " once its details arrive"
            }
        );
        let next_from = (matches!(target, Target::Remote(_))
            && current.starts_with("spotify:track:"))
        .then(|| (target.clone(), current));
        self.queue_start_pending = Some(target.clone());
        self.expect_track_on(target, next, 0);
        if let Some(intent) = &mut self.intent_track {
            intent.next_from = next_from;
            intent.dj_row = Some(cursor);
        }
        true
    }

    /// Where what follows `current` stands in `view`, the list of the device
    /// playing DJ, or nothing where that list tells nothing of `current`.
    /// `here` is for this computer's player.
    pub(super) fn dj_row_after(
        &self,
        view: &crate::player::RemoteQueueView,
        current: &str,
        here: bool,
    ) -> Option<usize> {
        let stepped = self
            .intent_track
            .as_ref()
            .filter(|intent| intent.uri == current)
            .and_then(|intent| intent.dj_row)
            .filter(|(at, row)| {
                *at == view.published_at
                    && view.rows.get(*row).is_some_and(|(uri, _)| *uri == current)
            });
        // This computer's player speaks a line inside its song, so the line
        // shown stands at that song's own place in its list.
        let speaking_here = here && crate::dj::line_for(&view.track) == current;
        if let Some((_, row)) = stepped {
            Some(row + 1)
        } else if view.track == current || speaking_here {
            Some(0)
        } else {
            let row = view.rows.iter().position(|(uri, _)| *uri == current)?;
            Some(row + 1)
        }
    }

    /// Keeps the details of the songs around the one DJ plays, so that Next
    /// and Previous show the song they go to the moment they are pressed,
    /// also right after playback moved to another device or while paused.
    /// The queue read has some of them; the rest are asked for at once.
    pub(super) fn prepare_dj_songs(&mut self) {
        if !self.dj_playing() {
            return;
        }
        let Some(view) = self.dj_device_list() else {
            return;
        };
        let song = |uri: &&String| uri.starts_with("spotify:track:");
        let ahead = view.rows.iter().map(|(uri, _)| uri).filter(song);
        let around: Vec<String> = std::iter::once(&view.track)
            .filter(song)
            .chain(ahead.take(DJ_SONGS_AHEAD))
            .chain(view.previous.iter().rev().take(DJ_SONGS_BEHIND))
            .filter(|uri| !self.has_details(uri))
            .cloned()
            .collect();
        let mut wanted: Vec<String> = Vec::new();
        for uri in around {
            if !self.keep_queued_details(&uri) && !wanted.contains(&uri) {
                wanted.push(uri);
            }
        }
        let now = Instant::now();
        self.queue_details_retry_at.retain(|_, until| *until > now);
        wanted.retain(|uri| !self.queue_details_retry_at.contains_key(uri));
        if wanted.is_empty()
            || self.offline
            || !self.network_reachable
            || !self.queue_details_pending.is_empty()
            || self
                .queue_details_paused_until
                .is_some_and(|until| now < until)
        {
            return;
        }
        // Asked for once: an answer without a song is not asked for again
        // every frame.
        for uri in &wanted {
            self.queue_details_retry_at
                .insert(uri.clone(), now + QUEUE_DETAILS_RETRY);
        }
        self.queue_details_pending = wanted.clone();
        self.backend.api(ApiRequest::QueueDetails { uris: wanted });
    }

    /// Whether the player bar can name the song `uri` at once.
    fn has_details(&self, uri: &str) -> bool {
        util::uri_id(uri)
            .and_then(|id| self.track_cache.get(id))
            .is_some_and(|track| {
                track.answers_to(uri) && !track.name.is_empty() && !track.needs_queue_details()
            })
    }

    /// Keeps the details the queue read has of the song `uri`, for the
    /// player bar to name it. Returns whether they are known now.
    pub(super) fn keep_queued_details(&mut self, uri: &str) -> bool {
        if self.has_details(uri) {
            return true;
        }
        let track = self.queue.get().and_then(|queue| {
            queue.queue.iter().find_map(|item| match item {
                PlayableItem::Track(track)
                    if track.uri == uri
                        && !track.name.is_empty()
                        && !track.needs_queue_details() =>
                {
                    Some(track.clone())
                }
                _ => None,
            })
        });
        let Some((id, track)) = util::uri_id(uri).zip(track) else {
            return false;
        };
        self.track_cache.insert(id.to_owned(), track);
        self.track_used.insert(id.to_owned(), Instant::now());
        true
    }

    /// Takes the answer to a jump asked of DJ.
    pub(super) fn receive_dj_jump(&mut self, jumped: bool) {
        if self.dj_jump.take().is_none() {
            return;
        }
        if jumped {
            self.poll_remote_soon();
        } else if self.dj_playing() {
            // Left for other music meanwhile, DJ has nothing to switch.
            self.toast_error(gettext(self.locale, "DJ didn't switch. Try again."));
        }
    }

    /// Notes a Play sent to resume DJ on one of its spoken lines.
    pub(super) fn note_dj_line_resume(&mut self) {
        self.dj_line_resume = self
            .now_playing()
            .is_some_and(|now| crate::dj::is_dj_line(&now.uri))
            .then(Instant::now);
    }

    /// Takes the answer to a Play: where it was sent to resume DJ on one
    /// of its spoken lines and the device refuses media, DJ starts again. A device plays
    /// no line by itself, and Spotify's own player, stopped on one,
    /// answers "Unsupported uri kind: media". Returns whether DJ starts.
    pub(super) fn restart_dj_line(&mut self, error: Option<&crate::api::ApiError>) -> bool {
        let resumed = self
            .dj_line_resume
            .take()
            .is_some_and(|asked| asked.elapsed() < DJ_LINE_RESUME_WAIT);
        if !resumed
            || !matches!(error, Some(crate::api::ApiError::Network(message)) if message.contains("Unsupported uri kind: media"))
        {
            return false;
        }
        self.optimistic_playing = None;
        self.dj_line_skip = None;
        self.actions.push(Action::PlayContext {
            uri: crate::made_for_you::UNSUPPORTED_DJ_URI.to_owned(),
            offset_uri: None,
            offset_index: None,
        });
        true
    }

    /// Notes a Play sent to resume DJ on one of its lines on a Sonos. The
    /// Sonos takes the Play but never plays on from where the line was
    /// paused, so DJ would stay silent there: once the Play is through, DJ
    /// goes on to the song the line introduces (`skip_dj_line`).
    pub(super) fn note_dj_line_skip(&mut self, device_id: Option<&str>) {
        // The Web API reports a Sonos without its id; its push names it.
        let device = device_id.map(str::to_owned).or_else(|| {
            self.remote_previous
                .as_ref()
                .map(|push| push.device.clone())
        });
        self.dj_line_skip = device
            .filter(|device| self.dj_line_resume.is_some() && self.is_discovered_sonos(device))
            .map(|device| (device, Instant::now()));
    }

    /// Takes the answer to a Play: one that `resumed` a Sonos on a line of
    /// the DJ goes on to the song the line introduces, as Next does, unless
    /// the line was paused again or playback moved meanwhile.
    pub(super) fn skip_dj_line(&mut self, resumed: bool) {
        let Some((device, asked)) = self.dj_line_skip.take() else {
            return;
        };
        let on_the_line = self
            .now_playing()
            .is_some_and(|now| now.playing && crate::dj::is_dj_line(&now.uri));
        let same_device = match self.play_target() {
            Target::Remote(Some(id)) => id == device,
            Target::Remote(None) => true,
            Target::Local => false,
        };
        if resumed && on_the_line && same_device && asked.elapsed() < DJ_LINE_RESUME_WAIT {
            log::info!("a Sonos does not play on from a paused DJ line: on to its song");
            self.actions.push(Action::Next);
        }
    }

    /// Remembers the song DJ plays. A later start that opens with the same
    /// song would introduce it a second time, so that start goes on to the
    /// next set (`crate::dj::play_on_soloist`).
    pub(super) fn note_dj_song(&mut self, uri: &str, playing: bool) {
        if playing
            && uri.starts_with("spotify:track:")
            && self.dj_song.as_deref() != Some(uri)
            && self.dj_direct.is_none()
            && !self
                .dj_start
                .as_ref()
                .is_some_and(|start| !start.spoke && start.before.as_deref() == Some(uri))
            && !self.any_play_pending()
            && self.dj_playing()
            && !self
                .dj_device_list()
                .is_some_and(|view| view.track == uri && view.playing_queued)
        {
            self.dj_song = Some(uri.to_owned());
        }
    }

    /// Whether `now` shows as the DJ while DJ starts: what played before
    /// until the device tells of DJ, the song shown at the start until the
    /// DJ has spoken, and the song DJ was left on while it moves on from
    /// it. A line is the DJ already; any other song is DJ's new pick.
    pub(super) fn dj_start_holds(&self, now: &NowPlaying) -> bool {
        let Some(start) = &self.dj_start else {
            return false;
        };
        if crate::dj::is_dj_line(&now.uri) || start.asked.elapsed() >= DJ_START_HOLD {
            return false;
        }
        if !self.dj_playing() {
            // Until the device tells of DJ, while its start is on its way.
            return self.any_play_pending()
                || self.dj_direct.is_some()
                || self.dj_handoff.is_some();
        }
        if start.left_on.as_deref() == Some(now.uri.as_str()) {
            return start
                .left_on_since
                .is_none_or(|since| since.elapsed() < DJ_LEFT_ON_HOLD);
        }
        !start.spoke && start.before.as_deref() == Some(now.uri.as_str())
    }

    /// Shows `now` as the DJ while DJ starts (`dj_start_holds`).
    pub(super) fn held_for_dj_start(&self, now: NowPlaying) -> NowPlaying {
        if !self.dj_start_holds(&now) {
            return now;
        }
        let playing = match self.optimistic_playing {
            Some((playing, at)) if at.elapsed() < PLAYBACK_HOLD => playing,
            _ => now.playing,
        };
        self.dj_loading(NowPlaying {
            uri: crate::dj::line_for(&now.uri),
            playing,
            ..now
        })
    }

    /// Follows a DJ start by what plays, `now`, and lets it go once the
    /// DJ's own pick plays or it has held long enough.
    pub(super) fn settle_dj_start(&mut self, now: Option<&NowPlaying>) {
        let holds = now.is_some_and(|now| self.dj_start_holds(now));
        let Some(start) = &mut self.dj_start else {
            return;
        };
        if start.asked.elapsed() >= DJ_START_HOLD {
            self.dj_start = None;
            return;
        }
        let Some(now) = now else {
            return;
        };
        if crate::dj::is_dj_line(&now.uri) {
            start.spoke = true;
            return;
        }
        if start.left_on.as_deref() == Some(now.uri.as_str()) {
            start.left_on_since.get_or_insert_with(Instant::now);
        }
        if !holds {
            self.dj_start = None;
        }
    }

    /// The earliest Soloist build reported to play the DJ playlist in
    /// stock Spotifast (#1152). Check the running build, since Soloist can
    /// roll back after a crash and a staged update has not started yet.
    fn soloist_opens_dj(&self) -> bool {
        let crate::soloist::Status::Ready { version, .. } = &self.soloist_status else {
            return false;
        };
        let mut parts = version.split('.');
        let mut build = [0_u32; 4];
        for part in &mut build {
            let Some(number) = parts.next().and_then(|word| word.parse().ok()) else {
                return false;
            };
            *part = number;
        }
        parts.next().is_none() && build >= [2, 1, 1, 13]
    }

    /// The normal playlist request carries no song, offset or shuffle.
    /// Only a repeat start needs a watcher for the song DJ last played.
    pub(super) fn start_dj_on_soloist(&mut self, device_id: &str, request: &PlayRequest) -> bool {
        if self.soloist_opens_dj() {
            self.queued_play = None;
            self.note_playback_choice(Some(device_id));
            let sent = Instant::now();
            log::info!("DJ start: sending the playlist to Soloist");
            self.send_remote_play(Some(device_id.to_owned()), request.clone(), false);
            self.optimistic_playing = Some((true, sent));
            if self.local_ready
                && self.local.connected
                && let Some(heard) = self.dj_song.clone()
            {
                if let Some(start) = &mut self.dj_start {
                    start.left_on = Some(heard.clone());
                }
                self.backend.send(crate::backend::Command::DjOpening {
                    device_id: device_id.to_owned(),
                    cancelled: self.dj_work.clone(),
                    heard,
                    sent,
                });
            }
            return true;
        }
        if !self.local_ready || !self.local.connected {
            return self.start_dj_for_soloist(device_id, request);
        }
        self.queued_play = None;
        self.cancel_dj_requests();
        let cancelled = self.dj_work.clone();
        self.dj_direct = Some(DjDirect {
            device_id: device_id.to_owned(),
            request: request.clone(),
            asked: Instant::now(),
            cancelled: std::sync::Arc::clone(&cancelled),
        });
        self.backend
            .dj_direct(device_id.to_owned(), cancelled, self.dj_song.clone());
        // A start that opens with the song DJ was left on moves on from it.
        if let Some(start) = &mut self.dj_start {
            start.left_on = self.dj_song.clone();
        }
        self.optimistic_playing = Some((true, Instant::now()));
        true
    }

    /// Takes the answer to the DJ plays sent to Soloist: it plays DJ, or
    /// the built-in player starts DJ to move it there. An answer to a
    /// start already let go is dropped.
    pub(super) fn receive_dj_direct(
        &mut self,
        cancelled: &std::sync::Arc<std::sync::atomic::AtomicBool>,
        played: bool,
    ) {
        if self
            .dj_direct
            .as_ref()
            .is_none_or(|direct| !std::sync::Arc::ptr_eq(&direct.cancelled, cancelled))
        {
            return;
        }
        let Some(direct) = self.dj_direct.take() else {
            return;
        };
        if played {
            log::info!(
                "Soloist plays DJ from a play sent to it, {} ms after the start",
                direct.asked.elapsed().as_millis()
            );
            self.optimistic_playing = Some((true, Instant::now()));
            // No Web API answer comes to end the start's spinner, which
            // would otherwise turn over a playing DJ until it times out. A
            // request made since, such as Pause, keeps its own.
            if direct
                .request
                .context_uri
                .as_ref()
                .is_some_and(|uri| self.pending_play_keys.contains(uri))
            {
                self.clear_play_pending();
            }
            // Soloist tells of DJ before Spotify's state does: an answer
            // still naming the music before is stale.
            self.assumed_context = Some(AssumedContext {
                uri: direct.request.context_uri.clone().unwrap_or_default(),
                shuffle: None,
                at: Instant::now(),
            });
            self.poll_remote_soon();
            return;
        }
        cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
        log::warn!("Soloist took no DJ play sent to it; DJ starts here to move there");
        if !self.start_dj_for_soloist(&direct.device_id, &direct.request) {
            self.dj_did_not_start();
        }
    }

    /// Lets go of a DJ start that came to nothing, and says so.
    fn dj_did_not_start(&mut self) {
        self.dj_start = None;
        self.dj_handoff = None;
        self.queue_start_pending = None;
        self.clear_play_pending();
        self.assumed_context = None;
        self.optimistic_playing = None;
        self.toast_error(gettext(self.locale, "DJ didn't start. Try again."));
    }

    /// Starts DJ for Soloist through the built-in player. Returns whether
    /// the play was taken: sent, or held for the built-in player still
    /// connecting. Without the built-in player the play goes to Soloist
    /// as any other.
    pub(super) fn start_dj_for_soloist(&mut self, device_id: &str, request: &PlayRequest) -> bool {
        if !self.local_ready || !self.local.connected {
            if self.local_ready || self.local_player_coming() {
                self.queued_play = Some(request.clone());
                return true;
            }
            log::warn!("DJ needs this computer's Spotify connection to start on Soloist");
            return false;
        }
        self.queued_play = None;
        self.local_list = None;
        self.dj_handoff = Some(DjHandoff {
            device_id: device_id.to_owned(),
            sequence: self.local.track_sequence,
            asked: Instant::now(),
            loaded: None,
            moved: None,
        });
        // Playing, so this computer takes playback over from a device
        // still playing; Soloist goes on from where it is.
        let repeat = self.load_repeat(true);
        self.backend.player(PlayerCommand::Load(LoadSpec {
            context_uri: request.context_uri.clone(),
            play: true,
            repeat: Some(repeat),
            ..LoadSpec::default()
        }));
        self.optimistic_playing = Some((true, Instant::now()));
        true
    }

    /// Notes the built-in player's report of DJ's first song playing, and
    /// so ready to move on.
    pub(super) fn note_dj_loaded(&mut self) {
        let Some(handoff) = &mut self.dj_handoff else {
            return;
        };
        // Loading here is only on the way to Soloist.
        self.optimistic_playing = Some((true, Instant::now()));
        if handoff.loaded.is_none()
            && self.local.track.is_some()
            && self.local.track_sequence != handoff.sequence
            && !self.local.loading
            && self.local.playback == Playback::Playing
        {
            handoff.loaded = Some(Instant::now());
        }
    }

    /// Moves DJ to Soloist once the built-in player plays it, and again
    /// while the built-in player still has it, or gives up on a load that
    /// never came. Returns how long to wait.
    pub(super) fn send_dj_handoff_when_due(&mut self) -> Option<Duration> {
        if let Some((waited, cancelled)) = self.dj_direct.as_ref().map(|direct| {
            (
                direct.asked.elapsed(),
                std::sync::Arc::clone(&direct.cancelled),
            )
        }) {
            if waited < DJ_DIRECT_WAIT {
                // Soloist is being asked: DJ shows starting meanwhile.
                self.optimistic_playing = Some((true, Instant::now()));
                return Some(DJ_DIRECT_SHOWN.min(DJ_DIRECT_WAIT - waited));
            }
            log::warn!("the DJ plays sent to Soloist went unanswered");
            self.receive_dj_direct(&cancelled, false);
        }
        let handoff = self.dj_handoff.as_ref()?;
        if let Some((sent, moves)) = handoff.moved {
            return self.check_dj_moved(sent, moves);
        }
        let Some(loaded) = handoff.loaded else {
            let waited = handoff.asked.elapsed();
            if waited < DJ_HANDOFF_WAIT {
                return Some(DJ_HANDOFF_WAIT - waited);
            }
            self.dj_did_not_start();
            return None;
        };
        let waited = loaded.elapsed();
        if waited < DJ_HANDOFF_SETTLE {
            return Some(DJ_HANDOFF_SETTLE - waited);
        }
        log::info!("DJ plays here; moving it to Soloist");
        self.move_dj_to_soloist(1)
    }

    fn move_dj_to_soloist(&mut self, moves: u8) -> Option<Duration> {
        let handoff = self.dj_handoff.as_mut()?;
        handoff.moved = Some((Instant::now(), moves));
        let device_id = handoff.device_id.clone();
        self.transfer_remote(device_id, true);
        self.optimistic_playing = Some((true, Instant::now()));
        Some(DJ_HANDOFF_RETRY)
    }

    /// Soloist has DJ once the built-in player has let it go. Until then
    /// the move is sent again, once; after that DJ plays on here.
    fn check_dj_moved(&mut self, sent: Instant, moves: u8) -> Option<Duration> {
        if !self.local.is_active() {
            log::info!(
                "DJ is on Soloist, {} ms after move {moves}",
                sent.elapsed().as_millis()
            );
            self.dj_handoff = None;
            return None;
        }
        let waited = sent.elapsed();
        if waited < DJ_HANDOFF_RETRY {
            return Some(DJ_HANDOFF_RETRY - waited);
        }
        if moves < DJ_HANDOFF_MOVES {
            log::info!("Soloist has not taken DJ after move {moves}; moving it again");
            return self.move_dj_to_soloist(moves + 1);
        }
        log::warn!("Soloist did not take DJ after {moves} moves; it plays on here");
        self.dj_handoff = None;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dj_start_names_no_row_song_or_position() {
        let mut request = PlayRequest::context(crate::made_for_you::UNSUPPORTED_DJ_URI)
            .starting_at_uri("spotify:track:first")
            .starting_at_index(3);
        request.uris = vec!["spotify:track:first".into()];
        request.position_ms = 1_000;
        assert!(plays_dj(&request));
        dj_only(&mut request);
        assert_eq!(
            request,
            PlayRequest::context(crate::made_for_you::UNSUPPORTED_DJ_URI)
        );
        assert!(!plays_dj(&PlayRequest::context(
            "spotify:playlist:1234567890123456789012"
        )));
    }
}
