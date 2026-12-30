"""Capture-only demo data for the sorting pull request (#1499), applied the
same way to the baseline and the candidate.

Usage: python3 patch_titles.py APP_DIR

Adds two surfaces: `title-sort` (12 songs, compact rows with `title-rows`)
and `title-sort-short` (5 songs for a small window). Both sort the playlist
by Title and the library by Name."""
import sys

path = sys.argv[1] + "/src/demo.rs"
text = open(path, encoding="utf-8", newline="").read().replace("\r\n", "\n")
anchor = '            "sorted" => {\n'
assert text.count(anchor) == 1
surface = '''            "title-rows" => app.settings.tracklist_compact = true,
            "title-sort" | "title-sort-short" => {
                let titles: &[&str] = if surface == "title-sort" {
                    &[
                        "Track 10", "Ñandú", "Ёлка", "Echo", "\\u{2060}Aurora", "Track 2",
                        "Яблоко", "Nube", "(Don't) Stop", "Élan", "Zebra", "Ель",
                    ]
                } else {
                    &["Track 10", "Zebra", "Élan", "Track 2", "\\u{2060}Aurora"]
                };
                if let Some(shown) = app.playlist_pages.get_mut("pl1") {
                    let mut rows = shown.items.items.clone();
                    rows.truncate(titles.len());
                    for (index, (row, title)) in rows.iter_mut().zip(titles).enumerate() {
                        let mut song = track(20 + index);
                        song.name = (*title).to_string();
                        row.item = Some(PlayableItem::Track(song));
                    }
                    if let Loadable::Loaded(playlist) = &mut shown.playlist {
                        playlist.tracks = Some(TrackCount {
                            total: titles.len() as u32,
                        });
                    }
                    shown.items = PagedList::default();
                    shown.items.absorb(0, self::page(rows));
                }
                app.table_sorts.insert(
                    Page::Playlist("pl1".into()),
                    crate::model::TableSort {
                        column: crate::model::SortColumn::Title,
                        ascending: true,
                    },
                );
                app.library.playlists = Loadable::Loaded(
                    [
                        "Discover Weekly", "Late night focus", "Mix 10", "Weekend",
                        "Été 2026", "Mix 2",
                    ]
                    .iter()
                    .enumerate()
                    .map(|(index, name)| {
                        let mut listed = playlist(index);
                        listed.name = (*name).to_string();
                        listed
                    })
                    .collect(),
                );
                app.settings.library_sort.insert(
                    crate::settings::LibraryShelf::Playlists,
                    crate::settings::LibrarySort::Name,
                );
            }
'''
text = text.replace(anchor, surface + anchor)
open(path, "w", encoding="utf-8", newline="\n").write(text)
print("title sort surfaces added")
