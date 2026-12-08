//! Spotify DJ: its playlist is an empty shell naming a DJ session, so DJ
//! starts as its context alone, never as a list of songs or at a row.
//!
//! A remote device and the built-in player open the session themselves.
//! Soloist cannot: handed the context through the Web API it loads the
//! empty shell. It does play a running session moved to it, so with
//! Soloist as the player the built-in player loads DJ paused and playback
//! is then moved to Soloist.

use super::*;

/// How long the built-in player may take to load DJ for Soloist.
const DJ_HANDOFF_WAIT: Duration = Duration::from_secs(20);
/// Time for the built-in player's report of the loaded session to reach
/// Spotify before playback moves on from it.
const DJ_HANDOFF_SETTLE: Duration = Duration::from_millis(500);

/// A DJ start for Soloist, loading on the built-in player first.
pub(super) struct DjHandoff {
    /// Soloist's device, which takes playback once DJ has loaded.
    pub(super) device_id: String,
    /// The built-in player's track sequence when the load was sent.
    sequence: u64,
    pub(super) asked: Instant,
    /// When the built-in player reported DJ's first song loaded.
    pub(super) loaded: Option<Instant>,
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
        });
        // Paused, so nothing is heard here before Soloist takes over.
        self.backend.player(PlayerCommand::Load(LoadSpec {
            context_uri: request.context_uri.clone(),
            play: false,
            repeat: Some(self.local_repeat()),
            ..LoadSpec::default()
        }));
        self.optimistic_playing = Some((true, Instant::now()));
        true
    }

    /// Notes the built-in player's report of DJ's first song, loaded and
    /// ready to move on.
    pub(super) fn note_dj_loaded(&mut self) {
        let Some(handoff) = &mut self.dj_handoff else {
            return;
        };
        // Loading and the pause here are only on the way to Soloist.
        self.optimistic_playing = Some((true, Instant::now()));
        if handoff.loaded.is_none()
            && self.local.track.is_some()
            && self.local.track_sequence != handoff.sequence
            && !self.local.loading
            && matches!(self.local.playback, Playback::Paused | Playback::Playing)
        {
            handoff.loaded = Some(Instant::now());
        }
    }

    /// Moves DJ to Soloist once the built-in player has loaded it, or
    /// gives up on a load that never came. Returns how long to wait.
    pub(super) fn send_dj_handoff_when_due(&mut self) -> Option<Duration> {
        let handoff = self.dj_handoff.as_ref()?;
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
        let handoff = self.dj_handoff.take()?;
        log::info!("DJ loaded here; moving it to Soloist");
        self.transfer_remote(handoff.device_id, true);
        self.optimistic_playing = Some((true, Instant::now()));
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
