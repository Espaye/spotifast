//! Spotify DJ: its playlist is an empty shell naming a DJ session, so DJ
//! starts as its context alone, never as a list of songs or at a row.
//!
//! A remote device and the built-in player open the session themselves.
//! Soloist cannot: handed the context through the Web API it loads the
//! empty shell. It does play a running session moved to it, so with
//! Soloist as the player the built-in player starts DJ and playback is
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
        self.backend.player(PlayerCommand::Load(LoadSpec {
            context_uri: request.context_uri.clone(),
            play: true,
            repeat: Some(self.local_repeat()),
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
        let handoff = self.dj_handoff.as_ref()?;
        if let Some((sent, moves)) = handoff.moved {
            return self.check_dj_moved(sent, moves);
        }
        let Some(loaded) = handoff.loaded else {
            let waited = handoff.asked.elapsed();
            if waited < DJ_HANDOFF_WAIT {
                return Some(DJ_HANDOFF_WAIT - waited);
            }
            self.dj_handoff = None;
            self.queue_start_pending = None;
            self.clear_play_pending();
            self.assumed_context = None;
            self.optimistic_playing = None;
            self.toast_error(gettext(self.locale, "DJ didn't start. Try again."));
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
