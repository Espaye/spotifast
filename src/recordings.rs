//! Tells releases of one recording from different songs.
//!
//! Spotify files one recording under several track ids: the single, the
//! album, the compilation. The recording code (ISRC) ties them together, but
//! it is missing from some answers, is written in more than one way, and is
//! now and then filed under a different song altogether.

use std::collections::{HashMap, HashSet};

use crate::api::models::{PlayableItem, PlaylistDuplicates, Track};

/// The furthest two releases of one recording lie apart in length: the
/// silence at either end differs, the music does not.
const SAME_RECORDING_MS: u32 = 5_000;
/// The furthest a song with the same title and main artist may lie from
/// another to pass for the same one when nothing else ties them.
const SIMILAR_MS: u32 = 2_000;

/// A title without what releases of one recording word differently: case,
/// accents, punctuation, brackets, what follows a dash, and the guests.
/// Different songs can share it, so it only picks what is worth looking up.
pub(crate) fn loose_title(title: &str) -> String {
    let lower = title.to_lowercase();
    let mut depth = 0_u32;
    let mut bare = String::with_capacity(lower.len());
    for c in lower.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => bare.push(c),
            _ => {}
        }
    }
    let head = bare
        .split(" - ")
        .next()
        .and_then(|head| head.split(" \u{2013} ").next())
        .unwrap_or_default();
    let head = crate::lyrics::normalize(head);
    let mut loose = String::with_capacity(head.len());
    for word in head.split(' ') {
        if !loose.is_empty() {
            if matches!(word, "feat" | "ft" | "featuring") {
                break;
            }
            loose.push(' ');
        }
        loose.push_str(word);
    }
    if !loose.is_empty() {
        return loose;
    }
    let whole = crate::lyrics::normalize(&lower);
    if whole.is_empty() {
        lower.trim().to_owned()
    } else {
        whole
    }
}

/// What a release says of itself besides its recording code.
#[derive(Clone, Debug, Default)]
pub(crate) struct Release {
    /// In lower case.
    name: String,
    duration_ms: u32,
    /// The credited artists' ids and lower-case names, either one empty when
    /// unknown.
    artists: Vec<(String, String)>,
}

impl Release {
    pub(crate) fn of(track: &Track) -> Self {
        Self {
            name: track.name.to_lowercase(),
            duration_ms: track.duration_ms,
            artists: track
                .artists
                .iter()
                .map(|artist| {
                    (
                        artist.id.clone().unwrap_or_default(),
                        artist.name.to_lowercase(),
                    )
                })
                .filter(|(id, name)| !id.is_empty() || !name.is_empty())
                .collect(),
        }
    }

    fn shares_artist(&self, other: &Self) -> bool {
        self.artists.iter().any(|(id, name)| {
            other.artists.iter().any(|(other_id, other_name)| {
                (!id.is_empty() && id == other_id) || (!name.is_empty() && name == other_name)
            })
        })
    }

    /// Whether two releases under one recording code can be one recording:
    /// they share an artist and are about as long. What either of them does
    /// not say speaks against nothing.
    pub(crate) fn fits(&self, other: &Self) -> bool {
        (self.artists.is_empty() || other.artists.is_empty() || self.shares_artist(other))
            && (self.duration_ms == 0
                || other.duration_ms == 0
                || self.duration_ms.abs_diff(other.duration_ms) <= SAME_RECORDING_MS)
    }

    /// Whether a release with the same loose title is worth asking Spotify
    /// about. Only its answer can say they are one recording.
    pub(crate) fn may_be(&self, other: &Self) -> bool {
        self.duration_ms > 0
            && other.duration_ms > 0
            && self.duration_ms.abs_diff(other.duration_ms) <= SAME_RECORDING_MS
            && self.shares_artist(other)
    }

    /// Whether a listener would take the two for the same song, though
    /// nothing ties them: same title and main artist, about as long.
    pub(crate) fn similar(&self, other: &Self) -> bool {
        !self.name.is_empty()
            && self.name == other.name
            && self.duration_ms > 0
            && other.duration_ms > 0
            && self.duration_ms.abs_diff(other.duration_ms) <= SIMILAR_MS
            && self
                .main_artist()
                .is_some_and(|artist| other.main_artist() == Some(artist))
    }

    fn main_artist(&self) -> Option<&str> {
        let (id, _) = self.artists.first()?;
        (!id.is_empty()).then_some(id.as_str())
    }

    /// Takes over what this release did not say.
    fn fill_from(&mut self, other: Self) {
        if self.duration_ms == 0 {
            self.duration_ms = other.duration_ms;
        }
        if self.artists.is_empty() {
            self.artists = other.artists;
        }
    }
}

/// The key `track` is filed under among `recordings`, which hold a release of
/// each: its recording code, or a numbered variant of it when a different
/// song has taken the code.
pub(crate) fn recording_key(
    recordings: &mut HashMap<String, Release>,
    track: &Track,
) -> Option<String> {
    let base = track.recording_key()?;
    let release = Release::of(track);
    let mut key = base.clone();
    for variant in 2.. {
        match recordings.get_mut(&key) {
            None => {
                recordings.insert(key.clone(), release);
                break;
            }
            Some(held) if held.fits(&release) => {
                held.fill_from(release);
                break;
            }
            Some(_) => key = format!("{base}#{variant}"),
        }
    }
    Some(key)
}

/// The key `recording_key` would file `track` under, if a release of the same
/// recording is known.
pub(crate) fn known_key(recordings: &HashMap<String, Release>, track: &Track) -> Option<String> {
    let base = track.recording_key()?;
    let release = Release::of(track);
    let mut key = base.clone();
    for variant in 2.. {
        if recordings.get(&key)?.fits(&release) {
            return Some(key);
        }
        key = format!("{base}#{variant}");
    }
    None
}

/// The rows whose song is among `rows` more than once: under one id, as two
/// releases of one recording, or as two songs a listener would take for the
/// same. Copies stand together, where the first of them does. `key_of` names
/// a song's recording, when it is known.
pub(crate) fn duplicates_among<'a>(
    rows: &[&PlayableItem],
    key_of: impl Fn(&str) -> Option<&'a str>,
) -> Vec<usize> {
    fn first_of(groups: &mut [usize], mut row: usize) -> usize {
        while groups[row] != row {
            groups[row] = groups[groups[row]];
            row = groups[row];
        }
        row
    }
    fn join(groups: &mut [usize], left: usize, right: usize) {
        let (left, right) = (first_of(groups, left), first_of(groups, right));
        groups[left.max(right)] = left.min(right);
    }
    let mut groups: Vec<usize> = (0..rows.len()).collect();
    let mut keys: HashMap<&str, usize> = HashMap::new();
    let mut titles: HashMap<String, Vec<(usize, Release)>> = HashMap::new();
    for (row, item) in rows.iter().enumerate() {
        let uri = item.uri();
        if uri.is_empty() {
            continue;
        }
        let first = *keys.entry(uri).or_insert(row);
        if first != row {
            join(&mut groups, first, row);
            continue;
        }
        if let Some(key) = key_of(uri) {
            let first = *keys.entry(key).or_insert(row);
            join(&mut groups, first, row);
        }
        if let PlayableItem::Track(track) = item {
            let release = Release::of(track);
            let alike = titles.entry(loose_title(&track.name)).or_default();
            for (other, held) in alike.iter() {
                if held.similar(&release) {
                    join(&mut groups, *other, row);
                }
            }
            alike.push((row, release));
        }
    }
    let mut copies: Vec<Vec<usize>> = vec![Vec::new(); rows.len()];
    for row in 0..rows.len() {
        copies[first_of(&mut groups, row)].push(row);
    }
    copies
        .into_iter()
        .filter(|copies| copies.len() > 1)
        .flatten()
        .collect()
}

/// Songs in one selection that repeat another.
#[derive(Debug, Default)]
pub(crate) struct Repeats {
    /// Releases of a recording that an earlier song of the selection is
    /// another release of, by URI.
    pub(crate) uris: Vec<String>,
    /// Songs that may be a release of an earlier one, which only Spotify can
    /// say: the earlier song's place and the later one's.
    pub(crate) unsure: Vec<(usize, usize)>,
}

/// Finds the songs in `items` that are another release of an earlier one.
/// The same id twice is a choice, and counts as no repeat.
pub(crate) fn repeats_in(items: &[PlayableItem]) -> Repeats {
    let mut repeats = Repeats::default();
    if items.len() < 2 {
        return repeats;
    }
    let mut seen = HashSet::new();
    let mut codes: HashMap<String, Vec<usize>> = HashMap::new();
    let mut titles: HashMap<String, Vec<usize>> = HashMap::new();
    let mut kept: HashMap<usize, (Release, bool)> = HashMap::new();
    for (index, item) in items.iter().enumerate() {
        let PlayableItem::Track(track) = item else {
            continue;
        };
        if !track.uri.starts_with("spotify:track:") || !seen.insert(track.uri.as_str()) {
            continue;
        }
        let release = Release::of(track);
        let code = track.recording_code();
        let held = |at: &usize| kept.get(at).map(|(release, _)| release);
        if let Some(code) = &code
            && codes.get(code).is_some_and(|earlier| {
                earlier
                    .iter()
                    .filter_map(held)
                    .any(|earlier| earlier.fits(&release))
            })
        {
            repeats.uris.push(track.uri.clone());
            continue;
        }
        let title = loose_title(&track.name);
        for earlier in titles.get(&title).into_iter().flatten() {
            if let Some((other, coded)) = kept.get(earlier)
                && !(*coded && code.is_some())
                && other.may_be(&release)
            {
                repeats.unsure.push((*earlier, index));
            }
        }
        kept.insert(index, (release, code.is_some()));
        titles.entry(title).or_default().push(index);
        if let Some(code) = code {
            codes.entry(code).or_default().push(index);
        }
    }
    repeats
}

/// Looks for the songs of one selection among a playlist's rows, taken in
/// one at a time.
pub(crate) struct DuplicateScan<'a> {
    items: &'a [PlayableItem],
    releases: Vec<Option<Release>>,
    uris: HashMap<String, Vec<usize>>,
    codes: HashMap<String, Vec<usize>>,
    titles: HashMap<String, Vec<usize>>,
    found: Vec<bool>,
    similar: Vec<bool>,
}

impl<'a> DuplicateScan<'a> {
    /// `known_uris` holds other releases already known of each song.
    pub(crate) fn new(
        items: &'a [PlayableItem],
        known_uris: &HashMap<String, HashSet<String>>,
    ) -> Self {
        let mut scan = Self {
            items,
            releases: Vec::with_capacity(items.len()),
            uris: HashMap::new(),
            codes: HashMap::new(),
            titles: HashMap::new(),
            found: vec![false; items.len()],
            similar: vec![false; items.len()],
        };
        for (index, item) in items.iter().enumerate() {
            let known = known_uris.get(item.uri()).into_iter().flatten().cloned();
            for uri in item.spotify_uris().chain(known) {
                scan.uris.entry(uri).or_default().push(index);
            }
            let PlayableItem::Track(track) = item else {
                scan.releases.push(None);
                continue;
            };
            scan.releases.push(Some(Release::of(track)));
            if let Some(code) = track.recording_code() {
                scan.codes.entry(code).or_default().push(index);
            }
            if track.uri.starts_with("spotify:track:") {
                let title = loose_title(&track.name);
                scan.titles.entry(title).or_default().push(index);
            }
        }
        scan
    }

    /// Takes in one row of the playlist. Returns the places of the songs it
    /// may be a release of, which only Spotify can say.
    pub(crate) fn take(&mut self, row: &PlayableItem) -> Vec<usize> {
        for uri in row.spotify_uris() {
            for index in self.uris.get(&uri).into_iter().flatten() {
                self.found[*index] = true;
            }
        }
        let PlayableItem::Track(track) = row else {
            return Vec::new();
        };
        let release = Release::of(track);
        let code = track.recording_code();
        let held = |index: usize| self.releases[index].as_ref();
        if let Some(code) = &code {
            for index in self.codes.get(code).into_iter().flatten() {
                if held(*index).is_some_and(|held| held.fits(&release)) {
                    self.found[*index] = true;
                }
            }
        }
        if !track.uri.starts_with("spotify:track:") {
            return Vec::new();
        }
        let mut unsure = Vec::new();
        let title = loose_title(&track.name);
        for &index in self.titles.get(&title).into_iter().flatten() {
            let (Some(held), PlayableItem::Track(item)) = (held(index), &self.items[index]) else {
                continue;
            };
            if self.found[index] {
                continue;
            }
            if held.similar(&release) {
                self.similar[index] = true;
            }
            if (code.is_none() || item.recording_code().is_none()) && held.may_be(&release) {
                unsure.push(index);
            }
        }
        unsure
    }

    /// Spotify named the song at `index` and a row one recording.
    pub(crate) fn confirm(&mut self, index: usize) {
        self.found[index] = true;
    }

    pub(crate) fn found(&self, index: usize) -> bool {
        self.found[index]
    }

    pub(crate) fn all_found(&self) -> bool {
        self.found.iter().all(|found| *found)
    }

    /// The answer, with the selection's own `repeated` songs left to those
    /// the playlist does not hold.
    pub(crate) fn finish(self, repeated: Vec<String>, unchecked: bool) -> PlaylistDuplicates {
        let mut result = PlaylistDuplicates {
            unchecked,
            ..PlaylistDuplicates::default()
        };
        for ((item, confirmed), similar) in self.items.iter().zip(self.found).zip(self.similar) {
            if confirmed {
                result.confirmed.push(item.uri().to_owned());
            } else if similar {
                result.similar.push(item.uri().to_owned());
            }
        }
        result.add_repeated(repeated);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::{ArtistRef, ExternalIds};

    fn track(uri: &str, name: &str, artist: &str, duration_ms: u32, isrc: &str) -> Track {
        Track {
            uri: format!("spotify:track:{uri}"),
            name: name.into(),
            duration_ms,
            artists: vec![ArtistRef {
                id: Some(artist.to_lowercase()),
                name: artist.into(),
                uri: None,
            }],
            external_ids: ExternalIds {
                isrc: (!isrc.is_empty()).then(|| isrc.into()),
            },
            ..Track::default()
        }
    }

    fn items(tracks: Vec<Track>) -> Vec<PlayableItem> {
        tracks.into_iter().map(PlayableItem::Track).collect()
    }

    #[test]
    fn loose_titles_drop_what_releases_word_differently() {
        for (left, right) in [
            ("Break Free", "Break Free (feat. Zedd)"),
            ("Cupid - Twin Ver.", "Cupid \u{2013} Twin Version"),
            ("D\u{e9}j\u{e0} Vu", "deja vu ft. Somebody"),
            (
                "Don\u{2019}t Stop [Remastered]",
                "Don't Stop - 2004 Remaster",
            ),
        ] {
            assert_eq!(loose_title(left), loose_title(right), "{left} / {right}");
        }
        assert_ne!(loose_title("With You"), loose_title("Without You"));
        assert_eq!(loose_title("(Intro)"), "intro", "never an empty title");
        assert_eq!(loose_title("???"), "???");
        assert_eq!(loose_title("Ft. Worth"), "ft worth");
    }

    /// The same code, artist and length are one recording whatever the
    /// titles say. A code Spotify filed under another song is not.
    #[test]
    fn a_shared_code_needs_a_shared_artist_and_length() {
        let single = track("a", "Break Free", "Ariana Grande", 214_840, "USUM71409719");
        let album = track(
            "b",
            "Break Free (feat. Zedd)",
            "Ariana Grande",
            216_653,
            "x",
        );
        let other_artist = track("c", "Break Free", "Somebody", 214_840, "x");
        let longer = track("d", "Break Free", "Ariana Grande", 219_841, "x");
        let single = Release::of(&single);
        assert!(single.fits(&Release::of(&album)));
        assert!(!single.fits(&Release::of(&other_artist)));
        assert!(!single.fits(&Release::of(&longer)));
        assert!(single.fits(&Release::default()), "unknown details");
    }

    #[test]
    fn a_code_taken_by_another_song_gets_a_key_of_its_own() {
        let mut recordings = HashMap::new();
        let mut key = |track: &Track| recording_key(&mut recordings, track).unwrap();
        let first = key(&track("a", "One", "Left", 200_000, "GB-ABC-12-34567"));
        assert_eq!(first, "isrc:GBABC1234567");
        assert_eq!(
            key(&track("b", "Uno", "Left", 203_000, "gbabc1234567")),
            first
        );
        let other = key(&track("c", "Two", "Right", 200_000, "GBABC1234567"));
        assert_ne!(other, first);
        assert_eq!(
            key(&track("d", "Two", "Right", 201_000, "GBABC1234567")),
            other
        );
        assert_eq!(
            key(&track("a", "One", "Left", 200_000, "GBABC1234567")),
            first
        );
    }

    #[test]
    fn a_scan_finds_another_wording_by_its_code_and_asks_when_the_code_is_missing() {
        let wanted = items(vec![track(
            "a",
            "Break Free",
            "Ariana Grande",
            214_840,
            "USUM71409719",
        )]);
        let row = |isrc: &str| {
            PlayableItem::Track(track(
                "b",
                "Break Free (feat. Zedd)",
                "Ariana Grande",
                216_653,
                isrc,
            ))
        };
        let mut scan = DuplicateScan::new(&wanted, &HashMap::new());
        assert!(scan.take(&row("us-um7-14-09719")).is_empty());
        assert!(scan.all_found());

        let mut scan = DuplicateScan::new(&wanted, &HashMap::new());
        assert_eq!(scan.take(&row("")), [0]);
        assert!(!scan.all_found());
        scan.confirm(0);
        assert_eq!(
            scan.finish(Vec::new(), false).confirmed,
            ["spotify:track:a"]
        );
    }

    /// "Cheap Thrills" with and without Sean Paul: another code, thirteen
    /// seconds apart.
    #[test]
    fn a_different_version_is_neither_found_nor_asked_about() {
        let wanted = items(vec![track("a", "Cheap Thrills", "Sia", 211_666, "")]);
        let mut scan = DuplicateScan::new(&wanted, &HashMap::new());
        let row = track("b", "Cheap Thrills (feat. Sean Paul)", "Sia", 224_813, "X");
        assert!(scan.take(&PlayableItem::Track(row)).is_empty());
        assert!(scan.finish(Vec::new(), false).is_empty());
    }

    /// Copies far apart in a list stand together, and a different song that
    /// only shares the title is left out.
    #[test]
    fn duplicates_stand_together_in_the_order_of_their_first_copies() {
        let rows = items(vec![
            track("a", "Alone", "Left", 200_000, ""),
            track("b", "Break Free", "Ariana Grande", 214_840, ""),
            track("c", "Cupid", "Fifty", 174_253, ""),
            track("d", "Alone", "Right", 200_000, ""),
            track("e", "Cupid", "Fifty", 173_462, ""),
            track("f", "Break Free (feat. Zedd)", "Ariana Grande", 216_653, ""),
            track("c", "Cupid", "Fifty", 174_253, ""),
        ]);
        let rows: Vec<&PlayableItem> = rows.iter().collect();
        let key_of = |uri: &str| {
            ["spotify:track:b", "spotify:track:f"]
                .contains(&uri)
                .then_some("isrc:USUM71409719")
        };
        assert_eq!(duplicates_among(&rows, key_of), [1, 5, 2, 4, 6]);
        assert!(duplicates_among(&rows[..2], key_of).is_empty());
    }

    #[test]
    fn a_selection_repeats_only_another_release() {
        let code = "USUM71409719";
        let single = track("a", "Break Free", "Ariana Grande", 214_840, code);
        let album = track(
            "b",
            "Break Free (feat. Zedd)",
            "Ariana Grande",
            216_653,
            code,
        );
        let uncoded = track("c", "Break Free", "Ariana Grande", 214_900, "");
        let repeats = repeats_in(&items(vec![single.clone(), single.clone()]));
        assert!(repeats.uris.is_empty(), "the same id twice is a choice");
        let repeats = repeats_in(&items(vec![single.clone(), album.clone(), single.clone()]));
        assert_eq!(repeats.uris, [album.uri]);
        assert!(repeats.unsure.is_empty());
        let repeats = repeats_in(&items(vec![single, uncoded]));
        assert!(repeats.uris.is_empty());
        assert_eq!(repeats.unsure, [(0, 1)]);
    }
}
