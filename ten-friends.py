# Capture only: the demo has five friends, too few to scroll the list.
import sys
path = sys.argv[1]
text = open(path, encoding="utf-8", newline="").read()
old = "app.friends = Loadable::Loaded(demo_friends());"
assert text.count(old) == 1
new = """let mut friends = demo_friends();
                let more = ["Noor", "Tom", "Ines", "Kai", "Mila"];
                for (mut friend, name) in demo_friends().into_iter().zip(more) {
                    friend.user_uri = format!("spotify:user:{name}");
                    friend.user_name = name.into();
                    friend.playing = false;
                    friend.timestamp_ms -= 9 * 86_400_000;
                    friends.push(friend);
                }
                app.friends = Loadable::Loaded(friends);"""
open(path, "w", encoding="utf-8", newline="").write(text.replace(old, new))
