//! Backloggd integration: live game verification/search via `autocomplete.json`,
//! local log/review persistence, Irori PlayStatus sync, and authenticated log push.

use std::collections::BTreeMap;
use std::path::PathBuf;

use irori_core::{GameId, Paths, util};
use serde::{Deserialize, Serialize};

use crate::PlayStatus;

/// Primary play-completion status in Backloggd's left status button.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackloggdPlayStatus {
    #[default]
    Completed,
    Played,
    Retired,
    Shelved,
    Abandoned,
}

impl BackloggdPlayStatus {
    pub const ALL: [Self; 5] = [
        Self::Completed,
        Self::Played,
        Self::Retired,
        Self::Shelved,
        Self::Abandoned,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Completed => "Completed",
            Self::Played => "Played",
            Self::Retired => "Retired",
            Self::Shelved => "Shelved",
            Self::Abandoned => "Abandoned",
        }
    }

    pub fn next(self) -> Self {
        let ix = Self::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Self::ALL[(ix + 1) % Self::ALL.len()]
    }

    fn as_form_value(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Played => "played",
            Self::Retired => "retired",
            Self::Shelved => "shelved",
            Self::Abandoned => "abandoned",
        }
    }
}

/// Ownership options matching Backloggd's Ownership dropdown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackloggdOwnership {
    #[default]
    Owned,
    Subscription,
    Borrowed,
    Rented,
    Gifted,
    FreeToPlay,
    Emulated,
    None,
}

impl BackloggdOwnership {
    pub const ALL: [Self; 8] = [
        Self::Owned,
        Self::Subscription,
        Self::Borrowed,
        Self::Rented,
        Self::Gifted,
        Self::FreeToPlay,
        Self::Emulated,
        Self::None,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Owned => "Owned",
            Self::Subscription => "Subscription",
            Self::Borrowed => "Borrowed",
            Self::Rented => "Rented",
            Self::Gifted => "Gifted",
            Self::FreeToPlay => "Free to Play",
            Self::Emulated => "Emulated",
            Self::None => "Not set",
        }
    }

    pub fn next(self) -> Self {
        let ix = Self::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Self::ALL[(ix + 1) % Self::ALL.len()]
    }
}

/// Fallback release platforms when a game's Backloggd page hasn't loaded yet.
pub const PLATFORMS: &[&str] = &[
    "Windows PC",
    "PlayStation 5",
    "Nintendo Switch 2",
    "Nintendo Switch",
    "Xbox Series X|S",
    "PlayStation 4",
    "Xbox One",
    "Linux",
    "Mac",
];

/// Modern / common hardware options offered under "Played on" in addition to
/// the game's actual Backloggd release platforms (e.g. playing a Windows game
/// on Steam Deck or Linux).
pub const PLAYED_ON_EXTRAS: &[&str] = &[
    "Windows PC",
    "Steam Deck",
    "Linux",
    "Mac",
    "PlayStation 5",
    "Xbox Series X|S",
    "Nintendo Switch 2",
    "Nintendo Switch",
];

pub fn next_platform(current: &str) -> &'static str {
    let ix = PLATFORMS
        .iter()
        .position(|p| p.eq_ignore_ascii_case(current))
        .map(|i| (i + 1) % PLATFORMS.len())
        .unwrap_or(0);
    PLATFORMS[ix]
}

/// A verified game record returned by `backloggd.com/autocomplete.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackloggdGameMatch {
    pub id: u64,
    pub slug: String,
    pub title: String,
    pub year: String,
}

/// Stored Backloggd log/review entry for a single game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackloggdEntry {
    pub game_id: Option<u64>,
    pub slug: String,
    pub matched_title: String,
    pub matched_year: String,
    pub play_status: BackloggdPlayStatus,
    pub playing: bool,
    pub backlog: bool,
    pub wishlist: bool,
    pub liked: bool,
    pub platform: String,
    pub played_on: String,
    pub ownership: BackloggdOwnership,
    pub started_on: String,
    pub finished_on: String,
    /// Half-star steps `1..=10` (`0.5`..=`5.0` stars), or `None` for unrated.
    pub rating_half_stars: Option<u8>,
    /// Mastered trophy (100% / all achievements).
    pub mastered: bool,
    pub replay: bool,
    pub add_times: bool,
    pub hours_played: String,
    pub hours_to_finish: String,
    pub review: String,
    pub spoilers: bool,
    pub synced_at: Option<String>,
    /// Specific Backloggd playthrough ID to update in-place (`None` = default).
    #[serde(default)]
    pub playthrough_id: Option<i64>,
    /// When `true`, creates a brand-new playthrough (`id: -1`) instead of updating.
    #[serde(skip)]
    pub force_new_playthrough: bool,
}

impl Default for BackloggdEntry {
    fn default() -> Self {
        Self {
            game_id: None,
            slug: String::new(),
            matched_title: String::new(),
            matched_year: String::new(),
            play_status: BackloggdPlayStatus::Completed,
            playing: false,
            backlog: false,
            wishlist: false,
            liked: false,
            platform: PLATFORMS[0].to_owned(),
            played_on: PLATFORMS[0].to_owned(),
            ownership: BackloggdOwnership::Owned,
            started_on: String::new(),
            finished_on: String::new(),
            rating_half_stars: None,
            mastered: false,
            replay: false,
            add_times: false,
            hours_played: String::new(),
            hours_to_finish: String::new(),
            review: String::new(),
            spoilers: false,
            synced_at: None,
            playthrough_id: None,
            force_new_playthrough: false,
        }
    }
}

impl BackloggdEntry {
    pub fn is_verified(&self) -> bool {
        self.game_id.is_some() && !self.slug.trim().is_empty()
    }

    pub fn page_url(&self) -> String {
        let slug = self.slug.trim().trim_matches('/');
        if slug.is_empty() {
            "https://backloggd.com/".to_owned()
        } else {
            format!("https://backloggd.com/games/{slug}/")
        }
    }

    pub fn rating_display(&self) -> String {
        match self.rating_half_stars {
            Some(h) if (1..=10).contains(&h) => format!("{:.1} / 5.0", f32::from(h) * 0.5),
            _ => "Unrated".to_owned(),
        }
    }

    pub fn to_irori_play_status(&self) -> Option<PlayStatus> {
        if self.playing {
            return Some(PlayStatus::Playing);
        }
        if self.mastered || self.play_status == BackloggdPlayStatus::Completed {
            return Some(PlayStatus::Beaten);
        }
        if self.backlog || self.wishlist {
            return Some(PlayStatus::PlanToPlay);
        }
        match self.play_status {
            BackloggdPlayStatus::Shelved => Some(PlayStatus::OnHold),
            BackloggdPlayStatus::Retired | BackloggdPlayStatus::Abandoned => {
                Some(PlayStatus::Abandoned)
            }
            BackloggdPlayStatus::Completed => Some(PlayStatus::Beaten),
            BackloggdPlayStatus::Played => None,
        }
    }
}

/// Result of attempting to sync a saved [`BackloggdEntry`] to backloggd.com.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncOutcome {
    LocalOnly,
    Synced,
    NeedsBrowser(String),
}

fn store_dir() -> PathBuf {
    Paths::get().config.join("backloggd")
}

fn entries_file() -> PathBuf {
    store_dir().join("entries.json")
}

fn session_file() -> PathBuf {
    store_dir().join("session.txt")
}

fn normalize_title(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Return an automatic exact match from `results` if one unambiguously matches
/// `title`; otherwise `None` so the user picks manually in the search view.
pub fn find_exact_match(
    title: &str,
    results: &[BackloggdGameMatch],
) -> Option<BackloggdGameMatch> {
    let target = normalize_title(title);
    if target.is_empty() {
        return None;
    }
    let exact: Vec<&BackloggdGameMatch> = results
        .iter()
        .filter(|m| normalize_title(&m.title) == target)
        .collect();
    if exact.len() == 1 {
        return Some(exact[0].clone());
    }
    None
}

fn http_client() -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .timeout(std::time::Duration::from_secs(12))
        .build()?)
}

#[derive(Deserialize)]
struct AutocompleteResp {
    #[serde(default)]
    suggestions: Vec<AutocompleteItem>,
}

#[derive(Deserialize)]
struct AutocompleteItem {
    data: AutocompleteData,
}

#[derive(Deserialize)]
struct AutocompleteData {
    id: u64,
    slug: String,
    title: String,
    #[serde(default)]
    year: String,
}

/// Search Backloggd's live game catalog via `backloggd.com/autocomplete.json`.
pub async fn search_games(query: &str) -> anyhow::Result<Vec<BackloggdGameMatch>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let client = http_client()?;
    let resp = client
        .get("https://backloggd.com/autocomplete.json")
        .query(&[("query", trimmed)])
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        anyhow::bail!("Backloggd search returned HTTP {status}");
    }
    let parsed: AutocompleteResp = resp.json().await?;
    Ok(parsed
        .suggestions
        .into_iter()
        .take(12)
        .map(|item| BackloggdGameMatch {
            id: item.data.id,
            slug: item.data.slug,
            title: item.data.title,
            year: item.data.year,
        })
        .collect())
}

/// Search Backloggd's live catalog via `/search/results.turbo_stream` to get
/// full game results with IGDB cover posters (falling back to `autocomplete.json`).
pub async fn search_games_with_covers(query: &str) -> anyhow::Result<Vec<BackloggdProfileGame>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let client = http_client()?;
    if let Ok(resp) = client
        .get("https://backloggd.com/search/results.turbo_stream")
        .query(&[("page", "1"), ("query", trimmed), ("type", "games")])
        .header(
            reqwest::header::ACCEPT,
            "text/vnd.turbo-stream.html, text/html",
        )
        .send()
        .await
        && resp.status().is_success()
        && let Ok(html) = resp.text().await
    {
        let cards = parse_game_cards(&html, 12);
        if !cards.is_empty() {
            return Ok(cards);
        }
    }
    let fallback = search_games(trimmed).await?;
    Ok(fallback
        .into_iter()
        .map(|m| BackloggdProfileGame {
            game_id: Some(m.id),
            slug: m.slug,
            title: m.title,
            cover_url: String::new(),
            rating_half_stars: None,
        })
        .collect())
}

/// Fetch the exact release platforms listed on a game's Backloggd page
/// (`https://backloggd.com/games/{slug}/`).
pub async fn fetch_game_platforms(slug: &str) -> anyhow::Result<Vec<String>> {
    let clean = slug.trim().trim_matches('/');
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!("https://backloggd.com/games/{clean}/");
    let client = http_client()?;
    let resp = client
        .get(&url)
        .header(reqwest::header::ACCEPT, "text/html,application/xhtml+xml")
        .send()
        .await?;
    if !resp.status().is_success() {
        anyhow::bail!("Backloggd page returned HTTP {}", resp.status());
    }
    let html = resp.text().await?;
    Ok(parse_release_platforms_from_html(&html))
}

fn parse_release_platforms_from_html(html: &str) -> Vec<String> {
    const MARKER: &str = "release_platform:";
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find(MARKER) {
        let Some(after_marker) = rest.get(pos + MARKER.len()..) else {
            break;
        };
        rest = after_marker;
        let Some(gt) = rest.find('>') else {
            break;
        };
        let Some(after_gt) = rest.get(gt + 1..) else {
            break;
        };
        let Some(close_a) = after_gt.find("</a>") else {
            break;
        };
        let Some(inner) = after_gt.get(..close_a) else {
            break;
        };
        // Strip any inner `<i ...></i>` icon tag to get the clean platform label.
        let label = strip_html_tags(inner)
            .replace("&amp;", "&")
            .replace("&#39;", "'")
            .replace("&quot;", "\"");
        let label = label.trim().to_owned();
        if !label.is_empty() && !out.iter().any(|existing: &String| existing.eq_ignore_ascii_case(&label)) {
            out.push(label);
        }
    }
    out
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

pub fn load_entry(id: &GameId) -> Option<BackloggdEntry> {
    let raw = std::fs::read_to_string(entries_file()).ok()?;
    let map: BTreeMap<String, BackloggdEntry> = serde_json::from_str(&raw).ok()?;
    map.get(&id.key()).cloned()
}

pub fn save_entry(id: &GameId, entry: &BackloggdEntry) -> anyhow::Result<()> {
    let dir = store_dir();
    std::fs::create_dir_all(&dir)?;
    let path = entries_file();
    let mut map: BTreeMap<String, BackloggdEntry> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    map.insert(id.key(), entry.clone());
    let json = serde_json::to_string_pretty(&map)?;
    std::fs::write(path, json)?;
    Ok(())
}

pub fn delete_entry(id: &GameId) -> anyhow::Result<()> {
    let path = entries_file();
    let mut map: BTreeMap<String, BackloggdEntry> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    map.remove(&id.key());
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(&map)?)?;
    Ok(())
}

pub fn load_session_cookie() -> Option<String> {
    std::fs::read_to_string(session_file())
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

pub fn save_session_cookie(cookie: Option<&str>) -> anyhow::Result<()> {
    let path = session_file();
    match cookie.map(str::trim).filter(|s| !s.is_empty()) {
        Some(val) => {
            std::fs::create_dir_all(store_dir())?;
            let cleaned = val.strip_prefix("_backloggd_session=").unwrap_or(val);
            std::fs::write(path, cleaned)?;
        }
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(())
}

/// Launch Irori's embedded WebView2 sign-in window (`--sign-in-window --backloggd-account`)
/// so the user can sign in directly on `backloggd.com/users/sign_in` without touching DevTools.
/// Returns `Ok(Some(cookie))` on sign-in, `Ok(None)` if the user closed the window.
pub async fn sign_in_via_webview() -> anyhow::Result<Option<String>> {
    let exe = std::env::current_exe()?;
    let mut cmd = tokio::process::Command::new(exe);
    cmd.arg("--sign-in-window")
        .arg("--backloggd-account")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd.output().await?;
    if output.status.code() == Some(2) {
        return Ok(None);
    }
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("Sign-in window failed: {}", stderr.trim());
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("Sign-in window returned no session data"))?;
    let parsed: serde_json::Value = serde_json::from_str(line)?;
    let cookie = parsed
        .get("text")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("Missing session cookie in sign-in response"))?
        .to_owned();
    save_session_cookie(Some(&cookie))?;
    Ok(Some(cookie))
}

pub fn format_for_clipboard(entry: &BackloggdEntry) -> String {
    if !entry.review.trim().is_empty() {
        return entry.review.trim().to_owned();
    }
    let mastered_tag = if entry.mastered { " (Mastered)" } else { "" };
    format!(
        "{}{} | Rating: {} | Platform: {}",
        entry.play_status.label(),
        mastered_tag,
        entry.rating_display(),
        entry.platform,
    )
}

fn extract_attr(html: &str, needle: &str) -> Option<String> {
    let idx = html.find(needle)?;
    let rest = html.get(idx + needle.len()..)?;
    let end = rest.find('"')?;
    rest.get(..end).map(str::to_owned)
}

fn platform_to_igdb_id(platform: &str) -> u64 {
    match platform.trim() {
        "Windows PC" | "PC (Microsoft Windows)" | "Steam Deck" => 6,
        "PlayStation 5" => 167,
        "PlayStation 4" => 48,
        "PlayStation 3" => 9,
        "PlayStation 2" => 8,
        "PlayStation" => 7,
        "PlayStation Portable" | "PSP" => 38,
        "PlayStation Vita" => 46,
        "Nintendo Switch 2" => 508,
        "Nintendo Switch" => 130,
        "Xbox Series X|S" => 169,
        "Xbox One" => 49,
        "Xbox 360" => 12,
        "Xbox" => 11,
        "Linux" | "SteamOS" => 3,
        "Mac" | "macOS" => 14,
        "iOS" => 39,
        "Android" => 34,
        "Web browser" => 82,
        "Nintendo 3DS" => 37,
        "Nintendo DS" => 20,
        "Wii U" => 41,
        "Wii" => 5,
        "Nintendo GameCube" => 21,
        "Nintendo 64" => 4,
        "Game Boy Advance" => 24,
        "Game Boy Color" => 22,
        "Game Boy" => 33,
        "Super Nintendo Entertainment System" | "SNES" => 19,
        "Nintendo Entertainment System" | "NES" => 18,
        _ => 6,
    }
}

fn igdb_id_to_platform(id: u64) -> &'static str {
    match id {
        6 => "Windows PC",
        167 => "PlayStation 5",
        48 => "PlayStation 4",
        9 => "PlayStation 3",
        8 => "PlayStation 2",
        7 => "PlayStation",
        38 => "PlayStation Portable",
        46 => "PlayStation Vita",
        508 => "Nintendo Switch 2",
        130 => "Nintendo Switch",
        169 => "Xbox Series X|S",
        49 => "Xbox One",
        12 => "Xbox 360",
        11 => "Xbox",
        3 => "Linux",
        14 => "Mac",
        39 => "iOS",
        34 => "Android",
        82 => "Web browser",
        37 => "Nintendo 3DS",
        20 => "Nintendo DS",
        41 => "Wii U",
        5 => "Wii",
        21 => "Nintendo GameCube",
        4 => "Nintendo 64",
        24 => "Game Boy Advance",
        22 => "Game Boy Color",
        33 => "Game Boy",
        19 => "Super Nintendo Entertainment System",
        18 => "Nintendo Entertainment System",
        _ => "Windows PC",
    }
}

fn medium_id_to_ownership(mid: u64) -> BackloggdOwnership {
    match mid {
        0 => BackloggdOwnership::Owned,
        1 => BackloggdOwnership::Subscription,
        2 => BackloggdOwnership::Borrowed,
        3 => BackloggdOwnership::Rented,
        4 => BackloggdOwnership::Gifted,
        5 => BackloggdOwnership::FreeToPlay,
        6 => BackloggdOwnership::Emulated,
        _ => BackloggdOwnership::None,
    }
}

fn parse_play_status(s: &str) -> BackloggdPlayStatus {
    match s.trim().to_ascii_lowercase().as_str() {
        "completed" => BackloggdPlayStatus::Completed,
        "played" => BackloggdPlayStatus::Played,
        "retired" => BackloggdPlayStatus::Retired,
        "shelved" => BackloggdPlayStatus::Shelved,
        "abandoned" => BackloggdPlayStatus::Abandoned,
        _ => BackloggdPlayStatus::Completed,
    }
}

/// An existing playthrough returned by `GET /log/edit/{game_id}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemotePlaythrough {
    pub id: i64,
    pub title: String,
    pub rating_half_stars: Option<u8>,
    pub review: String,
    pub spoilers: bool,
    pub mastered: bool,
    pub replay: bool,
    pub platform: String,
    pub played_on: String,
    pub ownership: BackloggdOwnership,
    pub started_on: String,
    pub finished_on: String,
    pub hours_played: String,
    pub hours_to_finish: String,
}

/// Existing remote log + playthroughs for a game on Backloggd.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteLogData {
    pub play_status: BackloggdPlayStatus,
    pub playing: bool,
    pub backlog: bool,
    pub wishlist: bool,
    pub liked: bool,
    pub rating_half_stars: Option<u8>,
    pub playthroughs: Vec<RemotePlaythrough>,
}

fn format_hours_mins(h: u64, m: u64) -> String {
    if h == 0 && m == 0 {
        return String::new();
    }
    if m == 0 {
        return h.to_string();
    }
    format!("{:.1}", h as f64 + (m as f64 / 60.0))
}

/// Fetch existing Backloggd log & playthroughs for `game_id` using the saved
/// session cookie. Returns `Ok(None)` if not signed in or no playthrough exists.
pub async fn fetch_existing_log(game_id: u64) -> anyhow::Result<Option<RemoteLogData>> {
    let Some(cookie) = load_session_cookie() else {
        return Ok(None);
    };
    let client = http_client()?;
    let resp = client
        .get(format!("https://backloggd.com/log/edit/{game_id}"))
        .header(reqwest::header::COOKIE, format!("_backloggd_session={cookie}"))
        .header(reqwest::header::ACCEPT, "application/json")
        .header("X-Requested-With", "XMLHttpRequest")
        .send()
        .await?;
    if !resp.status().is_success() {
        return Ok(None);
    }
    let val: serde_json::Value = resp.json().await?;
    let Some(pts_map) = val.get("playthroughs").and_then(|v| v.as_object()) else {
        return Ok(None);
    };
    let recent_id = val.get("most_recent_playthrough_id").and_then(|v| v.as_i64());
    let game_log = val.get("game_log");
    let log_rating = game_log
        .and_then(|g| g.get("rating"))
        .and_then(|v| v.as_u64())
        .and_then(|r| u8::try_from(r).ok())
        .filter(|r| (1..=10).contains(r));

    let mut playthroughs: Vec<RemotePlaythrough> = Vec::new();
    for pt in pts_map.values() {
        let Some(id) = pt.get("id").and_then(|v| v.as_i64()).filter(|id| *id > 0) else {
            continue;
        };
        let rating = pt
            .get("rating")
            .and_then(|v| v.as_u64())
            .and_then(|r| u8::try_from(r).ok())
            .filter(|r| (1..=10).contains(r))
            .or(log_rating);
        let review = pt
            .get("review")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let spoilers = pt
            .get("review_spoilers")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let mastered = pt
            .get("is_master")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let replay = pt
            .get("is_replay")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let platform = pt
            .get("platform")
            .and_then(|v| v.as_u64())
            .map(|pid| igdb_id_to_platform(pid).to_owned())
            .unwrap_or_else(|| "Windows PC".to_owned());
        let played_on = pt
            .get("played_platform")
            .and_then(|v| v.as_u64())
            .map(|pid| igdb_id_to_platform(pid).to_owned())
            .unwrap_or_else(|| platform.clone());
        let ownership = pt
            .get("medium_id")
            .and_then(|v| v.as_u64())
            .map(medium_id_to_ownership)
            .unwrap_or(BackloggdOwnership::Owned);
        let started_on = pt
            .get("start_date")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let finished_on = pt
            .get("finish_date")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let h_p = pt.get("hours_played").and_then(|v| v.as_u64()).unwrap_or(0);
        let m_p = pt.get("mins_played").and_then(|v| v.as_u64()).unwrap_or(0);
        let h_f = pt.get("hours_finished").and_then(|v| v.as_u64()).unwrap_or(0);
        let m_f = pt.get("mins_finished").and_then(|v| v.as_u64()).unwrap_or(0);
        let title = pt
            .get("title")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Log")
            .to_owned();

        playthroughs.push(RemotePlaythrough {
            id,
            title,
            rating_half_stars: rating,
            review,
            spoilers,
            mastered,
            replay,
            platform,
            played_on,
            ownership,
            started_on,
            finished_on,
            hours_played: format_hours_mins(h_p, m_p),
            hours_to_finish: format_hours_mins(h_f, m_f),
        });
    }
    if playthroughs.is_empty() {
        return Ok(None);
    }
    playthroughs.sort_by_key(|p| {
        let is_recent = recent_id == Some(p.id);
        (!is_recent, std::cmp::Reverse(p.id))
    });

    Ok(Some(RemoteLogData {
        play_status: game_log
            .and_then(|g| g.get("status"))
            .and_then(|v| v.as_str())
            .map(parse_play_status)
            .unwrap_or(BackloggdPlayStatus::Completed),
        playing: game_log
            .and_then(|g| g.get("is_playing"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        backlog: game_log
            .and_then(|g| g.get("is_backlog"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        wishlist: game_log
            .and_then(|g| g.get("is_wishlist"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        liked: game_log
            .and_then(|g| g.get("game_liked"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        rating_half_stars: log_rating,
        playthroughs,
    }))
}

fn ownership_to_medium_id(own: BackloggdOwnership) -> Option<u64> {
    match own {
        BackloggdOwnership::Owned => Some(0),
        BackloggdOwnership::Subscription => Some(1),
        BackloggdOwnership::Borrowed => Some(2),
        BackloggdOwnership::Rented => Some(3),
        BackloggdOwnership::Gifted => Some(4),
        BackloggdOwnership::FreeToPlay => Some(5),
        BackloggdOwnership::Emulated => Some(6),
        BackloggdOwnership::None => None,
    }
}

fn parse_hours_mins(raw: &str) -> (u64, u64) {
    let val = raw.trim().parse::<f64>().unwrap_or(0.0).max(0.0);
    let total_mins = (val * 60.0).round() as u64;
    (total_mins / 60, total_mins % 60)
}

/// Flatten a JSON object into jQuery `$.ajax` `application/x-www-form-urlencoded`
/// key/value pairs (e.g. `log[status]=completed`, `playthroughs[0][rating]=9`).
fn flatten_jquery_params(prefix: &str, value: &serde_json::Value, out: &mut Vec<(String, String)>) {
    match value {
        serde_json::Value::Null => {
            if !prefix.is_empty() {
                out.push((prefix.to_owned(), String::new()));
            }
        }
        serde_json::Value::Bool(b) => {
            out.push((prefix.to_owned(), if *b { "true" } else { "false" }.to_owned()));
        }
        serde_json::Value::Number(n) => {
            out.push((prefix.to_owned(), n.to_string()));
        }
        serde_json::Value::String(s) => {
            out.push((prefix.to_owned(), s.clone()));
        }
        serde_json::Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                let key = if prefix.is_empty() {
                    i.to_string()
                } else {
                    format!("{prefix}[{i}]")
                };
                flatten_jquery_params(&key, item, out);
            }
        }
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                let key = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}[{k}]")
                };
                flatten_jquery_params(&key, v, out);
            }
        }
    }
}

/// Push a verified [`BackloggdEntry`] to backloggd.com using the saved
/// `_backloggd_session` cookie via Backloggd's `/log/edit/{id}` + `/native/log/{id}`
/// JSON API. Never attempts to bypass anti-bot challenges.
pub async fn sync_entry_to_backloggd(id: &GameId, entry: &BackloggdEntry) -> SyncOutcome {
    let Some(cookie) = load_session_cookie() else {
        return SyncOutcome::LocalOnly;
    };
    let Some(game_id) = entry.game_id else {
        return SyncOutcome::NeedsBrowser(
            "Select and verify the game on Backloggd first.".into(),
        );
    };
    let slug = entry.slug.trim().trim_matches('/');
    if slug.is_empty() {
        return SyncOutcome::NeedsBrowser("Missing verified Backloggd slug.".into());
    }
    let page_url = format!("https://backloggd.com/games/{slug}/");
    let client = match http_client() {
        Ok(c) => c,
        Err(e) => return SyncOutcome::NeedsBrowser(format!("HTTP client error: {e}")),
    };

    let cookie_header = format!("_backloggd_session={cookie}");
    let page_resp = match client
        .get(&page_url)
        .header(reqwest::header::COOKIE, &cookie_header)
        .header(reqwest::header::ACCEPT, "text/html,application/xhtml+xml")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return SyncOutcome::NeedsBrowser(format!("Could not reach Backloggd: {e}")),
    };

    let status = page_resp.status();
    if status.as_u16() == 403 || status.as_u16() == 401 {
        return SyncOutcome::NeedsBrowser(format!(
            "Backloggd returned HTTP {status} (session expired or browser verification required)."
        ));
    }
    if !status.is_success() {
        return SyncOutcome::NeedsBrowser(format!(
            "Backloggd page returned HTTP {status}."
        ));
    }

    let html = match page_resp.text().await {
        Ok(t) => t,
        Err(e) => return SyncOutcome::NeedsBrowser(format!("Failed reading page: {e}")),
    };

    let Some(csrf) = extract_attr(&html, r#"name="csrf-token" content=""#) else {
        return SyncOutcome::NeedsBrowser(
            "Session not authenticated on Backloggd — update cookie or use Copy & Open.".into(),
        );
    };

    // Fetch existing log/playthrough IDs so we update in place instead of duplicating.
    let edit_url = format!("https://backloggd.com/log/edit/{game_id}");
    let existing = match client
        .get(&edit_url)
        .header(reqwest::header::COOKIE, &cookie_header)
        .header(reqwest::header::ACCEPT, "application/json")
        .header("X-Requested-With", "XMLHttpRequest")
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => {
            r.json::<serde_json::Value>().await.unwrap_or(serde_json::Value::Null)
        }
        _ => serde_json::Value::Null,
    };

    let rating_val: serde_json::Value = entry
        .rating_half_stars
        .filter(|h| (1..=10).contains(h))
        .map(serde_json::Value::from)
        .unwrap_or(serde_json::Value::Null);
    let (h_played, m_played) = if entry.add_times {
        parse_hours_mins(&entry.hours_played)
    } else {
        (0, 0)
    };
    let (h_fin, m_fin) = if entry.add_times {
        parse_hours_mins(&entry.hours_to_finish)
    } else {
        (0, 0)
    };

    let mut log_obj = existing
        .get("game_log")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    log_obj.insert("status".into(), serde_json::json!(entry.play_status.as_form_value()));
    log_obj.insert("rating".into(), rating_val.clone());
    log_obj.insert("is_play".into(), serde_json::json!(true));
    log_obj.insert("is_playing".into(), serde_json::json!(entry.playing));
    log_obj.insert("is_backlog".into(), serde_json::json!(entry.backlog));
    log_obj.insert("is_wishlist".into(), serde_json::json!(entry.wishlist));
    log_obj.insert("game_liked".into(), serde_json::json!(entry.liked));
    log_obj.insert("time_source".into(), serde_json::json!(1));

    let target_pt_id = if entry.force_new_playthrough {
        None
    } else {
        entry.playthrough_id.or_else(|| {
            existing
                .get("most_recent_playthrough_id")
                .and_then(|v| v.as_i64())
        })
    };
    let mut pt_obj = target_pt_id
        .and_then(|pid| {
            existing
                .get("playthroughs")
                .and_then(|pts| pts.get(pid.to_string()))
                .and_then(|v| v.as_object())
                .cloned()
        })
        .unwrap_or_else(|| {
            let mut m = serde_json::Map::new();
            m.insert("id".into(), serde_json::json!(-1));
            m.insert("title".into(), serde_json::json!("Log"));
            m
        });
    pt_obj.remove("play_dates");
    pt_obj.insert("rating".into(), rating_val);
    pt_obj.insert("review".into(), serde_json::json!(entry.review));
    pt_obj.insert("review_spoilers".into(), serde_json::json!(entry.spoilers));
    pt_obj.insert("is_master".into(), serde_json::json!(entry.mastered));
    pt_obj.insert("is_replay".into(), serde_json::json!(entry.replay));
    pt_obj.insert(
        "platform".into(),
        serde_json::json!(platform_to_igdb_id(&entry.platform)),
    );
    pt_obj.insert(
        "played_platform".into(),
        serde_json::json!(platform_to_igdb_id(&entry.played_on)),
    );
    if let Some(mid) = ownership_to_medium_id(entry.ownership) {
        pt_obj.insert("medium_id".into(), serde_json::json!(mid));
    }
    pt_obj.insert("hours_played".into(), serde_json::json!(h_played));
    pt_obj.insert("mins_played".into(), serde_json::json!(m_played));
    pt_obj.insert("hours_finished".into(), serde_json::json!(h_fin));
    pt_obj.insert("mins_finished".into(), serde_json::json!(m_fin));
    pt_obj.insert(
        "start_date".into(),
        if entry.started_on.trim().is_empty() {
            serde_json::Value::Null
        } else {
            serde_json::json!(entry.started_on.trim())
        },
    );
    pt_obj.insert(
        "finish_date".into(),
        if entry.finished_on.trim().is_empty() {
            serde_json::Value::Null
        } else {
            serde_json::json!(entry.finished_on.trim())
        },
    );

    let payload = serde_json::json!({
        "game_id": game_id,
        "log": log_obj,
        "playthroughs": [pt_obj],
        "dates": {},
        "modal_type": "full",
    });
    let mut form_pairs: Vec<(String, String)> = Vec::new();
    flatten_jquery_params("", &payload, &mut form_pairs);

    let post_url = format!("https://backloggd.com/native/log/{game_id}");
    let post_resp = match client
        .post(&post_url)
        .header(reqwest::header::COOKIE, &cookie_header)
        .header("X-CSRF-Token", &csrf)
        .header(reqwest::header::REFERER, &page_url)
        .header("X-Requested-With", "XMLHttpRequest")
        .header(reqwest::header::ACCEPT, "application/json")
        .form(&form_pairs)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return SyncOutcome::NeedsBrowser(format!("Failed submitting log: {e}")),
    };

    if post_resp.status().is_success() {
        let mut updated = entry.clone();
        updated.synced_at = Some(util::now_rfc3339());
        let _ = save_entry(id, &updated);
        SyncOutcome::Synced
    } else {
        SyncOutcome::NeedsBrowser(format!(
            "Backloggd returned HTTP {} on save — saved locally; click Copy & Open to finish.",
            post_resp.status()
        ))
    }
}

/// A game card parsed from a Backloggd profile or library tab (`Played`,
/// `Playing`, `Backlog`, `Wishlist`, `Favorites`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackloggdProfileGame {
    pub game_id: Option<u64>,
    pub slug: String,
    pub title: String,
    pub cover_url: String,
    /// `1..=10` half-stars from `data-rating` on Played cards, if rated.
    pub rating_half_stars: Option<u8>,
}

/// A review card parsed from a Backloggd profile or `/reviews/` page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackloggdProfileReview {
    pub game_id: Option<u64>,
    pub slug: String,
    pub title: String,
    pub cover_url: String,
    /// `0..=10` half-stars (0 = unrated).
    pub rating_half_stars: u8,
    pub status: String,
    pub reviewed_date: String,
    pub body: String,
}

/// Complete Backloggd profile overview fetched from `https://backloggd.com/u/{username}/`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BackloggdProfile {
    pub username: String,
    pub avatar_url: Option<String>,
    pub total_played: String,
    pub played_this_year: String,
    pub total_backlog: String,
    /// Rating histogram heights `0.0..=100.0` for half-stars `0.5..=5.0` (10 buckets).
    pub rating_bars: [f32; 10],
    pub favorites: Vec<BackloggdProfileGame>,
    pub recent_reviews: Vec<BackloggdProfileReview>,
}

/// Which Backloggd library tab to fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackloggdShelf {
    Played,
    Playing,
    Backlog,
    Wishlist,
}

impl BackloggdShelf {
    pub fn path_segment(self) -> &'static str {
        match self {
            Self::Played => "played",
            Self::Playing => "playing",
            Self::Backlog => "backlog",
            Self::Wishlist => "wishlist",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Played => "Played",
            Self::Playing => "Playing",
            Self::Backlog => "Backlog",
            Self::Wishlist => "Wishlist",
        }
    }
}

fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn extract_quoted_attr(tag: &str, attr_eq_quote: &str) -> Option<String> {
    let idx = tag.find(attr_eq_quote)?;
    let rest = tag.get(idx + attr_eq_quote.len()..)?;
    let end = rest.find('"')?;
    rest.get(..end).map(html_unescape)
}

fn parse_game_cards(html: &str, max_items: usize) -> Vec<BackloggdProfileGame> {
    const MARKER: &str = "game-cover";
    let mut out = Vec::new();
    let mut rest = html;
    while out.len() < max_items {
        let Some(pos) = rest.find(MARKER) else {
            break;
        };
        let Some(after) = rest.get(pos + MARKER.len()..) else {
            break;
        };
        rest = after;
        let window_end = rest.len().min(900);
        let Some(slice) = rest.get(..window_end) else {
            break;
        };
        let game_id = extract_quoted_attr(slice, "game_id=\"")
            .and_then(|s| s.trim().parse::<u64>().ok());
        let rating_half_stars = extract_quoted_attr(slice, "data-rating=\"")
            .and_then(|s| s.trim().parse::<u8>().ok())
            .filter(|r| (1..=10).contains(r));
        let slug = extract_quoted_attr(slice, "href=\"/games/")
            .map(|s| s.trim_matches('/').to_owned())
            .unwrap_or_default();
        let cover_url = extract_quoted_attr(slice, "data-src=\"")
            .or_else(|| extract_quoted_attr(slice, "src=\""))
            .unwrap_or_default();
        let title = extract_quoted_attr(slice, "alt=\"").unwrap_or_default();
        if !slug.is_empty()
            && !title.is_empty()
            && !out
                .iter()
                .any(|g: &BackloggdProfileGame| g.slug.eq_ignore_ascii_case(&slug))
        {
            out.push(BackloggdProfileGame {
                game_id,
                slug,
                title,
                cover_url,
                rating_half_stars,
            });
        }
    }
    out
}

fn parse_reviews(html: &str, max_items: usize) -> Vec<BackloggdProfileReview> {
    const MARKER: &str = "review-card\">";
    let mut out = Vec::new();
    let mut rest = html;
    while out.len() < max_items {
        let Some(pos) = rest.find(MARKER) else {
            break;
        };
        let Some(after) = rest.get(pos + MARKER.len()..) else {
            break;
        };
        rest = after;
        let next_card = rest.find(MARKER).unwrap_or(rest.len()).min(4500);
        let Some(slice) = rest.get(..next_card) else {
            break;
        };
        let game_id = extract_quoted_attr(slice, "game_id=\"")
            .and_then(|s| s.trim().parse::<u64>().ok());
        let slug = extract_quoted_attr(slice, "href=\"/games/")
            .map(|s| s.trim_matches('/').to_owned())
            .unwrap_or_default();
        let cover_url = extract_quoted_attr(slice, "data-src=\"")
            .or_else(|| extract_quoted_attr(slice, "src=\""))
            .unwrap_or_default();
        let title = extract_quoted_attr(slice, "alt=\"").unwrap_or_default();

        let rating_half_stars = slice
            .find("stars-top\" style=\"width:")
            .and_then(|i| slice.get(i + 24..))
            .and_then(|s| s.split('%').next())
            .and_then(|n| n.trim().parse::<f32>().ok())
            .map(|pct| (pct / 10.0).round().clamp(0.0, 10.0) as u8)
            .unwrap_or(0);

        let status = slice
            .find("play-type-bkg ")
            .and_then(|i| slice.get(i + 14..))
            .and_then(|s| s.split('"').next())
            .map(|s| s.trim().to_owned())
            .unwrap_or_default();

        let reviewed_date = slice
            .find("<time ")
            .and_then(|i| slice.get(i..))
            .and_then(|s| {
                let gt = s.find('>')?;
                let after = s.get(gt + 1..)?;
                let end = after.find("</time>")?;
                after.get(..end).map(|t| html_unescape(t).trim().to_owned())
            })
            .unwrap_or_default();

        let body = slice
            .find("review-body")
            .and_then(|i| slice.get(i..))
            .and_then(|s| s.find('>').and_then(|g| s.get(g + 1..)))
            .map(|s| {
                let end = s
                    .find("review-bottom-bar")
                    .or_else(|| s.find("</div>"))
                    .unwrap_or(s.len())
                    .min(1800);
                let raw = s.get(..end).unwrap_or("");
                html_unescape(&strip_html_tags(raw))
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();

        if !slug.is_empty() && !title.is_empty() {
            out.push(BackloggdProfileReview {
                game_id,
                slug,
                title,
                cover_url,
                rating_half_stars,
                status,
                reviewed_date,
                body,
            });
        }
    }
    out
}

/// Detect the currently signed-in Backloggd username from the session cookie.
pub async fn detect_signed_in_username() -> anyhow::Result<Option<String>> {
    let Some(cookie) = load_session_cookie() else {
        return Ok(None);
    };
    let client = http_client()?;
    let resp = client
        .get("https://backloggd.com/")
        .header(reqwest::header::COOKIE, format!("_backloggd_session={cookie}"))
        .header(reqwest::header::ACCEPT, "text/html,application/xhtml+xml")
        .send()
        .await?;
    if !resp.status().is_success() {
        anyhow::bail!("Backloggd returned HTTP {}", resp.status());
    }
    let html = resp.text().await?;
    if !html.contains("/users/sign_out") {
        return Ok(None);
    }
    if let Some(pos) = html.find("href=\"/u/")
        && let Some(rest) = html.get(pos + 9..)
        && let Some(end) = rest.find('/')
        && let Some(user) = rest.get(..end)
        && !user.is_empty()
    {
        return Ok(Some(user.to_owned()));
    }
    Ok(None)
}

/// Fetch a Backloggd user's profile overview (avatar, stats, rating histogram,
/// favorite games, and recent reviews).
pub async fn fetch_profile(username: &str) -> anyhow::Result<BackloggdProfile> {
    let user = username.trim().trim_matches('/');
    if user.is_empty() {
        anyhow::bail!("Missing Backloggd username");
    }
    let client = http_client()?;
    let mut req = client
        .get(format!("https://backloggd.com/u/{user}/"))
        .header(reqwest::header::ACCEPT, "text/html,application/xhtml+xml");
    if let Some(cookie) = load_session_cookie() {
        req = req.header(reqwest::header::COOKIE, format!("_backloggd_session={cookie}"));
    }
    let resp = req.send().await?;
    if !resp.status().is_success() {
        anyhow::bail!("Backloggd profile returned HTTP {}", resp.status());
    }
    let html = resp.text().await?;

    let avatar_url = html
        .find("backloggd-avatars.b-cdn.net/")
        .and_then(|i| {
            let start = html.get(..i)?.rfind('"')?;
            let after = html.get(start + 1..)?;
            let end = after.find('"')?;
            after.get(..end).map(str::to_owned)
        });

    let mut stats_nums: Vec<String> = Vec::new();
    if let Some(pos) = html.find("id=\"profile-stats\"")
        && let Some(mut slice) = html.get(pos..html.len().min(pos + 2400))
    {
        while stats_nums.len() < 3 {
            let Some(h1) = slice.find("<h1>") else {
                break;
            };
            let Some(after) = slice.get(h1 + 4..) else {
                break;
            };
            let Some(end) = after.find("</h1>") else {
                break;
            };
            if let Some(val) = after.get(..end) {
                let cleaned = val.trim().trim_start_matches('0');
                stats_nums.push(if cleaned.is_empty() {
                    "0".to_owned()
                } else {
                    cleaned.to_owned()
                });
            }
            slice = after.get(end + 5..).unwrap_or("");
        }
    }

    let mut rating_bars = [0.0f32; 10];
    for idx in 1usize..=10usize {
        let needle = format!("/games/played/rating:{idx}/");
        if let Some(pos) = html.find(&needle)
            && let Some(slice) = html.get(pos..html.len().min(pos + 220))
            && let Some(hi) = slice.find("height:")
            && let Some(after) = slice.get(hi + 7..)
            && let Some(pct_str) = after.split('%').next()
            && let Ok(pct) = pct_str.trim().parse::<f32>()
        {
            rating_bars[idx - 1] = pct.clamp(0.0, 100.0);
        }
    }

    let favorites = html
        .find("id=\"profile-favorites\"")
        .and_then(|pos| {
            let end = html
                .get(pos..)
                .and_then(|s| s.find("id=\"profile-stats\""))
                .map(|rel| pos + rel)
                .unwrap_or((pos + 12_000).min(html.len()));
            html.get(pos..end)
        })
        .map(|slice| parse_game_cards(slice, 10))
        .unwrap_or_default();

    let recent_reviews = parse_reviews(&html, 12);

    Ok(BackloggdProfile {
        username: user.to_owned(),
        avatar_url,
        total_played: stats_nums.first().cloned().unwrap_or_else(|| "0".into()),
        played_this_year: stats_nums.get(1).cloned().unwrap_or_else(|| "0".into()),
        total_backlog: stats_nums.get(2).cloned().unwrap_or_else(|| "0".into()),
        rating_bars,
        favorites,
        recent_reviews,
    })
}

/// Fetch a Backloggd user's shelf (`Played`, `Playing`, `Backlog`, or `Wishlist`).
pub async fn fetch_profile_shelf(
    username: &str,
    shelf: BackloggdShelf,
) -> anyhow::Result<Vec<BackloggdProfileGame>> {
    let user = username.trim().trim_matches('/');
    if user.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!(
        "https://backloggd.com/u/{user}/games/{}/",
        shelf.path_segment()
    );
    let client = http_client()?;
    let mut req = client
        .get(&url)
        .header(reqwest::header::ACCEPT, "text/html,application/xhtml+xml");
    if let Some(cookie) = load_session_cookie() {
        req = req.header(reqwest::header::COOKIE, format!("_backloggd_session={cookie}"));
    }
    let resp = req.send().await?;
    if !resp.status().is_success() {
        anyhow::bail!("Backloggd {} returned HTTP {}", shelf.label(), resp.status());
    }
    let html = resp.text().await?;
    Ok(parse_game_cards(&html, 48))
}

/// Fetch all reviews written by `username` from `https://backloggd.com/u/{username}/reviews/`.
pub async fn fetch_profile_reviews(username: &str) -> anyhow::Result<Vec<BackloggdProfileReview>> {
    let user = username.trim().trim_matches('/');
    if user.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!("https://backloggd.com/u/{user}/reviews/");
    let client = http_client()?;
    let mut req = client
        .get(&url)
        .header(reqwest::header::ACCEPT, "text/html,application/xhtml+xml");
    if let Some(cookie) = load_session_cookie() {
        req = req.header(reqwest::header::COOKIE, format!("_backloggd_session={cookie}"));
    }
    let resp = req.send().await?;
    if !resp.status().is_success() {
        anyhow::bail!("Backloggd reviews returned HTTP {}", resp.status());
    }
    let html = resp.text().await?;
    Ok(parse_reviews(&html, 30))
}

/// Launch Backloggd in Irori's built-in persistent-login WebView browser
/// (`--sign-in-window --store`) so the user can view 100% of backloggd.com
/// without leaving Irori.
pub fn open_full_backloggd_webview(url: &str) -> anyhow::Result<()> {
    let exe = std::env::current_exe()?;
    let profile_dir = store_dir().join("webview-profile");
    std::fs::create_dir_all(&profile_dir)?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--sign-in-window")
        .arg("--store")
        .arg("--url")
        .arg(url)
        .arg("--title")
        .arg("Backloggd")
        .arg("--profile")
        .arg(profile_dir)
        .arg("--allow-hosts")
        .arg("backloggd.com,www.backloggd.com");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _child = cmd.spawn()?;
    Ok(())
}

static AVG_CACHE: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, Option<(f32, String)>>>,
> = std::sync::OnceLock::new();

static STEAM_PCT_CACHE: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, Option<(u8, String)>>>,
> = std::sync::OnceLock::new();

fn parse_backloggd_average(html: &str) -> Option<f32> {
    if let Some(pos) = html.find("\"ratingValue\"")
        && let Some(after) = html.get(pos + 13..)
        && let Some(q1) = after.find('"')
        && let Some(rest) = after.get(q1 + 1..)
        && let Some(q2) = rest.find('"')
        && let Some(num_s) = rest.get(..q2)
        && let Ok(val) = num_s.trim().parse::<f32>()
        && (0.5..=5.0).contains(&val)
    {
        return Some(val);
    }
    if let Some(pos) = html.find("<h1 class=\"text-center\">")
        && let Some(after) = html.get(pos + 24..)
        && let Some(end) = after.find("</h1>")
        && let Some(num_s) = after.get(..end)
        && let Ok(val) = num_s.trim().parse::<f32>()
        && (0.5..=5.0).contains(&val)
    {
        return Some(val);
    }
    None
}

/// Fetch a game's Backloggd community average rating (`0.5..=5.0`) and page URL,
/// cached in memory for the current session.
pub async fn fetch_game_average_rating(
    title: &str,
    saved_slug: Option<&str>,
) -> Option<(f32, String)> {
    let cache_key = saved_slug
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("slug:{s}"))
        .unwrap_or_else(|| format!("title:{}", normalize_title(title)));
    let cache = AVG_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(cached) = guard.get(&cache_key)
    {
        return cached.clone();
    }

    let slug = if let Some(s) = saved_slug.map(str::trim).filter(|s| !s.is_empty()) {
        s.to_owned()
    } else {
        let matches = search_games(title).await.ok()?;
        let found = find_exact_match(title, &matches).or_else(|| {
            let target = normalize_title(title);
            matches
                .into_iter()
                .find(|m| normalize_title(&m.title) == target)
        })?;
        found.slug
    };
    let page_url = format!("https://backloggd.com/games/{}/", slug.trim_matches('/'));
    let client = http_client().ok()?;
    let resp = client
        .get(&page_url)
        .header(reqwest::header::ACCEPT, "text/html,application/xhtml+xml")
        .send()
        .await
        .ok()?;
    let result = if resp.status().is_success() {
        let html = resp.text().await.ok()?;
        parse_backloggd_average(&html).map(|avg| (avg, page_url))
    } else {
        None
    };
    if let Ok(mut guard) = cache.lock() {
        guard.insert(cache_key, result.clone());
    }
    result
}

/// Fetch a game's overall Steam user review percentage (`0..=100`) and reviews URL
/// via Steam's public `appreviewhistogram` endpoint, cached in memory for the session.
pub async fn fetch_steam_review_pct(appid: &str) -> Option<(u8, String)> {
    let clean = appid.trim();
    if clean.is_empty() || !clean.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let cache =
        STEAM_PCT_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(cached) = guard.get(clean)
    {
        return cached.clone();
    }

    let client = http_client().ok()?;
    let url = format!("https://store.steampowered.com/appreviewhistogram/{clean}");
    let resp = client
        .get(&url)
        .query(&[("l", "english")])
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .ok()?;
    let result = if resp.status().is_success() {
        let val: serde_json::Value = resp.json().await.ok()?;
        let results = val.get("results")?;
        let sum_buckets = |key: &str| -> (u64, u64) {
            results
                .get(key)
                .and_then(serde_json::Value::as_array)
                .map(|arr| {
                    arr.iter().fold((0u64, 0u64), |(up, down), item| {
                        let u = item
                            .get("recommendations_up")
                            .and_then(serde_json::Value::as_u64)
                            .unwrap_or(0);
                        let d = item
                            .get("recommendations_down")
                            .and_then(serde_json::Value::as_u64)
                            .unwrap_or(0);
                        (up.saturating_add(u), down.saturating_add(d))
                    })
                })
                .unwrap_or((0, 0))
        };
        let (mut up, mut down) = sum_buckets("rollups");
        if up == 0 && down == 0 {
            (up, down) = sum_buckets("recent");
        }
        let total = up.saturating_add(down);
        if total > 0 {
            let pct = ((up as f64 / total as f64) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8;
            let page_url = format!("https://store.steampowered.com/app/{clean}/#app_reviews_hash");
            Some((pct, page_url))
        } else {
            None
        }
    } else {
        None
    };
    if let Ok(mut guard) = cache.lock() {
        guard.insert(clean.to_owned(), result.clone());
    }
    result
}

/// Resolve a Steam AppID (using `known_appid` if provided, otherwise exact-title
/// lookup via Steam's `storesearch` API) and fetch its overall user review %.
pub async fn fetch_steam_review_pct_for_title(
    title: &str,
    known_appid: Option<&str>,
) -> Option<(u8, String)> {
    if let Some(id) = known_appid.map(str::trim).filter(|s| !s.is_empty()) {
        return fetch_steam_review_pct(id).await;
    }
    let target = normalize_title(title);
    if target.is_empty() {
        return None;
    }
    let cache_key = format!("title:{target}");
    let cache =
        STEAM_PCT_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(cached) = guard.get(&cache_key)
    {
        return cached.clone();
    }
    let client = http_client().ok()?;
    let resp = client
        .get("https://store.steampowered.com/api/storesearch/")
        .query(&[("term", title), ("l", "english"), ("cc", "US")])
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .ok()?;
    let matched_id = if resp.status().is_success() {
        let val: serde_json::Value = resp.json().await.ok()?;
        val.get("items")
            .and_then(serde_json::Value::as_array)
            .and_then(|items| {
                items.iter().find_map(|item| {
                    let name = item.get("name")?.as_str()?;
                    let id = item.get("id")?.as_u64()?;
                    (normalize_title(name) == target).then(|| id.to_string())
                })
            })
    } else {
        None
    };
    let result = match matched_id {
        Some(id) => fetch_steam_review_pct(&id).await,
        None => None,
    };
    if let Ok(mut guard) = cache.lock() {
        guard.insert(cache_key, result.clone());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_match_picks_unique_title() {
        let items = vec![
            BackloggdGameMatch {
                id: 119133,
                slug: "elden-ring".into(),
                title: "Elden Ring".into(),
                year: "2022".into(),
            },
            BackloggdGameMatch {
                id: 240009,
                slug: "elden-ring-shadow-of-the-erdtree".into(),
                title: "Elden Ring: Shadow of the Erdtree".into(),
                year: "2024".into(),
            },
        ];
        let found = find_exact_match("ELDEN RING", &items);
        assert_eq!(found.map(|m| m.id), Some(119133));
        assert_eq!(find_exact_match("Elden", &items), None);
    }
}
