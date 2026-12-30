//! Diagnostic, read only: which list and metadata addresses Spotify answers
//! for a song's samples, run with the stored playback credential.
//!
//!   songdna_probe get:/playlist/v2/list/track-samples/<id> ext:227:<uri> ctx:<uri>

use std::time::Instant;

use http::Method;
use librespot_core::{Session, SessionConfig, SpotifyUri, cache::Cache};
use librespot_metadata::{Metadata as _, Track};
use librespot_protocol::extended_metadata::{BatchedEntityRequest, EntityRequest, ExtensionQuery};
use librespot_protocol::playlist4_external::SelectedListContent;
use protobuf::{EnumOrUnknown, Message as _};

fn main() -> anyhow::Result<()> {
    let dirs = spotifast::paths::AppDirs::discover().dirs;
    let cache = Cache::new::<&std::path::Path>(None, None, None, None)?.with_memory_credentials();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async move {
        let store = spotifast::credentials::Store::new(dirs);
        let loaded = store
            .lease(spotifast::credentials::Slot::Playback)
            .load()
            .await?;
        let Some(spotifast::credentials::Grant::Playback(credentials)) = loaded.grant else {
            anyhow::bail!("no stored playback sign-in in this profile");
        };
        let session = Session::new(SessionConfig::default(), Some(cache));
        session.connect(credentials, false).await?;
        println!("connected, country {}", session.country());
        for arg in std::env::args().skip(1) {
            println!("\n== {arg}");
            let start = Instant::now();
            let limit = std::time::Duration::from_secs(15);
            if tokio::time::timeout(limit, probe(&session, &arg, start)).await.is_err() {
                println!("no answer in 15 s");
            }
        }
        anyhow::Ok(())
    })
}

async fn probe(session: &Session, arg: &str, start: Instant) {
    let client = session.spclient();
    if let Some(path) = arg.strip_prefix("get:") {
        let answer = client.request(&Method::GET, path, None, None).await;
        println!("{} ms", start.elapsed().as_millis());
        match answer {
            Err(error) => println!("ERR {error}"),
            Ok(bytes) => show_list(session, &bytes).await,
        }
    } else if let Some(uri) = arg.strip_prefix("ctx:") {
        match client.get_context(uri).await {
            Err(error) => println!("ERR {error}"),
            Ok(context) => {
                println!("{} ms", start.elapsed().as_millis());
                for track in context.pages.iter().flat_map(|page| &page.tracks).take(10) {
                    println!("{} {:?}", track.uri(), track.metadata);
                }
            }
        }
    } else if let Some((kind, uri)) = arg
        .strip_prefix("ext:")
        .and_then(|rest| rest.split_once(':'))
        .and_then(|(kind, uri)| Some((kind.parse::<i32>().ok()?, uri)))
    {
        let mut request = BatchedEntityRequest::new();
        request.entity_request.push(EntityRequest {
            entity_uri: uri.into(),
            query: vec![ExtensionQuery {
                extension_kind: EnumOrUnknown::from_i32(kind),
                ..Default::default()
            }],
            ..Default::default()
        });
        match client.get_extended_metadata(request).await {
            Err(error) => println!("ERR {error}"),
            Ok(response) => {
                println!("{} ms", start.elapsed().as_millis());
                for array in &response.extended_metadata {
                    println!("provider status {}", array.header.provider_error_status);
                    for data in &array.extension_data {
                        println!("status {}", data.header.status_code);
                        if let Some(any) = data.extension_data.as_ref() {
                            println!("{} {} bytes", any.type_url, any.value.len());
                            println!("{}", String::from_utf8_lossy(&any.value).escape_debug());
                        }
                    }
                }
            }
        }
    } else {
        println!("unknown argument");
    }
}

async fn show_list(session: &Session, bytes: &[u8]) {
    let list = match SelectedListContent::parse_from_bytes(bytes) {
        Ok(list) => list,
        Err(error) => {
            let head = String::from_utf8_lossy(&bytes[..bytes.len().min(300)]);
            println!("{} bytes, not a list ({error}): {}", bytes.len(), head.escape_debug());
            return;
        }
    };
    println!("{} bytes, length {:?}", bytes.len(), list.length);
    for attribute in &list.attributes.format_attributes {
        println!("list {}={}", attribute.key(), attribute.value());
    }
    for item in list.contents.items.iter().take(8) {
        let name = match SpotifyUri::from_uri(item.uri()) {
            Ok(uri) => match Track::get(session, &uri).await {
                Ok(track) => format!(
                    "{} - {}",
                    track.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "),
                    track.name
                ),
                Err(error) => format!("({error})"),
            },
            Err(error) => format!("({error})"),
        };
        let attributes = item
            .attributes
            .format_attributes
            .iter()
            .map(|a| format!("{}={}", a.key(), a.value()))
            .collect::<Vec<_>>()
            .join("; ");
        println!("  {} | {name} | {attributes}", item.uri());
    }
}
