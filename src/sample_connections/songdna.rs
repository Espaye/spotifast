//! SongDNA metadata on the existing Spotify session. Lists contain both
//! tracks and sample identities. Only the resolved track is playable.
use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Result, ensure};
use librespot_core::Session;
use librespot_protocol::extended_metadata::{BatchedEntityRequest, EntityRequest, ExtensionQuery};
use librespot_protocol::playlist4_external::{Item, SelectedListContent};
use protobuf::{CodedInputStream, EnumOrUnknown, Message as _};

use super::{ArtistLink, Connections, Contributor, Found, Query, Recording, images::Picture};

const IDENTITY: i32 = 178;
const VISUAL: i32 = 179;
const CREDITS: i32 = 232;

fn id<'a>(uri: &'a str, prefix: &str) -> Option<&'a str> {
    uri.strip_prefix(prefix)
        .filter(|s| s.len() == 22 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
}

// The pinned protocol doesn't yet name these traits. Read just the nested
// length-delimited fields used here, skipping other fields and wire types.
fn fields(bytes: &[u8], path: &[u32]) -> Result<Vec<Vec<u8>>> {
    let mut parts = vec![bytes.to_vec()];
    for &number in path {
        let mut next = Vec::new();
        for part in parts {
            let mut input = CodedInputStream::from_bytes(&part);
            while let Some(tag) = input.read_raw_tag_or_eof()? {
                if tag == (number << 3) | 2 {
                    next.push(input.read_bytes()?);
                } else {
                    protobuf::rt::skip_field_for_tag(tag, &mut input)?;
                }
            }
        }
        parts = next;
    }
    Ok(parts)
}

fn strings(bytes: &[u8], path: &[u32]) -> impl Iterator<Item = String> {
    fields(bytes, path)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|s| String::from_utf8(s).ok())
        .filter(|s| !s.is_empty())
}

fn credits(bytes: &[u8]) -> Result<Vec<Contributor>> {
    let mut result: Vec<Contributor> = Vec::new();
    for entry in fields(bytes, &[1])? {
        let Some(name) = strings(&entry, &[2]).next() else {
            continue;
        };
        let uri = strings(&entry, &[1])
            .find(|s| id(s, "spotify:artist:").is_some())
            .unwrap_or_else(|| format!("credit:{name}"));
        let index = result.iter().position(|c| c.id == uri).unwrap_or_else(|| {
            result.push(Contributor {
                name,
                id: uri,
                roles: Vec::new(),
            });
            result.len() - 1
        });
        let roles = &mut result[index].roles;
        for role in strings(&entry, &[3, 1]) {
            let role = role.to_lowercase();
            if !roles.contains(&role) {
                roles.push(role);
            }
        }
    }
    Ok(result)
}

fn picture(url: String, uri: &str) -> Picture {
    Picture {
        url,
        credit: "Spotify".into(),
        source: uri.to_owned(),
    }
}

fn recording(uri: &str, identity: &[u8], visual: &[u8]) -> Option<Recording> {
    let (title, track) = if id(uri, "spotify:sample:").is_some() {
        (
            strings(identity, &[4, 1]).next()?,
            strings(identity, &[4, 2]).next()?,
        )
    } else {
        (strings(identity, &[2]).next()?, uri.to_owned())
    };
    id(&track, "spotify:track:")?;
    let cover = strings(visual, &[1, 1, 1, 1])
        .filter(|url| url.starts_with("https://i.scdn.co/image/"))
        .last()
        .map(|url| picture(url, &track));
    // Keep each name paired with its own URI, even when a collaborator
    // has no artist page. A comma can be part of an artist's name.
    let artists: Vec<_> = fields(identity, &[5])
        .unwrap_or_default()
        .into_iter()
        .filter_map(|entry| {
            Some(ArtistLink {
                name: strings(&entry, &[1]).next()?,
                uri: strings(&entry, &[2]).find(|uri| id(uri, "spotify:artist:").is_some()),
            })
        })
        .collect();
    Some(Recording {
        id: uri.to_owned(),
        title,
        artist: artists
            .iter()
            .map(|artist| artist.name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        artists,
        disambiguation: String::new(),
        cover,
        spotify: Some(track),
        duration_ms: None,
        year: None,
    })
}

fn detail(item: &Item) -> String {
    let attr = |key: &str| {
        item.attributes
            .format_attributes
            .iter()
            .find(|a| a.key() == key)
            .map(|a| a.value())
            .filter(|v| !v.is_empty())
    };
    let time = |key: &str| {
        attr(key)?
            .parse::<u32>()
            .ok()
            .map(|s| format!("{}:{:02}", s / 60, s % 60))
    };
    let mut parts = Vec::new();
    if let Some(at) = time("sampling-track-start-seconds") {
        parts.push(match time("sampled-track-start-seconds") {
            Some(original) => format!("{at} ← {original}"),
            None => at,
        });
    }
    for key in ["sample-type", "cover-type", "musical-part-sampled"] {
        if let Some(value) = attr(key) {
            parts.push(value.to_owned());
        }
    }
    parts.join(" · ")
}

async fn list(session: &Session, kind: &str, track: &str) -> Result<SelectedListContent> {
    let path = format!("/playlist/v2/list/{kind}/{track}");
    let bytes = session
        .spclient()
        .request(&http::Method::GET, &path, None, None)
        .await?;
    Ok(SelectedListContent::parse_from_bytes(&bytes)?)
}

type Traits = HashMap<(String, i32), Vec<u8>>;

async fn metadata(session: &Session, uris: &[String], kinds: &[i32]) -> Result<Traits> {
    let mut request = BatchedEntityRequest::new();
    for uri in uris {
        request.entity_request.push(EntityRequest {
            entity_uri: uri.clone(),
            query: kinds
                .iter()
                .map(|&kind| ExtensionQuery {
                    extension_kind: EnumOrUnknown::from_i32(kind),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
    }
    let response = session.spclient().get_extended_metadata(request).await?;
    let mut result = HashMap::new();
    for array in &response.extended_metadata {
        if !matches!(array.header.provider_error_status, 0 | 200) {
            continue;
        }
        for row in &array.extension_data {
            if matches!(row.header.status_code, 0 | 200)
                && let Some(data) = row.extension_data.as_ref()
            {
                result.insert(
                    (row.entity_uri.clone(), array.extension_kind.value()),
                    data.value.clone(),
                );
            }
        }
    }
    Ok(result)
}

pub async fn fetch(session: &Session, query: &Query) -> Result<Found> {
    tokio::time::timeout(Duration::from_secs(15), load(session, query)).await?
}

async fn load(session: &Session, query: &Query) -> Result<Found> {
    let uri = query.uri().unwrap_or_default();
    let track = id(uri, "spotify:track:").ok_or_else(|| anyhow::anyhow!("Invalid track"))?;
    let root = [uri.to_owned()];
    let (used, by, covers, people) = tokio::join!(
        list(session, "track-samples", track),
        list(session, "track-sampled-in", track),
        list(session, "track-covers", track),
        metadata(session, &root, &[CREDITS]),
    );
    let lists = [used, by, covers];
    ensure!(lists.iter().any(Result::is_ok), "SongDNA unavailable");
    let mut incomplete = lists.iter().any(Result::is_err);
    let mut uris = Vec::new();
    for list in lists.iter().flatten() {
        for item in &list.contents.items {
            let uri = item.uri();
            if id(uri, "spotify:track:").is_some() || id(uri, "spotify:sample:").is_some() {
                uris.push(uri.to_owned());
            }
        }
    }
    uris.sort_unstable();
    uris.dedup();
    let mut traits = Traits::new();
    for chunk in uris.chunks(100) {
        if let Ok(rows) = metadata(session, chunk, &[IDENTITY, VISUAL]).await {
            traits.extend(rows);
        }
    }
    let mut resolve = |index: usize| {
        let mut rows = Vec::new();
        if let Ok(list) = &lists[index] {
            for item in &list.contents.items {
                let key = item.uri();
                let bytes = |kind| {
                    traits
                        .get(&(key.to_owned(), kind))
                        .map(Vec::as_slice)
                        .unwrap_or_default()
                };
                if let Some(mut found) = recording(key, bytes(IDENTITY), bytes(VISUAL)) {
                    found.disambiguation = detail(item);
                    rows.push(found);
                } else {
                    incomplete = true;
                }
            }
        }
        rows
    };
    let contributors = people
        .as_ref()
        .ok()
        .and_then(|data| data.get(&(uri.to_owned(), CREDITS)))
        .and_then(|data| credits(data).ok())
        .unwrap_or_default();
    let recording = match query {
        Query::Recording(row) => row.clone(),
        Query::Song {
            title,
            artist,
            duration_ms,
            cover,
            ..
        } => Recording {
            id: uri.to_owned(),
            title: title.clone(),
            artist: artist.clone(),
            artists: query.artists().to_vec(),
            duration_ms: Some(*duration_ms),
            spotify: Some(uri.to_owned()),
            cover: cover.clone().map(|url| picture(url, uri)),
            year: None,
            disambiguation: String::new(),
        },
    };
    Ok(Found::Connections(Box::new(Connections {
        recording,
        contributors,
        samples_from: resolve(0),
        sampled_by: resolve(1),
        covers: resolve(2),
        work: None,
        searching: false,
        incomplete: incomplete || people.is_err(),
        detailed: false,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(n: u8, value: &[u8]) -> Vec<u8> {
        assert!(value.len() < 128);
        [&[n << 3 | 2, value.len() as u8][..], value].concat()
    }

    #[test]
    fn sample_identity_points_to_the_original_not_the_sample_uri() {
        let uri = "spotify:track:66TDFKCZpMRfLcgJpa15xq";
        let title = [field(1, b"Hier encore"), field(2, uri.as_bytes())].concat();
        let artist = "spotify:artist:2hgP9Ap2tc10R5jrQaEpMT";
        let credit = [field(1, b"Charles Aznavour"), field(2, artist.as_bytes())].concat();
        let data = [field(4, &title), field(5, &credit)].concat();
        let art = field(
            1,
            &field(1, &field(1, &field(1, b"https://i.scdn.co/image/cover"))),
        );
        let song = recording("spotify:sample:0vhJPkxuZqBtEvQJuZ785P", &data, &art).unwrap();
        assert_eq!(song.title, "Hier encore");
        assert_eq!(song.artist, "Charles Aznavour");
        assert_eq!(song.artists[0].uri.as_deref(), Some(artist));
        assert_eq!(song.spotify.as_deref(), Some(uri));
        assert!(song.cover.is_some());
        assert!(recording(uri, &data, &art).is_none());
    }

    #[test]
    fn a_missing_artist_link_never_borrows_the_next_credit() {
        let uri = "spotify:track:5ChkMS8OtdzJeqyybCc9R5";
        let artist = "spotify:artist:3fMbdgg4jU18AjLCKBhRSm";
        let identity = [
            field(2, b"Song"),
            field(5, &field(1, b"First, Jr.")),
            field(
                5,
                &[field(1, b"Second"), field(2, artist.as_bytes())].concat(),
            ),
            field(5, &[field(1, b"Last"), field(2, uri.as_bytes())].concat()),
        ]
        .concat();
        let song = recording(uri, &identity, &[]).unwrap();
        assert_eq!(song.artist, "First, Jr., Second, Last");
        assert_eq!(song.artists.len(), 3);
        assert!(song.artists[0].uri.is_none());
        assert_eq!(song.artists[1].uri.as_deref(), Some(artist));
        assert!(song.artists[2].uri.is_none());
    }

    #[test]
    fn a_track_is_its_own_link_and_an_artist_can_have_several_roles() {
        let uri = "spotify:track:5ChkMS8OtdzJeqyybCc9R5";
        let song = recording(uri, &field(2, b"Billie Jean"), &[]).unwrap();
        assert_eq!(song.spotify.as_deref(), Some(uri));
        let role = |name| {
            field(
                1,
                &[field(2, b"Artist"), field(3, &field(1, name))].concat(),
            )
        };
        let people = credits(&[role(b"Composer"), role(b"Producer")].concat()).unwrap();
        assert_eq!(people.len(), 1);
        assert_eq!(people[0].roles, ["composer", "producer"]);
    }
}
