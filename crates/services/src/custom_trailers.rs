//! Per-game custom Big Picture preview trailer overrides persisted under
//! `<config>/bigpicture/custom-trailers.json`, plus candidate discovery
//! (Steam Store trailers, IGDB videos, and YouTube trailer search).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;
use irori_core::{GameId, Paths, Runner};
use serde::{Deserialize, Serialize};

use crate::Backend;

static REVISION: AtomicU64 = AtomicU64::new(1);

/// Monotonic revision bumped whenever a custom trailer is saved or cleared so
/// Big Picture immediately drops stale cached preview URLs.
pub fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomTrailer {
    pub label: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub youtube_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrailerCandidate {
    pub label: String,
    pub source: String,
    pub detail: String,
    pub youtube_id: Option<String>,
    pub direct_url: Option<String>,
    pub watch_url: String,
}

impl TrailerCandidate {
    pub fn into_custom(self) -> CustomTrailer {
        CustomTrailer {
            label: self.label,
            source: self.source,
            youtube_id: self.youtube_id,
            direct_url: self.direct_url,
        }
    }
}

fn store_path() -> PathBuf {
    Paths::get().config.join("bigpicture").join("custom-trailers.json")
}

fn load_map() -> BTreeMap<String, CustomTrailer> {
    let path = store_path();
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn load_custom_trailer(game_key: &str) -> Option<CustomTrailer> {
    load_map().remove(game_key)
}

pub fn save_custom_trailer(game_key: &str, trailer: Option<CustomTrailer>) -> Result<()> {
    let mut map = load_map();
    match trailer {
        Some(t) => {
            map.insert(game_key.to_owned(), t);
        }
        None => {
            map.remove(game_key);
        }
    }
    let path = store_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(&map)?;
    std::fs::write(&path, json)?;
    REVISION.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

/// Parse a user-pasted YouTube URL, YouTube video ID, or direct HTTPS video URL.
pub fn parse_manual_input(input: &str) -> Option<CustomTrailer> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(vid) = irori_media_hls::ytdlp::extract_youtube_id(trimmed) {
        return Some(CustomTrailer {
            label: format!("YouTube ({vid})"),
            source: "YouTube".into(),
            youtube_id: Some(vid),
            direct_url: None,
        });
    }
    if trimmed.starts_with("https://") {
        return Some(CustomTrailer {
            label: "Custom HTTPS URL".into(),
            source: "Custom".into(),
            youtube_id: None,
            direct_url: Some(trimmed.to_owned()),
        });
    }
    None
}

impl Backend {
    /// Gather selectable trailer candidates for `id` across Steam, IGDB, and
    /// YouTube (`custom_query` overrides the default `"<title> official trailer"`
    /// YouTube search).
    pub async fn trailer_candidates(
        &self,
        id: &GameId,
        custom_query: Option<&str>,
    ) -> Vec<TrailerCandidate> {
        let Some(game) = self.library().get(id).cloned() else {
            return Vec::new();
        };
        let search_query = custom_query
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{} official trailer", game.title));

        // Ensure yt-dlp is available for YouTube search results.
        if !irori_media_hls::ytdlp::is_available().await {
            let cancel = irori_core::process::CancellationToken::new();
            let _ = self.install_ytdlp(cancel).await;
        }

        let steam_fut = async {
            let mut out = Vec::new();
            let app = if id.runner == Runner::Steam {
                id.app_name.parse::<u32>().ok()
            } else {
                self.steam_link(&game).app_id()
            };
            if let Some(app_id) = app {
                let lang = irori_steam_api::achievements::steam_language(
                    &self.settings.app().ui_language,
                );
                if let Ok(Some(page)) = self.steam_page_videos(app_id, lang).await {
                    for (ix, (name, url)) in page.into_iter().enumerate() {
                        let label = if name.trim().is_empty() {
                            format!("Steam Trailer #{}", ix + 1)
                        } else {
                            name
                        };
                        out.push(TrailerCandidate {
                            label,
                            source: "Steam".into(),
                            detail: format!("Steam App {app_id}"),
                            youtube_id: None,
                            direct_url: Some(url),
                            watch_url: format!("https://store.steampowered.com/app/{app_id}/"),
                        });
                    }
                }
            }
            out
        };

        let igdb_fut = async {
            let mut out = Vec::new();
            if let Some(client) = self.igdb_enabled_client().await
                && let Ok(Some(igdb_game)) = self.igdb_game(&game).await
                && let Ok(videos) = client.game_videos_named(igdb_game.id).await
            {
                for (vid, name) in videos {
                    out.push(TrailerCandidate {
                        label: name,
                        source: "IGDB".into(),
                        detail: format!("youtu.be/{vid}"),
                        youtube_id: Some(vid.clone()),
                        direct_url: None,
                        watch_url: format!("https://www.youtube.com/watch?v={vid}"),
                    });
                }
            }
            out
        };

        let yt_fut = async {
            let mut out = Vec::new();
            if let Ok(hits) =
                irori_media_hls::ytdlp::search_youtube_trailers(&search_query, 6).await
            {
                for hit in hits {
                    let detail = match (hit.channel.is_empty(), hit.duration.is_empty()) {
                        (false, false) => format!("{} · {}", hit.channel, hit.duration),
                        (false, true) => hit.channel,
                        (true, false) => hit.duration,
                        (true, true) => format!("youtu.be/{}", hit.id),
                    };
                    out.push(TrailerCandidate {
                        label: hit.title,
                        source: "YouTube".into(),
                        detail,
                        youtube_id: Some(hit.id.clone()),
                        direct_url: None,
                        watch_url: format!("https://www.youtube.com/watch?v={}", hit.id),
                    });
                }
            }
            out
        };

        let (steam, igdb, yt) = futures::join!(steam_fut, igdb_fut, yt_fut);
        let mut all = Vec::new();
        let mut seen_yt = std::collections::HashSet::new();
        for c in steam.into_iter().chain(igdb).chain(yt) {
            if let Some(ref vid) = c.youtube_id
                && !seen_yt.insert(vid.clone())
            {
                continue;
            }
            all.push(c);
        }
        all
    }
}
