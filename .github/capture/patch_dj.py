"""Capture-only demo states for DJ. Usage: python3 patch_dj.py APP_DIR

Both sides get the same playback: DJ's playlist on the sample speaker, and for
dj-talking an answer that names no item, as the Web API gives while DJ talks."""
import os
import sys

path = os.path.join(sys.argv[1], "src", "demo.rs")
text = open(path, encoding="utf-8", newline="").read().replace("\r\n", "\n")
if "fn play_dj(" in text:
    start = text.index("        remote.state.item = Some(PlayableItem::Track(Track {\n            uri: \"spotify:media:demo\"")
    end = text.index("        remote.state.progress_ms = Some(2_000);", start)
    text = text[:start] + "        remote.state.item = None;\n" + text[end:]
    # Spotify's own cover and description instead of the sample photo.
    cover = "    card.images = image(390);\n"
    assert text.count(cover) == 1
    text = text.replace(cover, '''    card.images = vec![Image {
        url: "https://lexicon-assets.spotifycdn.com/DJ-Beta-CoverArt-300.jpg".into(),
        width: Some(300),
        height: Some(300),
    }];
    card.description = Some("All kinds of music, picked by your own AI DJ.".into());
''')
else:
    arm = '            "soloist-audio" => {\n'
    assert text.count(arm) == 1
    text = text.replace(arm, '''            "dj" | "dj-talking" => {
                if let Some(remote) = &mut app.remote {
                    remote.state.context = Some(Context {
                        uri: "spotify:playlist:37i9dQZF1EYkqdzj48dyYq".into(),
                        kind: "playlist".into(),
                    });
                    remote.state.shuffle_state = false;
                    if surface == "dj-talking" {
                        app.resume_track =
                            remote.state.item.take().map(|item| item.uri().to_string());
                        remote.state.progress_ms = Some(2_000);
                    }
                }
            }
''' + arm)
open(path, "w", encoding="utf-8", newline="\n").write(text)
print("DJ states patched")
