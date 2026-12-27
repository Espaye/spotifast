"""Capture-only demo changes for the card row, lyrics, spinner and picker
pull requests, applied the same way to the baseline and each candidate.

Usage: python3 patch_dec27.py APP_DIR

- Lyrics with letters that touch (tt, ft, ff).
- More playlists, so the playlist picker scrolls.
- CAPTURE_ANSWER_MS: the demo's speaker answers a press after that many
  milliseconds. Without it the demo never answers."""
import os
import sys

root = sys.argv[1]


def edit(name, swaps):
    path = os.path.join(root, "src", name)
    text = open(path, encoding="utf-8", newline="").read().replace("\r\n", "\n")
    for old, new, count in swaps:
        assert text.count(old) == count, (name, text.count(old), old)
        text = text.replace(old, new)
    open(path, "w", encoding="utf-8", newline="\n").write(text)


edit("demo.rs", [
    (">window ", ">little ", 1),
    (">holding ", ">throttle ", 1),
    (">markers ", ">lifts ", 1),
    (">map ", ">letter ", 1),
    # The quiet lines on show at the demo's place in the song.
    (">cold ", ">little ", 1),
    (">gear ", ">throttle ", 1),
    (">past ", ">lifts ", 1),
    (">nowhere ", ">nothing ", 2),
    (">rather ", ">better ", 2),
    ("    \"Road trip\",\n    \"Kitchen jams\",\n];", "    \"Road trip\",\n    \"Kitchen jams\",\n"
     + "".join("    \"%s\",\n" % name for name in [
         "Slow cooking", "Train window", "Summer 2019", "Piano and rain", "First coffee",
         "Garage band", "Old favourites", "Long drive north", "Weekend market", "Sing along",
     ]) + "];", 1),
])

edit("app.rs", [(
    "        self.tick_sleep_timer(Instant::now());\n        self.poll_custom_themes(ctx);\n",
    """        self.tick_sleep_timer(Instant::now());
        if let Some(after) = std::env::var("CAPTURE_ANSWER_MS")
            .ok()
            .and_then(|ms| ms.parse::<u64>().ok())
            && let Some(asked) = self
                .pending_play_at
                .into_iter()
                .chain(self.intent_track.as_ref().map(|intent| intent.at))
                .chain(self.optimistic_playing.map(|(_, at)| at))
                .max()
        {
            let left = Duration::from_millis(after).saturating_sub(asked.elapsed());
            if left.is_zero() {
                let position = self.now_playing().map(|now| now.position_ms);
                let playing = self.optimistic_playing.take().map(|(playing, _)| playing);
                let song = self.intent_track.take().and_then(|intent| {
                    let id = intent.uri.rsplit(':').next()?.to_string();
                    self.track_cache.get(&id).cloned()
                });
                self.clear_play_pending();
                if let Some(remote) = &mut self.remote {
                    remote.received_at = Instant::now();
                    remote.state.progress_ms = position;
                    if let Some(playing) = playing {
                        remote.state.is_playing = playing;
                    }
                    if let Some(song) = song {
                        remote.state.item = Some(PlayableItem::Track(song));
                    }
                }
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(left);
            }
        }
        self.poll_custom_themes(ctx);
""", 1)])
print("demo patched")
