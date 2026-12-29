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

    let recent_pt_id = existing
        .get("most_recent_playthrough_id")
        .and_then(|v| v.as_i64());
    let mut pt_obj = recent_pt_id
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
