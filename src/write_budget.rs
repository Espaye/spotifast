//! One budget for the writes that line songs up in a queue, whichever
//! route they take. Spotify counts Web API and Connect writes against the
//! same account: a long playlist added at full speed met its rate limit
//! within seconds, and for half a minute after that Spotify refused play,
//! pause and volume too. A batch therefore spaces its writes, takes only
//! part of the budget, and stops for a while after a rate limit, so the
//! player's controls always find room.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The span over which writes are counted.
const WINDOW: Duration = Duration::from_secs(30);
/// How many writes the span may hold before a batch waits. The rest of
/// what Spotify allows stays free for the player's controls.
const BATCH_SHARE: usize = 20;
/// The pause between two writes of a batch.
const GAP: Duration = Duration::from_millis(300);
/// How long batches stop after a rate limit that named no wait. Connect
/// gives none, and refused commands for about this long.
pub const LIMITED_PAUSE: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct WriteBudget {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// When each write still inside the span went out, oldest first.
    writes: VecDeque<Instant>,
    last_batch_write: Option<Instant>,
    paused_until: Option<Instant>,
}

impl State {
    fn forget_old(&mut self, now: Instant) {
        while self
            .writes
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= WINDOW)
        {
            self.writes.pop_front();
        }
    }

    /// How long a batch's next write must wait. `None` lets it go now,
    /// and counts it.
    fn batch_turn(&mut self, now: Instant) -> Option<Duration> {
        self.forget_old(now);
        let mut wait = Duration::ZERO;
        if let Some(until) = self.paused_until {
            wait = wait.max(until.saturating_duration_since(now));
        }
        if let Some(last) = self.last_batch_write {
            wait = wait.max(GAP.saturating_sub(now.saturating_duration_since(last)));
        }
        if self.writes.len() >= BATCH_SHARE {
            // Room opens once enough of the oldest writes leave the span.
            let opens = self.writes[self.writes.len() - BATCH_SHARE];
            wait = wait.max(WINDOW.saturating_sub(now.saturating_duration_since(opens)));
        }
        if !wait.is_zero() {
            return Some(wait);
        }
        self.paused_until = None;
        self.writes.push_back(now);
        self.last_batch_write = Some(now);
        None
    }

    fn note_write(&mut self, now: Instant) {
        self.forget_old(now);
        self.writes.push_back(now);
    }

    fn note_limited(&mut self, now: Instant, wait: Duration) {
        let until = now + wait;
        self.paused_until = Some(self.paused_until.map_or(until, |at| at.max(until)));
    }
}

impl WriteBudget {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Counts a write the player's controls made. Controls never wait.
    pub fn note_write(&self) {
        self.state().note_write(Instant::now());
    }

    /// Waits until a batch may make its next write, and counts that write.
    pub async fn batch_turn(&self) {
        loop {
            let wait = self.state().batch_turn(Instant::now());
            match wait {
                Some(wait) => tokio::time::sleep(wait).await,
                None => return,
            }
        }
    }

    /// Stops batches for `wait` after Spotify limited a write.
    pub fn note_limited(&self, wait: Duration) {
        self.state().note_limited(Instant::now(), wait);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_spaces_its_writes() {
        let mut state = State::default();
        let start = Instant::now();
        assert_eq!(state.batch_turn(start), None);
        assert_eq!(state.batch_turn(start), Some(GAP));
        assert_eq!(state.batch_turn(start + GAP), None);
    }

    #[test]
    fn a_batch_leaves_the_rest_of_the_budget_to_the_controls() {
        let mut state = State::default();
        let start = Instant::now();
        let mut now = start;
        for _ in 0..BATCH_SHARE {
            assert_eq!(state.batch_turn(now), None);
            now += GAP;
        }
        // The next batch write waits for the first to leave the span.
        assert_eq!(state.batch_turn(now), Some(WINDOW - (now - start)));
        // Controls are counted but never held back.
        state.note_write(now);
        assert_eq!(state.writes.len(), BATCH_SHARE + 1);
        // Without the control the first write leaving would have been room.
        assert_eq!(state.batch_turn(start + WINDOW), Some(GAP));
        assert_eq!(state.batch_turn(start + WINDOW + GAP), None);
    }

    #[test]
    fn controls_shrink_what_a_batch_may_take() {
        let mut state = State::default();
        let start = Instant::now();
        for _ in 0..BATCH_SHARE {
            state.note_write(start);
        }
        assert_eq!(state.batch_turn(start), Some(WINDOW));
        assert_eq!(state.batch_turn(start + WINDOW), None);
    }

    #[test]
    fn a_rate_limit_stops_batches_for_its_wait() {
        let mut state = State::default();
        let start = Instant::now();
        state.note_limited(start, LIMITED_PAUSE);
        // A shorter wait named later does not cut the pause short.
        state.note_limited(start, Duration::from_secs(1));
        assert_eq!(state.batch_turn(start), Some(LIMITED_PAUSE));
        assert_eq!(state.batch_turn(start + LIMITED_PAUSE), None);
        assert_eq!(state.paused_until, None);
    }
}
