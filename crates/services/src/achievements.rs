//! Achievements across the library. Every answer a store gives
//! ([`Backend::achievements`]) is summed up per game in
//! `state/achievements.json`, which the stats page totals without asking
//! any store. Each game's unlock history there only grows: an unlock a
//! later answer leaves out (another account, a store that forgot it) stays,
//! with the earliest time known. After a session the game's achievements
//! are asked for again and, when `iroriAchievementNotices` is on, new
//! unlocks are announced.
//!
//! While a game runs, with notices on, unlocks are announced as they
//! happen ([`irori_core::Event::AchievementsUnlocked`], shown over the game by the UI).
//! Services follow the store's own signal where it has one
//! ([`irori_core::AchievementSignal`]: GOG's Galaxy service reports unlocks, Steam
//! writes the game's stats file) and ask nothing in between; otherwise
//! they ask every few minutes, and only during the session.
//!
//! With `iroriFileAchievements` on, games whose files hold an emulator's
//! achievements answer from those files instead of their store
//! ([`crate::file_achievements`]).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context as _, Result};
use irori_core::{Achievement, GameId, Notice, NoticeLevel, Paths, RA_GAME_ID_KEY, json_store};
use once_cell::sync::Lazy;
use parking_lot::{Mutex, RwLock};

use crate::Backend;
use crate::file_achievements::Answer;
pub use session::AchievementInterest;

use irori_file_achievements::index::new_unlocks;
pub use irori_file_achievements::index::{
    AchievementIndex, AchievementTotals, GameAchievements, Unlock,
};

/// Names an unlock notice lists before "and N more".
const NOTICE_NAMES: usize = 3;
/// Unlocks of a running game waiting for the UI, at most this many per game.
const LIVE_PER_GAME: usize = 50;

/// The index and where it lives.
pub(crate) struct AchievementStore {
    path: PathBuf,
    index: RwLock<Option<Arc<AchievementIndex>>>,
    /// One read-modify-write at a time.
    write: tokio::sync::Mutex<()>,
    dirty: std::sync::atomic::AtomicBool,
    sessions: session::Sessions,
    /// Unlocks a running game made that the UI hasn't shown yet, by game key.
    live: Mutex<HashMap<String, Vec<Achievement>>>,
}

impl Default for AchievementStore {
    fn default() -> Self {
        Self::at(Paths::get().state_dir().join("achievements.json"))
    }
}

impl AchievementStore {
    fn at(path: PathBuf) -> Self {
        Self {
            path,
            dirty: Default::default(),
            sessions: Default::default(),
            index: RwLock::new(None),
            write: tokio::sync::Mutex::new(()),
            live: Mutex::new(HashMap::new()),
        }
    }
}

static EMPTY_ACHIEVEMENT_INDEX: Lazy<Arc<AchievementIndex>> =
    Lazy::new(|| Arc::new(AchievementIndex::default()));

impl AchievementStore {
    pub(crate) fn cached(&self) -> Arc<AchievementIndex> {
        self.index
            .read()
            .clone()
            .unwrap_or_else(|| Arc::clone(&EMPTY_ACHIEVEMENT_INDEX))
    }

    pub(super) async fn current(&self) -> Arc<AchievementIndex> {
        if let Some(i) = self.index.read().clone() {
            return i;
        }
        let path = self.path.clone();
        let loaded: AchievementIndex =
            irori_core::task::spawn_blocking(move || json_store::read_or_default(&path))
                .await
                .unwrap_or_default();
        let loaded = Arc::new(loaded);
        let mut slot = self.index.write();
        slot.get_or_insert(loaded).clone()
    }
}

impl Backend {
    async fn fetch_achievements(&self, id: &GameId, language: &str) -> Result<Answer> {
        let primary = match self.file_achievements(id, language).await {
            Some(answer) => answer,
            None => {
                let store = self
                    .store(&id.runner)
                    .with_context(|| format!("{} is not available", id.runner.store_name()))?;
                store
                    .achievements(&id.app_name, language)
                    .await
                    .map(Into::into)
            }
        };

        let key = id.key();
        let title = self
            .game(id)
            .map(|g| g.title.clone())
            .unwrap_or_default();
        let app_name = id.app_name.clone();

        let (live_list, identity, partial) = match primary {
            Ok(ans) => (ans.list.as_ref().clone(), ans.identity, ans.partial),
            Err(_) => (Vec::new(), None, false),
        };

        // Run permanent vault merge + Achievement Watcher Next fallback + manual overrides + rotating backups
        // on the blocking pool so uninstalled games never lose their earned achievements.
        let finalized = self
            .spawn_blocking(move || {
                reconcile_permanent_vault(&key, &app_name, &title, live_list)
            })
            .await
            .context("reconciling permanent achievement vault")?;

        Ok(Answer {
            list: Arc::new(finalized),
            identity,
            partial,
        })
    }

    /// Manually marks an achievement as unlocked or locked in Irori's permanent vault
    /// (`manual_overrides.json` + rotating backup), returning the updated list immediately.
    pub async fn toggle_manual_achievement(
        &self,
        id: &GameId,
        ach_key: &str,
        unlock: bool,
    ) -> Result<Arc<Vec<Achievement>>> {
        let key = id.key();
        let ach_key_owned = ach_key.to_owned();
        let title = self
            .game(id)
            .map(|g| g.title.clone())
            .unwrap_or_default();
        let app_name = id.app_name.clone();

        let updated = self
            .spawn_blocking(move || {
                set_manual_override(&key, &ach_key_owned, unlock)?;
                Ok::<Vec<Achievement>, anyhow::Error>(reconcile_permanent_vault(
                    &key,
                    &app_name,
                    &title,
                    Vec::new(),
                ))
            })
            .await
            .context("toggling manual achievement override")??;

        let list = Arc::new(updated);
        let ans = Answer::from(list.as_ref().clone());
        let store = &self.achievement_store;
        let _one = store.write.lock().await;
        let mut index = store.current().await;
        AchievementIndex::update(&mut index, id.key(), ans.entry());
        store.persist(index).await;
        Ok(list)
    }

    /// A game's achievements from its store, recorded for the totals.
    pub async fn achievements(&self, id: &GameId, language: &str) -> Result<Arc<Vec<Achievement>>> {
        if let Some(answer) = self.session_answer(id, language) {
            return Ok(answer.list);
        }
        let fetched = self.fetch_achievements(id, language).await;
        let store = &self.achievement_store;
        let _one = store.write.lock().await;
        // A session may have published while this request waited on a store.
        if let Some(active) = self.session_answer(id, language) {
            return Ok(active.list);
        }
        let answer = fetched?;
        let key = id.key();
        if store.tracks_local(&key, answer.identity.is_some()) {
            return Ok(answer.list);
        }
        let mut index = store.current().await;
        AchievementIndex::update(&mut index, key, answer.entry());
        store.persist(index).await;
        Ok(answer.list)
    }

    /// What every game's achievements add up to, as last answered.
    pub async fn achievement_index(&self) -> Arc<AchievementIndex> {
        self.achievement_store.current().await
    }

    /// Last loaded achievement index snapshot without performing I/O.
    pub fn cached_achievement_index(&self) -> Arc<AchievementIndex> {
        self.achievement_store.cached()
    }

    /// Set or clear a game's manual RetroAchievements game ID override (`iroriRaGameId`),
    /// invalidating any cached achievement response for that game.
    pub async fn set_ra_game_id(&self, id: &GameId, ra_game_id: Option<u64>) -> Result<()> {
        let normalized = ra_game_id.filter(|v| *v > 0);
        let value = normalized.map(serde_json::Value::from);
        let settings = self.settings.clone();
        let save_id = id.clone();
        self.spawn_blocking(move || settings.set_game_value(&save_id, RA_GAME_ID_KEY, value))
            .await
            .context("saving manual RetroAchievements game id")?;
        if let Some(store) = self.store(&id.runner) {
            store.forget_achievements(&id.app_name).await;
        }
        Ok(())
    }

    /// How many of a game's achievements are unlocked, of how many, as last
    /// answered; `None` before an answer was read this run.
    pub fn achievement_progress(&self, id: &GameId) -> Option<(usize, usize)> {
        let index = self.achievement_store.index.read().clone()?;
        let game = index.games.get(&id.key())?;
        (!game.partial && game.total > 0).then_some((game.unlocked, game.total))
    }

    /// Every unlock of a game Irori has seen, newest first.
    pub async fn achievement_history(&self, id: &GameId) -> Vec<Unlock> {
        self.achievement_store
            .current()
            .await
            .games
            .get(&id.key())
            .map(|g| g.history.clone())
            .unwrap_or_default()
    }

    /// The unlocks a running game made since the UI last took them, oldest
    /// first (see [`irori_core::Event::AchievementsUnlocked`]).
    pub fn take_live_unlocks(&self, id: &GameId) -> Vec<Achievement> {
        self.achievement_store
            .live
            .lock()
            .remove(&id.key())
            .unwrap_or_default()
    }
}

/// Permanent local achievement vault under `%APPDATA%\irori\achievements\`:
/// - `vault/<sanitized_key>.json` keeps every game's full achievement list across uninstalls
/// - `manual_overrides.json` records user-toggled manual unlocks/relocks
/// - `backups/` retains the latest 10 rotating backup snapshots so unlocks are never lost
fn irori_achievements_root() -> std::path::PathBuf {
    irori_core::Paths::get().config.join("achievements")
}

fn sanitize_vault_key(game_key: &str) -> String {
    game_key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn vault_file_for(game_key: &str) -> std::path::PathBuf {
    irori_achievements_root()
        .join("vault")
        .join(format!("{}.json", sanitize_vault_key(game_key)))
}

fn manual_overrides_file() -> std::path::PathBuf {
    irori_achievements_root().join("manual_overrides.json")
}

type ManualOverridesMap =
    std::collections::BTreeMap<String, std::collections::BTreeMap<String, Option<String>>>;

fn load_manual_overrides() -> ManualOverridesMap {
    let path = manual_overrides_file();
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn set_manual_override(game_key: &str, ach_key: &str, unlock: bool) -> Result<()> {
    let mut map = load_manual_overrides();
    let entry = map.entry(game_key.to_owned()).or_default();
    let value = if unlock {
        let now = irori_core::util::unix_now() as i64;
        Some(irori_core::util::rfc3339_from_unix(now).unwrap_or_default())
    } else {
        None
    };
    entry.insert(ach_key.to_owned(), value);

    let path = manual_overrides_file();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(&map)?;
    std::fs::write(&path, &json)?;
    write_rotating_backup("manual_overrides", &json);
    Ok(())
}

fn load_vault(game_key: &str) -> Vec<Achievement> {
    let path = vault_file_for(game_key);
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_vault_if_changed(game_key: &str, list: &[Achievement]) {
    if list.is_empty() {
        return;
    }
    let path = vault_file_for(game_key);
    let Ok(new_json) = serde_json::to_string_pretty(list) else {
        return;
    };
    if let Ok(existing) = std::fs::read_to_string(&path)
        && existing == new_json
    {
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::write(&path, &new_json).is_ok() {
        write_rotating_backup(&sanitize_vault_key(game_key), &new_json);
    }
}

/// Writes a timestamped backup into `%APPDATA%\irori\achievements\backups\` and prunes
/// older backups beyond the 10 most recent per prefix.
fn write_rotating_backup(prefix: &str, contents: &str) {
    let backups_dir = irori_achievements_root().join("backups");
    if std::fs::create_dir_all(&backups_dir).is_err() {
        return;
    }
    let ts = irori_core::util::unix_now();
    let file_name = format!("{prefix}-{ts}.json");
    let _ = std::fs::write(backups_dir.join(file_name), contents);

    // Keep at most 10 backups for this prefix
    let match_prefix = format!("{prefix}-");
    let Ok(entries) = std::fs::read_dir(&backups_dir) else {
        return;
    };
    let mut matching: Vec<std::path::PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&match_prefix) && n.ends_with(".json"))
        })
        .collect();
    matching.sort();
    if matching.len() > 10 {
        for old in &matching[..matching.len() - 10] {
            let _ = std::fs::remove_file(old);
        }
    }
}

/// Merges live achievements, Achievement Watcher Next's snapshot, Irori's permanent vault, and manual overrides.
/// Guarantees that uninstalling a game NEVER erases its previously earned achievements.
fn reconcile_permanent_vault(
    game_key: &str,
    app_name: &str,
    title: &str,
    live: Vec<Achievement>,
) -> Vec<Achievement> {
    let vaulted = load_vault(game_key);

    // Choose base list: live -> Achievement Watcher Next snapshot -> permanent vault
    let mut base = if !live.is_empty() {
        live
    } else if let Some(aw_next) = read_aw_next_snapshot_achievements(app_name, title) {
        aw_next
    } else {
        vaulted.clone()
    };

    // Preserve any prior unlocks from the permanent vault (never regress unlocks on uninstall/reset)
    if !vaulted.is_empty() && !base.is_empty() {
        let mut vault_by_key: std::collections::HashMap<String, &Achievement> =
            std::collections::HashMap::new();
        for v in &vaulted {
            let k = if !v.key.is_empty() {
                v.key.clone()
            } else {
                v.id.clone()
            };
            vault_by_key.insert(k, v);
        }
        for a in &mut base {
            let k = if !a.key.is_empty() { &a.key } else { &a.id };
            if !a.is_unlocked()
                && let Some(prev) = vault_by_key.get(k)
                && prev.is_unlocked()
            {
                a.unlocked_at = prev.unlocked_at.clone();
                a.visible = true;
            }
        }
    }

    // Apply user's explicit manual unlock / relock overrides on top
    let overrides = load_manual_overrides();
    if let Some(game_ov) = overrides.get(game_key) {
        for a in &mut base {
            let k = if !a.key.is_empty() { &a.key } else { &a.id };
            if let Some(override_val) = game_ov.get(k) {
                match override_val {
                    Some(ts) => {
                        a.unlocked_at = Some(ts.clone());
                        a.visible = true;
                    }
                    None => {
                        a.unlocked_at = None;
                        a.hardcore_unlocked_at = None;
                    }
                }
            }
        }
    }

    // Persist updated permanent vault (with rotating backup when changed)
    save_vault_if_changed(game_key, &base);
    base
}

/// Reads preserved achievements for an uninstalled / non-Steam game from Achievement Watcher Next's
/// `%APPDATA%\Achievement Watcher Next\cache\library_snapshot\library.json`.
fn read_aw_next_snapshot_achievements(app_name: &str, title: &str) -> Option<Vec<Achievement>> {
    let appdata = std::env::var_os("APPDATA")?;
    let snap_path = std::path::PathBuf::from(appdata)
        .join("Achievement Watcher Next")
        .join("cache")
        .join("library_snapshot")
        .join("library.json");
    if !snap_path.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(&snap_path).ok()?;
    let root: serde_json::Value = serde_json::from_str(&text).ok()?;
    let games = root.get("games")?.as_array()?;

    let norm = |s: &str| -> String {
        s.to_ascii_lowercase()
            .replace("judgement", "judgment")
            .replace("gears of war", "gears")
            .replace("gears-of-war", "gears")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect()
    };

    let q_app = norm(app_name);
    let q_title = norm(title);

    let matched = games.iter().find(|g| {
        if let Some(gid) = g.get("appid").and_then(|v| v.as_str())
            && !app_name.is_empty()
            && gid.eq_ignore_ascii_case(app_name)
        {
            return true;
        }
        let Some(g_name) = g.get("name").and_then(|v| v.as_str()) else {
            return false;
        };
        let gn = norm(g_name);
        if gn.is_empty() {
            return false;
        }
        if !q_title.is_empty()
            && (gn == q_title
                || (gn.len() >= 5 && (gn.contains(&q_title) || q_title.contains(&gn))))
        {
            return true;
        }
        !q_app.is_empty()
            && (gn == q_app || (gn.len() >= 5 && (gn.contains(&q_app) || q_app.contains(&gn))))
    })?;

    let list = matched.pointer("/achievement/list")?.as_array()?;
    if list.is_empty() {
        return None;
    }

    let mut out = Vec::with_capacity(list.len());
    for (idx, item) in list.iter().enumerate() {
        let key = item
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| (idx + 1).to_string());
        let display_name = item
            .get("displayName")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&key)
            .to_owned();
        let description = item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let achieved = item
            .get("Achieved")
            .or_else(|| item.get("achieved"))
            .or_else(|| item.get("earned"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let unlock_time = item
            .get("UnlockTime")
            .or_else(|| item.get("unlockTime"))
            .or_else(|| item.get("earned_time"))
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let unlocked_at = if achieved {
            Some(if unlock_time > 0 {
                irori_core::util::rfc3339_from_unix(unlock_time).unwrap_or_default()
            } else {
                String::new()
            })
        } else {
            None
        };
        let hidden = match item.get("hidden") {
            Some(serde_json::Value::Bool(b)) => *b,
            Some(serde_json::Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
            Some(serde_json::Value::String(s)) => s == "1" || s.eq_ignore_ascii_case("true"),
            _ => false,
        };
        let normalize_icon = |raw: &str| -> String {
            if let Some(pos) = raw.find("/steamcommunity/public/images/apps/") {
                let rest = &raw[pos + "/steamcommunity/public/images/apps/".len()..];
                if !rest.is_empty() {
                    return format!(
                        "https://shared.fastly.steamstatic.com/community_assets/images/apps/{rest}"
                    );
                }
            }
            raw.to_owned()
        };
        let icon = normalize_icon(item.get("icon").and_then(|v| v.as_str()).unwrap_or(""));
        let icon_gray = item
            .get("icongray")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(&normalize_icon)
            .unwrap_or_else(|| icon.clone());
        let points = item
            .get("gamerscore")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        let rarity = item
            .get("rarityPercent")
            .or_else(|| item.get("rarity"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0) as f32;

        out.push(Achievement {
            id: key.clone(),
            key,
            visible: achieved || !hidden,
            name: display_name,
            description,
            image_unlocked: icon,
            image_locked: icon_gray,
            unlocked_at,
            rarity,
            points,
            source: Some(irori_core::AchievementSource::LocalFile),
            ..Default::default()
        });
    }

    Some(out)
}

/// The notice announcing `fresh` unlocks, if there are any.
pub fn unlock_notice(id: &GameId, title: &str, fresh: &[&Achievement]) -> Option<Notice> {
    let first = fresh.first()?;
    let names: Vec<&str> = fresh
        .iter()
        .take(NOTICE_NAMES)
        .map(|a| a.name.as_str())
        .collect();
    let names = names.join(", ");
    let more = fresh.len().saturating_sub(NOTICE_NAMES);
    let (title_key, message_key) = match (fresh.len(), more) {
        (1, _) => (
            "shell.notice.achievement_unlocked",
            "shell.notice.achievement_unlocked_message",
        ),
        (_, 0) => (
            "shell.notice.achievements_unlocked",
            "shell.notice.achievements_unlocked_message",
        ),
        _ => (
            "shell.notice.achievements_unlocked",
            "shell.notice.achievements_unlocked_more_message",
        ),
    };
    let english = if fresh.len() == 1 {
        format!("Achievement unlocked in {title}")
    } else {
        format!("{} achievements unlocked in {title}", fresh.len())
    };
    Some(
        Notice::new(NoticeLevel::Success, english)
            .message(if fresh.len() == 1 {
                first.name.clone()
            } else {
                names.clone()
            })
            .keys(
                title_key,
                Some(message_key),
                &[
                    ("title", title),
                    ("count", &fresh.len().to_string()),
                    ("name", &first.name),
                    ("names", &names),
                    ("more", &more.to_string()),
                ],
            )
            .game(id.clone()),
    )
}

mod record;
mod scan;
mod session;
mod watch;

#[cfg(test)]
use watch::{
    LIVE_FILES, LIVE_STORE, LIVE_XBOX_OK, LIVE_XBOX_RETRY, Source, live_poll_interval, oldest_first,
};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod watch_tests;
