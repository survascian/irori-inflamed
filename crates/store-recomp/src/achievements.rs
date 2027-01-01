//! Read-only ReXGlue local achievement discovery, prior-unlock preservation,
//! and live file-watch signals for installed PC recompilations.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use anyhow::Result;
use irori_core::util::rfc3339_from_unix;
use irori_core::{Achievement, AchievementSignal, AchievementSource};
use irori_file_achievements::rexglue;
use serde_json::Value;

use crate::RecompStore;
use crate::records::InstalledRecord;

const LOCAL_CACHE_LANG: &str = "local";

fn aw_next_snapshot_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    let p = PathBuf::from(appdata)
        .join("Achievement Watcher Next")
        .join("cache")
        .join("library_snapshot")
        .join("library.json");
    p.is_file().then_some(p)
}

fn norm_match_key(s: &str) -> String {
    let lower = s
        .to_ascii_lowercase()
        .replace("judgement", "judgment")
        .replace("gears of war", "gears")
        .replace("gears-of-war", "gears")
        .replace("reimagined", "")
        .replace("recompiled", "")
        .replace("pc-port", "")
        .replace("pcport", "")
        .replace("recomp", "")
        .replace("-pc", "")
        .replace("1", "");
    lower
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// Reads the full achievement list (unlocked + locked + real names, descriptions, icons, rarity)
/// for a recomp game from Achievement Watcher Next's `cache/library_snapshot/library.json`.
fn read_from_aw_next_snapshot(app_name: &str, title: &str) -> Option<Vec<Achievement>> {
    let snap_path = aw_next_snapshot_path()?;
    let text = std::fs::read_to_string(&snap_path).ok()?;
    let root: Value = serde_json::from_str(&text).ok()?;
    let games = root.get("games")?.as_array()?;

    let q_app = norm_match_key(app_name);
    let q_title = norm_match_key(title);

    let matched = games.iter().find(|g| {
        let Some(g_name) = g.get("name").and_then(|v| v.as_str()) else {
            return false;
        };
        let gn = norm_match_key(g_name);
        if gn.is_empty() {
            return false;
        }
        if !q_title.is_empty() && (gn == q_title || (gn.len() >= 5 && (gn.contains(&q_title) || q_title.contains(&gn)))) {
            return true;
        }
        if !q_app.is_empty() && (gn == q_app || (gn.len() >= 5 && (gn.contains(&q_app) || q_app.contains(&gn)))) {
            return true;
        }
        false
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
            Some(
                if unlock_time > 0 {
                    rfc3339_from_unix(unlock_time).unwrap_or_default()
                } else {
                    String::new()
                },
            )
        } else {
            None
        };
        let hidden = match item.get("hidden") {
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
            Some(Value::String(s)) => s == "1" || s.eq_ignore_ascii_case("true"),
            _ => false,
        };
        let icon = item
            .get("icon")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let icon_gray = item
            .get("icongray")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| icon.clone());
        let points = item
            .get("gamerscore")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;

        out.push(Achievement {
            id: key.clone(),
            key,
            visible: achieved || !hidden,
            name: display_name,
            description,
            image_unlocked: icon,
            image_locked: icon_gray,
            unlocked_at,
            points,
            source: Some(AchievementSource::LocalFile),
            ..Default::default()
        });
    }

    Some(out)
}

impl RecompStore {
    /// Per-port isolated directories checked for ReXGlue achievement files:
    /// `app_data_dir` (`RECOMPLAUNCHER_DATA`), `install_path`, and (if distinct
    /// and strictly inside `install_path`) the executable's parent directory.
    pub(crate) fn port_achievement_roots(
        &self,
        app_name: &str,
        rec: &InstalledRecord,
    ) -> Vec<PathBuf> {
        let mut roots = Vec::with_capacity(3);
        roots.push(self.layout.app_data_dir(app_name));
        let install_raw = rec.install_path.trim();
        if !install_raw.is_empty() {
            let install_dir = PathBuf::from(install_raw);
            roots.push(install_dir.clone());
            if let Some(exe) = rec.executable_path()
                && let Some(parent) = exe.parent()
                && parent != install_dir
                && parent.starts_with(&install_dir)
            {
                roots.push(parent.to_path_buf());
            }
        }
        roots
    }

    /// Read ReXGlue achievements for `app_name`, merging with previously
    /// recorded unlocks so missing, empty, or damaged files never error or
    /// drop prior unlocks.
    pub(crate) async fn read_achievements(&self, app_name: &str) -> Result<Vec<Achievement>> {
        let Some(rec) = self.record(app_name) else {
            return Ok(Vec::new());
        };
        let roots = self.port_achievement_roots(app_name, &rec);
        let cached = self
            .local_achievements
            .get(app_name, LOCAL_CACHE_LANG)
            .await
            .map(|c| c.list)
            .unwrap_or_default();

        let app_name_owned = app_name.to_owned();
        let title_owned = rec.title.clone();
        let live = match Self::blocking(move || {
            // 1. Prefer Achievement Watcher Next's full recomp achievement snapshot (covers PS4 Recomp like
            //    Bloodborne, all COGBox Gears titles, Forza Horizon 1, Uncharted, etc. with
            //    complete locked + unlocked lists and local icons).
            if let Some(aw_next_list) = read_from_aw_next_snapshot(&app_name_owned, &title_owned) {
                return Ok(Some(aw_next_list));
            }
            // 2. Fallback to standalone local ReXGlue/COGBox file discovery.
            rexglue::discover_in_dirs(&roots).map(|opt| opt.map(|set| set.achievements))
        })
        .await
        {
            Ok(Ok(Some(list))) => list,
            Ok(Ok(None)) => return Ok(cached),
            Ok(Err(e)) => {
                tracing::debug!("reading ReXGlue achievements for {app_name}: {e:#}");
                return Ok(cached);
            }
            Err(e) => {
                tracing::debug!("reading ReXGlue achievements task for {app_name}: {e:#}");
                return Ok(cached);
            }
        };

        let merged = merge_preserving_unlocks(live, cached);
        if !merged.is_empty() {
            self.local_achievements
                .put(app_name, LOCAL_CACHE_LANG, &merged)
                .await;
        }
        Ok(merged)
    }

    /// Watch targets for live unlock detection during an active session.
    /// Scoped strictly to Xbox 360 ports (or ports with unknown origin /
    /// existing ReXGlue achievement markers) so N64/PS2 ports pay zero watch
    /// overhead.
    pub(crate) async fn recomp_achievement_signal(&self, app_name: &str) -> AchievementSignal {
        let Some(rec) = self.record(app_name) else {
            return AchievementSignal::None;
        };
        let roots = self.port_achievement_roots(app_name, &rec);
        let maybe_x360 = is_x360_or_unknown_origin(rec.origin.as_deref());
        let mut paths = Self::blocking(move || {
            if !maybe_x360 && !rexglue::has_rexglue_markers(&roots) {
                return Vec::new();
            }
            rexglue::watch_paths(&roots)
        })
        .await
        .unwrap_or_default();

        if let Some(snap) = aw_next_snapshot_path()
            && !paths.contains(&snap)
        {
            paths.push(snap);
        }

        if paths.is_empty() {
            AchievementSignal::None
        } else {
            AchievementSignal::Files(paths)
        }
    }
}

fn is_x360_or_unknown_origin(origin: Option<&str>) -> bool {
    let Some(raw) = origin.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    matches!(
        raw.to_ascii_lowercase().as_str(),
        "x360" | "xbox360" | "xbox 360" | "xbox-360"
    )
}

/// Merge newly read local achievements with previously recorded ones, keeping
/// every prior unlock and the earliest valid timestamp for each ID.
fn merge_preserving_unlocks(
    mut live: Vec<Achievement>,
    cached: Vec<Achievement>,
) -> Vec<Achievement> {
    if cached.is_empty() {
        return live;
    }
    if live.is_empty() {
        return cached;
    }

    let mut prev_by_id: HashMap<String, Achievement> =
        cached.iter().map(|a| (a.id.clone(), a.clone())).collect();
    let mut live_ids = HashSet::with_capacity(live.len());

    for item in &mut live {
        live_ids.insert(item.id.clone());
        let Some(prev) = prev_by_id.remove(&item.id) else {
            continue;
        };
        if prev.is_unlocked() {
            let merged_time = rexglue::earlier_timestamp(
                prev.unlocked_at.as_deref(),
                item.unlocked_at.as_deref(),
            )
            .unwrap_or_default();
            item.unlocked_at = Some(merged_time);
            item.visible = true;
        }
        if item.name.starts_with("Achievement #")
            && !prev.name.is_empty()
            && !prev.name.starts_with("Achievement #")
        {
            item.name = prev.name;
        }
        if item.description.is_empty() && !prev.description.is_empty() {
            item.description = prev.description;
        }
        if item.points == 0 && prev.points > 0 {
            item.points = prev.points;
        }
        if item.image_unlocked.is_empty() && !prev.image_unlocked.is_empty() {
            item.image_unlocked = prev.image_unlocked;
        }
        if item.image_locked.is_empty() && !prev.image_locked.is_empty() {
            item.image_locked = prev.image_locked;
        }
    }

    // Preserve any previously unlocked achievement that disappeared from disk
    // (for example after a partial/truncated write or save reset).
    for prev in cached {
        if prev.is_unlocked() && !live_ids.contains(&prev.id) {
            live.push(prev);
        }
    }

    live
}
