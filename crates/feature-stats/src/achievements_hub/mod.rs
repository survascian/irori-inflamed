//! Dedicated Achievements Hub page: atmospheric Trophy Cabinet with Hunter
//! Level & tier medallions, 12-month unlock chart & streak, pinned favorite
//! trophies, Hall of Fame, paginated Games Directory (Compact / Rich Art cards,
//! store & status filters, hover tooltips, inline quick-peek), Unlock Timeline,
//! and Hunter's Queue ("Next to 100%").

mod render_hero;
mod render_sections;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use chrono::{Datelike as _, Local, NaiveDate};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, Size, WindowExt as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, FocusHandle, Hsla, InteractiveElement as _,
    IntoElement, ObjectFit, ParentElement as _, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription, Window, div,
    point, px, rems,
};
use irori_core::{GameId, GameInfo, Runner};
use irori_services::{AchievementIndex, AchievementTotals, Unlock};
use irori_ui::UiColors;
use irori_ui::art::LruImageCache;
use irori_ui::components::art_img;
use irori_ui::{backend, models};

use crate::stats::model::game_id;

pub(super) const RECENT_LIMIT: usize = 12;
pub(super) const RAREST_LIMIT: usize = 6;
pub(super) const GAMES_PER_PAGE: usize = 16;
pub(super) const TIMELINE_PER_PAGE: usize = 24;
pub(super) const MAX_PINNED: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum HubTab {
    #[default]
    Overview,
    Timeline,
    HuntersQueue,
}

impl HubTab {
    pub(super) const ALL: [Self; 3] = [Self::Overview, Self::Timeline, Self::HuntersQueue];

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Overview => "ach-tab-overview",
            Self::Timeline => "ach-tab-timeline",
            Self::HuntersQueue => "ach-tab-hunters",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Timeline => "Timeline",
            Self::HuntersQueue => "Hunter's Queue",
        }
    }

    pub(super) fn icon(self) -> IconName {
        match self {
            Self::Overview => IconName::Trophy,
            Self::Timeline => IconName::Clock,
            Self::HuntersQueue => IconName::Flag,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum CardStyle {
    #[default]
    Compact,
    RichArt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum HubFilter {
    #[default]
    All,
    Perfect,
    AlmostThere,
    InProgress,
    NotStarted,
}

impl HubFilter {
    pub(super) const ALL: [Self; 5] = [
        Self::All,
        Self::Perfect,
        Self::AlmostThere,
        Self::InProgress,
        Self::NotStarted,
    ];

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::All => "ach-filter-all",
            Self::Perfect => "ach-filter-perfect",
            Self::AlmostThere => "ach-filter-almost",
            Self::InProgress => "ach-filter-progress",
            Self::NotStarted => "ach-filter-unstarted",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Perfect => "100% Perfect",
            Self::AlmostThere => "Almost There",
            Self::InProgress => "In Progress",
            Self::NotStarted => "Not Started",
        }
    }

    pub(super) fn idx(self) -> usize {
        match self {
            Self::All => 0,
            Self::Perfect => 1,
            Self::AlmostThere => 2,
            Self::InProgress => 3,
            Self::NotStarted => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum HubSort {
    #[default]
    Completion,
    Recent,
    MostUnlocked,
    AlmostDone,
    Title,
}

impl HubSort {
    pub(super) const ALL: [Self; 5] = [
        Self::Completion,
        Self::Recent,
        Self::MostUnlocked,
        Self::AlmostDone,
        Self::Title,
    ];

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Completion => "ach-sort-completion",
            Self::Recent => "ach-sort-recent",
            Self::MostUnlocked => "ach-sort-unlocked",
            Self::AlmostDone => "ach-sort-almost",
            Self::Title => "ach-sort-title",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Completion => "Completion %",
            Self::Recent => "Recent",
            Self::MostUnlocked => "Most Unlocked",
            Self::AlmostDone => "Closest to 100%",
            Self::Title => "A–Z",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct TrophyTiers {
    pub(super) platinum: usize,
    pub(super) diamond: usize,
    pub(super) gold: usize,
    pub(super) silver: usize,
    pub(super) bronze: usize,
    pub(super) score: u64,
    pub(super) level: u32,
    pub(super) level_progress: f32,
    pub(super) rank_title: &'static str,
}

#[derive(Debug, Clone)]
pub(super) struct MonthBucket {
    pub(super) label: String,
    pub(super) count: usize,
}

#[derive(Clone)]
pub(super) struct MiniUnlock {
    pub(super) name: String,
    pub(super) icon: String,
    pub(super) at: String,
    pub(super) rarity: f32,
}

#[derive(Clone)]
pub(super) struct HubGameRow {
    pub(super) id: GameId,
    pub(super) key: String,
    pub(super) game: Arc<GameInfo>,
    pub(super) runner: Runner,
    pub(super) unlocked: usize,
    pub(super) total: usize,
    pub(super) percent: f32,
    pub(super) perfect: bool,
    pub(super) mastered: bool,
    pub(super) beaten: bool,
    pub(super) latest_ts: i64,
    pub(super) recent_unlocks: Vec<MiniUnlock>,
    pub(super) rarest: Option<MiniUnlock>,
}

#[derive(Clone)]
pub(super) struct ResolvedUnlock {
    pub(super) pin_key: String,
    pub(super) game_id: Option<GameId>,
    pub(super) game_title: String,
    pub(super) unlock: Unlock,
    pub(super) ts: i64,
    pub(super) month_label: String,
}

pub(super) fn runner_label(r: &Runner) -> &'static str {
    match format!("{r:?}").as_str() {
        "Steam" => "Steam",
        "Recomp" => "Recomp",
        "Emulation" => "Emulation",
        "Gog" => "GOG",
        "Epic" => "Epic",
        "Xbox" => "Xbox",
        "Amazon" => "Amazon",
        "Itch" => "itch.io",
        "BattleNet" => "Battle.net",
        "Riot" => "Riot",
        "Sideload" => "Standalone",
        _ => "Other",
    }
}

/// Rewrites deprecated/404 Steam legacy CDN achievement URLs
/// (`steamcdn-a.akamaihd.net` / `cdn.cloudflare.steamstatic.com` under
/// `/steamcommunity/public/images/apps/...`) to Valve's live Fastly CDN.
pub(super) fn normalize_achievement_icon_url(url: &str) -> String {
    let trimmed = url.trim();
    if let Some(pos) = trimmed.find("/steamcommunity/public/images/apps/") {
        let rest = &trimmed[pos + "/steamcommunity/public/images/apps/".len()..];
        if !rest.is_empty() {
            return format!(
                "https://shared.fastly.steamstatic.com/community_assets/images/apps/{rest}"
            );
        }
    }
    trimmed.to_owned()
}

fn icon_cache_dir() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(appdata)
            .join("irori")
            .join("achievements")
            .join("icons"),
    )
}

fn fnv1a_hex(s: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn file_uri_to_path(url: &str) -> Option<PathBuf> {
    let trimmed = url.trim();
    let stripped = trimmed
        .strip_prefix("file:///")
        .or_else(|| trimmed.strip_prefix("file://"))?;
    let mut decoded = String::with_capacity(stripped.len());
    let bytes = stripped.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            decoded.push(val as char);
            i += 3;
            continue;
        }
        decoded.push(bytes[i] as char);
        i += 1;
    }
    let p = PathBuf::from(decoded.replace('/', "\\"));
    p.is_file().then_some(p)
}

fn local_icon_cache_path(url: &str) -> Option<PathBuf> {
    let norm = normalize_achievement_icon_url(url);
    if !norm.starts_with("http://")
        && !norm.starts_with("https://")
        && !norm.starts_with("file://")
    {
        return None;
    }
    let dir = icon_cache_dir()?;
    let ext = norm
        .split('?')
        .next()
        .and_then(|u| u.rsplit('.').next())
        .filter(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "webp"))
        .unwrap_or("png");
    Some(dir.join(format!("{}.{ext}", fnv1a_hex(&norm))))
}

fn norm_lookup_str(s: &str) -> String {
    s.to_ascii_lowercase()
        .replace("judgement", "judgment")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// Loads rarity percentages from Achievement Watcher Next's `library.json` so uninstalled /
/// sideload / recomp games with `rarity == 0.0` in Irori's index still show
/// accurate rarity pills and contribute to Trophy Tiers.
fn load_aw_next_rarity_map() -> HashMap<(String, String), f32> {
    let mut map = HashMap::new();
    let Some(appdata) = std::env::var_os("APPDATA") else {
        return map;
    };
    let path = PathBuf::from(appdata)
        .join("Achievement Watcher Next")
        .join("cache")
        .join("library_snapshot")
        .join("library.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return map;
    };
    let Ok(root) = serde_json::from_str::<serde_json::Value>(&text) else {
        return map;
    };
    let Some(games) = root.get("games").and_then(|v| v.as_array()) else {
        return map;
    };
    for g in games {
        let g_title = g
            .get("name")
            .and_then(|v| v.as_str())
            .map(norm_lookup_str)
            .unwrap_or_default();
        let g_appid = g
            .get("appid")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        let Some(list) = g.pointer("/achievement/list").and_then(|v| v.as_array()) else {
            continue;
        };
        for item in list {
            let Some(rarity) = item
                .get("rarityPercent")
                .or_else(|| item.get("rarity"))
                .and_then(|v| v.as_f64())
                .filter(|&r| r > 0.0)
            else {
                continue;
            };
            let rarity = rarity as f32;
            let id_key = item
                .get("name")
                .and_then(|v| v.as_str())
                .map(norm_lookup_str)
                .unwrap_or_default();
            let disp_key = item
                .get("displayName")
                .and_then(|v| v.as_str())
                .map(norm_lookup_str)
                .unwrap_or_default();
            for gk in [&g_title, &g_appid] {
                if gk.is_empty() {
                    continue;
                }
                if !id_key.is_empty() {
                    map.insert((gk.clone(), id_key.clone()), rarity);
                }
                if !disp_key.is_empty() {
                    map.insert((gk.clone(), disp_key.clone()), rarity);
                }
            }
        }
    }
    map
}

fn lookup_aw_rarity(
    map: &HashMap<(String, String), f32>,
    game: &GameInfo,
    u: &Unlock,
) -> f32 {
    if u.rarity > 0.0 || map.is_empty() {
        return u.rarity;
    }
    let title_key = norm_lookup_str(&game.title);
    let app_key = game.app_name.trim().to_ascii_lowercase();
    let uid = norm_lookup_str(&u.id);
    let uname = norm_lookup_str(&u.name);
    // Also extract Steam appid from icon URL if present (e.g. /apps/5156290/...)
    let url_appid = u
        .icon
        .find("/apps/")
        .and_then(|pos| u.icon[pos + 6..].split('/').next())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    for gk in [&url_appid, &app_key, &title_key] {
        if gk.is_empty() {
            continue;
        }
        if !uid.is_empty()
            && let Some(&r) = map.get(&(gk.clone(), uid.clone()))
        {
            return r;
        }
        if !uname.is_empty()
            && let Some(&r) = map.get(&(gk.clone(), uname.clone()))
        {
            return r;
        }
    }
    0.0
}

fn pinned_trophies_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(appdata)
            .join("irori")
            .join("achievements")
            .join("pinned_trophies.json"),
    )
}

fn load_pinned_keys() -> Vec<String> {
    let Some(path) = pinned_trophies_path() else {
        return Vec::new();
    };
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default()
}

fn save_pinned_keys(keys: &[String]) {
    let Some(path) = pinned_trophies_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(keys) {
        let _ = std::fs::write(&path, json);
    }
}

fn compute_level_and_rank(score: u64) -> (u32, f32, &'static str) {
    // Smooth progression curve: each level needs 200 + level * 45 points.
    let mut level: u32 = 1;
    let mut remaining = score;
    loop {
        let need = 200 + u64::from(level) * 45;
        if remaining < need {
            let pct = (remaining as f32 / need as f32 * 100.0).clamp(0.0, 100.0);
            let rank = match level {
                1..=4 => "Novice",
                5..=9 => "Seeker",
                10..=19 => "Trophy Hunter",
                20..=34 => "Completionist",
                35..=49 => "Grandmaster",
                _ => "Living Legend",
            };
            return (level, pct, rank);
        }
        remaining -= need;
        level += 1;
    }
}

pub struct AchievementsHubView {
    pub(super) focus: FocusHandle,
    pub(super) scroll: ScrollHandle,
    pub(super) index: Option<Arc<AchievementIndex>>,
    pub(super) scanning: bool,
    pub(super) downloading_icons: bool,

    // UI navigation & view controls
    pub(super) tab: HubTab,
    pub(super) card_style: CardStyle,
    pub(super) filter: HubFilter,
    pub(super) store_filter: Option<Runner>,
    pub(super) sort: HubSort,
    pub(super) dir_page: usize,
    pub(super) timeline_page: usize,
    pub(super) expanded_peek: Option<String>,
    pub(super) search: Entity<InputState>,
    pub(super) images: Entity<LruImageCache>,
    /// Memoized resolved icon paths/URLs so scrolling never hits `fs::metadata`/`is_file` per frame.
    pub(super) icon_url_cache: RefCell<HashMap<String, String>>,
    /// Memoized RFC3339 -> short date strings so scrolling never re-parses dates/timezones per frame.
    pub(super) date_cache: RefCell<HashMap<String, SharedString>>,

    // Pinned trophies (persisted)
    pub(super) pinned_keys: Vec<String>,
    pub(super) pinned_resolved: Vec<ResolvedUnlock>,

    // Cached derived analytics & lists
    pub(super) totals: AchievementTotals,
    pub(super) tiers: TrophyTiers,
    pub(super) avg_pct: f32,
    pub(super) hero_backdrop_url: Option<String>,
    pub(super) monthly_activity: Vec<MonthBucket>,
    pub(super) best_month: Option<(String, usize)>,
    pub(super) longest_streak_days: usize,
    pub(super) rarest_spotlight: Option<ResolvedUnlock>,
    pub(super) recent_resolved: Vec<ResolvedUnlock>,
    pub(super) rarest_list: Vec<ResolvedUnlock>,
    pub(super) all_timeline: Vec<ResolvedUnlock>,
    pub(super) filtered_timeline_indices: Vec<usize>,
    pub(super) all_rows: Vec<HubGameRow>,
    pub(super) available_runners: Vec<Runner>,
    pub(super) perfect_indices: Vec<usize>,
    pub(super) hunters_indices: Vec<usize>,
    pub(super) filter_counts: [usize; 5],
    pub(super) filtered_indices: Vec<usize>,

    _subscriptions: Vec<Subscription>,
}

impl AchievementsHubView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search games or achievements…")
        });
        let library = models(cx).library.clone();
        let subscriptions = vec![
            cx.subscribe_in(&search, window, |this, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.dir_page = 0;
                    this.timeline_page = 0;
                    this.recompute_filtered(cx);
                    this.scroll_to_top();
                    cx.notify();
                }
            }),
            cx.observe_in(&library, window, |this, _, _, cx| {
                this.recompute_all(cx);
                cx.notify();
            }),
            cx.observe(&irori_ui::art::art_store(cx), |_, _, cx| cx.notify()),
        ];

        let mut view = Self {
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            index: None,
            scanning: false,
            downloading_icons: false,
            tab: HubTab::Overview,
            card_style: CardStyle::RichArt,
            filter: HubFilter::All,
            store_filter: None,
            sort: HubSort::Completion,
            dir_page: 0,
            timeline_page: 0,
            expanded_peek: None,
            search,
            images: LruImageCache::new(512, cx),
            icon_url_cache: RefCell::new(HashMap::new()),
            date_cache: RefCell::new(HashMap::new()),
            pinned_keys: load_pinned_keys(),
            pinned_resolved: Vec::new(),
            totals: AchievementTotals::default(),
            tiers: TrophyTiers::default(),
            avg_pct: 0.0,
            hero_backdrop_url: None,
            monthly_activity: Vec::new(),
            best_month: None,
            longest_streak_days: 0,
            rarest_spotlight: None,
            recent_resolved: Vec::new(),
            rarest_list: Vec::new(),
            all_timeline: Vec::new(),
            filtered_timeline_indices: Vec::new(),
            all_rows: Vec::new(),
            available_runners: Vec::new(),
            perfect_indices: Vec::new(),
            hunters_indices: Vec::new(),
            filter_counts: [0; 5],
            filtered_indices: Vec::new(),
            _subscriptions: subscriptions,
        };
        view.reload(cx);
        view
    }

    pub(super) fn scroll_to_top(&self) {
        self.scroll.set_offset(point(px(0.), px(0.)));
    }

    pub(super) fn toggle_pin(&mut self, pin_key: String, cx: &mut Context<Self>) {
        if let Some(pos) = self.pinned_keys.iter().position(|k| k == &pin_key) {
            self.pinned_keys.remove(pos);
        } else {
            if self.pinned_keys.len() >= MAX_PINNED {
                self.pinned_keys.remove(0);
            }
            self.pinned_keys.push(pin_key);
        }
        save_pinned_keys(&self.pinned_keys);
        self.resolve_pinned();
        cx.notify();
    }

    pub(super) fn is_pinned(&self, pin_key: &str) -> bool {
        self.pinned_keys.iter().any(|k| k == pin_key)
    }

    fn resolve_pinned(&mut self) {
        let by_key: HashMap<&str, &ResolvedUnlock> = self
            .all_timeline
            .iter()
            .map(|u| (u.pin_key.as_str(), u))
            .collect();
        self.pinned_resolved = self
            .pinned_keys
            .iter()
            .filter_map(|k| by_key.get(k.as_str()).map(|&u| u.clone()))
            .collect();
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let b = backend(cx);
        let task = irori_ui::state::run_infallible(cx, async move { b.achievement_index().await });
        cx.spawn(async move |this, cx| {
            if let Some(index) = task.await {
                let _ = this.update(cx, |this, cx| {
                    this.index = Some(index);
                    this.recompute_all(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn scan_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.scanning {
            return;
        }
        let files = backend(cx).settings.app().file_achievements;
        let lib = models(cx).library.read(cx);
        let ids: Vec<GameId> = lib
            .snapshot
            .all_games()
            .filter(|g| files || g.runner() != Runner::Sideload)
            .filter(|g| {
                let id = g.id();
                g.is_installed
                    || g.runner() == Runner::Recomp
                    || lib
                        .user
                        .playtime
                        .get(&id.key())
                        .is_some_and(|p| p.total_minutes > 0)
            })
            .map(|g| g.id())
            .collect();

        self.scanning = true;
        cx.notify();

        let b = backend(cx);
        let task = irori_ui::state::run_infallible(cx, async move {
            (b.scan_achievements(ids).await, b.achievement_index().await)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.scanning = false;
                if let Some((found, index)) = result {
                    this.index = Some(index);
                    this.recompute_all(cx);
                    let msg = if found == 1 {
                        "Scanned achievements for 1 game".to_string()
                    } else {
                        format!("Scanned achievements for {found} games")
                    };
                    window.push_notification(Notification::success(msg), cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn recompute_all(&mut self, cx: &Context<Self>) {
        let library = models(cx).library.read(cx).snapshot.clone();
        let Some(index) = self.index.as_ref() else {
            self.totals = AchievementTotals::default();
            self.tiers = TrophyTiers::default();
            self.all_rows.clear();
            self.all_timeline.clear();
            self.filtered_indices.clear();
            self.filtered_timeline_indices.clear();
            return;
        };

        self.totals = index.totals(
            |k| game_id(k).is_some_and(|id| library.get(&id).is_some()),
            RECENT_LIMIT,
        );

        let aw_rarities = load_aw_next_rarity_map();

        let mut rows = Vec::new();
        let mut all_timeline: Vec<ResolvedUnlock> = Vec::new();
        let mut all_rare: Vec<ResolvedUnlock> = Vec::new();
        let mut tiers = TrophyTiers::default();
        let mut runner_set: Vec<Runner> = Vec::new();
        let mut unlock_days: BTreeSet<NaiveDate> = BTreeSet::new();
        let mut month_counts: BTreeMap<(i32, u32), usize> = BTreeMap::new();

        for (key, rec) in &index.games {
            if rec.total == 0 {
                continue;
            }
            let Some(id) = game_id(key) else {
                continue;
            };
            let Some(game) = library.get(&id) else {
                continue;
            };
            let runner = game.runner();
            if !runner_set.contains(&runner) {
                runner_set.push(runner.clone());
            }

            let perfect = rec.is_perfect();
            if perfect {
                tiers.platinum += 1;
            }

            let unlocks = if rec.history.is_empty() {
                &rec.recent
            } else {
                &rec.history
            };
            let mut game_rarest: Option<MiniUnlock> = None;
            for u in unlocks {
                let mut u_enriched = u.clone();
                if u_enriched.rarity <= 0.0 {
                    u_enriched.rarity = lookup_aw_rarity(&aw_rarities, game, u);
                }
                if u_enriched.rarity > 0.0 && u_enriched.rarity < 5.0 {
                    tiers.diamond += 1;
                } else if u_enriched.rarity > 0.0 && u_enriched.rarity < 15.0 {
                    tiers.gold += 1;
                } else if u_enriched.rarity > 0.0 && u_enriched.rarity < 40.0 {
                    tiers.silver += 1;
                } else {
                    tiers.bronze += 1;
                }
                if u_enriched.rarity > 0.0
                    && game_rarest
                        .as_ref()
                        .is_none_or(|cur| u_enriched.rarity < cur.rarity)
                {
                    game_rarest = Some(MiniUnlock {
                        name: u_enriched.name.clone(),
                        icon: u_enriched.icon.clone(),
                        at: u_enriched.at.clone(),
                        rarity: u_enriched.rarity,
                    });
                }

                let ts = irori_core::util::parse_rfc3339(&u_enriched.at).unwrap_or(0);
                let month_label = if ts > 0 {
                    if let Some(dt) = chrono::DateTime::from_timestamp(ts, 0) {
                        let local = dt.with_timezone(&Local).date_naive();
                        unlock_days.insert(local);
                        *month_counts.entry((local.year(), local.month())).or_insert(0) += 1;
                        local.format("%B %Y").to_string()
                    } else {
                        "Undated".to_string()
                    }
                } else {
                    "Undated".to_string()
                };

                let resolved = ResolvedUnlock {
                    pin_key: format!("{key}::{}", u_enriched.id),
                    game_id: Some(id.clone()),
                    game_title: game.title.clone(),
                    unlock: u_enriched.clone(),
                    ts,
                    month_label,
                };
                if u_enriched.rarity > 0.0 {
                    all_rare.push(resolved.clone());
                }
                all_timeline.push(resolved);
            }

            let percent = (rec.unlocked as f32 / rec.total as f32 * 100.0).clamp(0.0, 100.0);
            let latest_ts = rec
                .recent
                .first()
                .and_then(|u| irori_core::util::parse_rfc3339(&u.at))
                .unwrap_or(0);
            let recent_unlocks = rec
                .recent
                .iter()
                .take(5)
                .map(|u| MiniUnlock {
                    name: u.name.clone(),
                    icon: u.icon.clone(),
                    at: u.at.clone(),
                    rarity: lookup_aw_rarity(&aw_rarities, game, u),
                })
                .collect();
            let rarest = game_rarest.or_else(|| {
                rec.rarest.as_ref().map(|u| MiniUnlock {
                    name: u.name.clone(),
                    icon: u.icon.clone(),
                    at: u.at.clone(),
                    rarity: lookup_aw_rarity(&aw_rarities, game, u),
                })
            });

            rows.push(HubGameRow {
                id,
                key: key.clone(),
                game: game.clone(),
                runner,
                unlocked: rec.unlocked,
                total: rec.total,
                percent,
                perfect,
                mastered: rec.is_mastered(),
                beaten: rec.beaten,
                latest_ts,
                recent_unlocks,
                rarest,
            });
        }

        // Trophy score & hunter level
        tiers.score = (tiers.platinum as u64) * 100
            + (tiers.diamond as u64) * 50
            + (tiers.gold as u64) * 25
            + (tiers.silver as u64) * 10
            + (tiers.bronze as u64) * 5;
        let (lvl, lvl_pct, rank) = compute_level_and_rank(tiers.score);
        tiers.level = lvl;
        tiers.level_progress = lvl_pct;
        tiers.rank_title = rank;
        self.tiers = tiers;

        // 12-month bar chart buckets + best month
        let today = Local::now().date_naive();
        let mut monthly = Vec::with_capacity(12);
        let mut y = today.year();
        let mut m = today.month() as i32;
        let mut ym_list = Vec::with_capacity(12);
        for _ in 0..12 {
            ym_list.push((y, m as u32));
            m -= 1;
            if m == 0 {
                m = 12;
                y -= 1;
            }
        }
        ym_list.reverse();
        let month_abbr = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        for (yr, mo) in ym_list {
            let count = month_counts.get(&(yr, mo)).copied().unwrap_or(0);
            let label = month_abbr
                .get((mo.saturating_sub(1)) as usize)
                .copied()
                .unwrap_or("")
                .to_string();
            monthly.push(MonthBucket { label, count });
        }
        self.monthly_activity = monthly;
        self.best_month = month_counts
            .iter()
            .max_by_key(|(_, c)| **c)
            .filter(|(_, c)| **c > 0)
            .map(|(&(yr, mo), &c)| {
                let m_name = month_abbr
                    .get((mo.saturating_sub(1)) as usize)
                    .copied()
                    .unwrap_or("");
                (format!("{m_name} {yr}"), c)
            });

        // Longest daily unlock streak
        let mut longest = 0usize;
        let mut cur = 0usize;
        let mut prev: Option<NaiveDate> = None;
        for d in &unlock_days {
            if prev.is_some_and(|p| *d == p.succ_opt().unwrap_or(*d)) {
                cur += 1;
            } else {
                cur = 1;
            }
            if cur > longest {
                longest = cur;
            }
            prev = Some(*d);
        }
        self.longest_streak_days = longest;

        // Sort timeline newest-first and rarest lowest-rarity-first
        all_timeline.sort_by(|a, b| b.ts.cmp(&a.ts).then_with(|| a.unlock.name.cmp(&b.unlock.name)));
        all_rare.sort_by(|a, b| a.unlock.rarity.total_cmp(&b.unlock.rarity));
        all_rare.truncate(RAREST_LIMIT);

        self.rarest_spotlight = all_rare.first().cloned();
        self.rarest_list = all_rare;
        self.recent_resolved = all_timeline.iter().take(RECENT_LIMIT).cloned().collect();
        self.all_timeline = all_timeline;
        self.resolve_pinned();

        // Pick atmospheric hero backdrop from most recently perfected or recently unlocked game
        let backdrop_row = rows
            .iter()
            .filter(|r| r.perfect)
            .max_by_key(|r| r.latest_ts)
            .or_else(|| rows.iter().max_by_key(|r| r.latest_ts));
        self.hero_backdrop_url = backdrop_row.and_then(|r| {
            r.game
                .art_background
                .clone()
                .or_else(|| r.game.art_wide.clone())
                .or_else(|| r.game.art_cover.clone())
        });

        self.avg_pct = if rows.is_empty() {
            0.0
        } else {
            rows.iter().map(|r| r.percent).sum::<f32>() / rows.len() as f32
        };

        let mut perfect_indices = Vec::new();
        let mut hunters_indices = Vec::new();
        for (ix, r) in rows.iter().enumerate() {
            if r.perfect {
                perfect_indices.push(ix);
            } else {
                let rem = r.total.saturating_sub(r.unlocked);
                if r.unlocked > 0 && (rem <= 5 || r.percent >= 70.0) {
                    hunters_indices.push(ix);
                }
            }
        }
        perfect_indices.sort_by(|&a, &b| rows[b].latest_ts.cmp(&rows[a].latest_ts));
        hunters_indices.sort_by(|&a, &b| {
            let rem_a = rows[a].total.saturating_sub(rows[a].unlocked);
            let rem_b = rows[b].total.saturating_sub(rows[b].unlocked);
            rem_a
                .cmp(&rem_b)
                .then_with(|| rows[b].percent.total_cmp(&rows[a].percent))
        });

        self.available_runners = runner_set;
        self.all_rows = rows;
        self.perfect_indices = perfect_indices;
        self.hunters_indices = hunters_indices;

        self.recompute_filtered(cx);
    }

    pub(super) fn matches_filter(r: &HubGameRow, f: HubFilter) -> bool {
        match f {
            HubFilter::All => true,
            HubFilter::Perfect => r.perfect,
            HubFilter::AlmostThere => !r.perfect && r.percent >= 75.0,
            HubFilter::InProgress => !r.perfect && r.unlocked > 0,
            HubFilter::NotStarted => r.unlocked == 0,
        }
    }

    pub(super) fn recompute_filtered(&mut self, cx: &Context<Self>) {
        let query = self.search.read(cx).value().trim().to_ascii_lowercase();

        // Update filter counts respecting store_filter
        let mut counts = [0usize; 5];
        for r in &self.all_rows {
            if self.store_filter.as_ref().is_some_and(|sf| &r.runner != sf) {
                continue;
            }
            counts[HubFilter::All.idx()] += 1;
            if r.perfect {
                counts[HubFilter::Perfect.idx()] += 1;
            } else {
                if r.percent >= 75.0 {
                    counts[HubFilter::AlmostThere.idx()] += 1;
                }
                if r.unlocked > 0 {
                    counts[HubFilter::InProgress.idx()] += 1;
                } else {
                    counts[HubFilter::NotStarted.idx()] += 1;
                }
            }
        }
        self.filter_counts = counts;

        let store_filter = self.store_filter.as_ref();
        let mut indices: Vec<usize> = self
            .all_rows
            .iter()
            .enumerate()
            .filter(|(_, r)| store_filter.is_none_or(|sf| &r.runner == sf))
            .filter(|(_, r)| Self::matches_filter(r, self.filter))
            .filter(|(_, r)| query.is_empty() || r.game.title.to_ascii_lowercase().contains(&query))
            .map(|(ix, _)| ix)
            .collect();

        let rows = &self.all_rows;
        match self.sort {
            HubSort::Completion => indices.sort_by(|&a, &b| {
                rows[b]
                    .percent
                    .total_cmp(&rows[a].percent)
                    .then_with(|| rows[b].unlocked.cmp(&rows[a].unlocked))
                    .then_with(|| rows[a].game.title.cmp(&rows[b].game.title))
            }),
            HubSort::Recent => indices.sort_by(|&a, &b| {
                rows[b]
                    .latest_ts
                    .cmp(&rows[a].latest_ts)
                    .then_with(|| rows[b].percent.total_cmp(&rows[a].percent))
            }),
            HubSort::MostUnlocked => indices.sort_by(|&a, &b| {
                rows[b]
                    .unlocked
                    .cmp(&rows[a].unlocked)
                    .then_with(|| rows[b].percent.total_cmp(&rows[a].percent))
            }),
            HubSort::AlmostDone => indices.sort_by(|&a, &b| {
                let rem_a = rows[a].total.saturating_sub(rows[a].unlocked);
                let rem_b = rows[b].total.saturating_sub(rows[b].unlocked);
                rows[a]
                    .perfect
                    .cmp(&rows[b].perfect)
                    .then_with(|| rem_a.cmp(&rem_b))
                    .then_with(|| rows[b].percent.total_cmp(&rows[a].percent))
            }),
            HubSort::Title => indices.sort_by(|&a, &b| {
                rows[a]
                    .game
                    .title
                    .to_ascii_lowercase()
                    .cmp(&rows[b].game.title.to_ascii_lowercase())
            }),
        }
        self.filtered_indices = indices;

        let max_dir_page = self.filtered_indices.len().saturating_sub(1) / GAMES_PER_PAGE;
        if self.dir_page > max_dir_page {
            self.dir_page = max_dir_page;
        }

        // Filter timeline by achievement name OR game title
        self.filtered_timeline_indices = self
            .all_timeline
            .iter()
            .enumerate()
            .filter(|(_, u)| {
                query.is_empty()
                    || u.unlock.name.to_ascii_lowercase().contains(&query)
                    || u.game_title.to_ascii_lowercase().contains(&query)
            })
            .map(|(ix, _)| ix)
            .collect();
        let max_tl_page = self.filtered_timeline_indices.len().saturating_sub(1) / TIMELINE_PER_PAGE;
        if self.timeline_page > max_tl_page {
            self.timeline_page = max_tl_page;
        }
    }

    pub(super) fn download_missing_icons(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.downloading_icons {
            return;
        }
        let is_cacheable = |u: &str| {
            u.starts_with("http://") || u.starts_with("https://") || u.starts_with("file://")
        };
        let mut unique_urls: BTreeSet<String> = BTreeSet::new();
        for u in &self.all_timeline {
            if is_cacheable(&u.unlock.icon) {
                unique_urls.insert(u.unlock.icon.clone());
            }
        }
        for r in &self.all_rows {
            for u in &r.recent_unlocks {
                if is_cacheable(&u.icon) {
                    unique_urls.insert(u.icon.clone());
                }
            }
            if let Some(rare) = &r.rarest
                && is_cacheable(&rare.icon)
            {
                unique_urls.insert(rare.icon.clone());
            }
        }
        // Also collect recomp/local icons from Achievement Watcher Next's library_snapshot so
        // Gears of War 2, Forza Horizon, Bloodborne, etc. are cached permanently.
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let aw_path = PathBuf::from(appdata)
                .join("Achievement Watcher Next")
                .join("cache")
                .join("library_snapshot")
                .join("library.json");
            if let Ok(text) = std::fs::read_to_string(&aw_path)
                && let Ok(root) = serde_json::from_str::<serde_json::Value>(&text)
                && let Some(games) = root.get("games").and_then(|v| v.as_array())
            {
                for g in games {
                    if let Some(list) = g.pointer("/achievement/list").and_then(|v| v.as_array()) {
                        for item in list {
                            if let Some(ic) = item.get("icon").and_then(|v| v.as_str())
                                && is_cacheable(ic)
                            {
                                unique_urls.insert(ic.to_owned());
                            }
                        }
                    }
                }
            }
        }

        let mut to_download: Vec<(String, String, PathBuf)> = Vec::new();
        let mut already_cached = 0usize;
        for raw in unique_urls {
            let Some(dest) = local_icon_cache_path(&raw) else {
                continue;
            };
            if dest.is_file()
                && std::fs::metadata(&dest).is_ok_and(|m| m.len() > 0)
            {
                already_cached += 1;
                continue;
            }
            let norm = normalize_achievement_icon_url(&raw);
            to_download.push((norm, raw, dest));
        }

        if to_download.is_empty() {
            window.push_notification(
                Notification::success(format!(
                    "All {already_cached} achievement icons are already cached locally"
                )),
                cx,
            );
            return;
        }

        self.downloading_icons = true;
        cx.notify();

        let task = irori_ui::state::run_infallible(cx, async move {
            if let Some(dir) = icon_cache_dir() {
                let _ = tokio::fs::create_dir_all(&dir).await;
            }
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(12))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new());
            let sem = Arc::new(tokio::sync::Semaphore::new(12));
            let mut handles = Vec::with_capacity(to_download.len());
            for (norm, raw, dest) in to_download {
                let client = client.clone();
                let sem = sem.clone();
                handles.push(tokio::spawn(async move {
                    let _permit = sem.acquire().await.ok()?;
                    if let Some(local_src) = file_uri_to_path(&raw) {
                        if tokio::fs::copy(&local_src, &dest).await.is_ok() {
                            return Some(true);
                        }
                        return Some(false);
                    }
                    let mut candidates = vec![norm];
                    if raw != candidates[0] {
                        candidates.push(raw);
                    }
                    for url in candidates {
                        if let Ok(resp) = client.get(&url).send().await
                            && resp.status().is_success()
                            && let Ok(bytes) = resp.bytes().await
                            && !bytes.is_empty()
                        {
                            if tokio::fs::write(&dest, &bytes).await.is_ok() {
                                return Some(true);
                            }
                        }
                    }
                    Some(false)
                }));
            }
            let mut downloaded = 0usize;
            let mut failed = 0usize;
            for h in handles {
                match h.await {
                    Ok(Some(true)) => downloaded += 1,
                    _ => failed += 1,
                }
            }
            (downloaded, failed, already_cached)
        });

        cx.spawn_in(window, async move |this, cx| {
            let res = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.downloading_icons = false;
                this.icon_url_cache.borrow_mut().clear();
                if let Some((downloaded, failed, cached)) = res {
                    let msg = if failed == 0 {
                        format!(
                            "Downloaded {downloaded} achievement icons ({cached} already cached)"
                        )
                    } else {
                        format!(
                            "Downloaded {downloaded} achievement icons ({failed} unavailable, {cached} cached)"
                        )
                    };
                    window.push_notification(Notification::success(msg), cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn format_short_date(&self, raw: &str) -> SharedString {
        if raw.is_empty() {
            return SharedString::default();
        }
        if let Some(cached) = self.date_cache.borrow().get(raw) {
            return cached.clone();
        }
        let formatted: SharedString = irori_core::util::parse_rfc3339(raw)
            .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0))
            .map(|d| crate::stats::text::short_date(d.with_timezone(&Local).date_naive()))
            .unwrap_or_default();
        self.date_cache
            .borrow_mut()
            .insert(raw.to_string(), formatted.clone());
        formatted
    }

    pub(super) fn achievement_icon(
        &self,
        icon_url: &str,
        icon_px: u32,
        size_rem: f32,
        accent: Option<Hsla>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = UiColors::of(cx);
        let radius = cx.theme().radius;
        let resolved_url: String = if icon_url.is_empty() {
            String::new()
        } else if let Some(cached) = self.icon_url_cache.borrow().get(icon_url) {
            cached.clone()
        } else {
            let resolved =
                if let Some(local) = local_icon_cache_path(icon_url).filter(|p| p.is_file()) {
                    local.to_string_lossy().into_owned()
                } else if let Some(local_src) = file_uri_to_path(icon_url) {
                    local_src.to_string_lossy().into_owned()
                } else {
                    normalize_achievement_icon_url(icon_url)
                };
            self.icon_url_cache
                .borrow_mut()
                .insert(icon_url.to_string(), resolved.clone());
            resolved
        };
        let image = (!resolved_url.is_empty())
            .then(|| art_img(&resolved_url, icon_px, true, cx))
            .flatten();
        let (bg, border, fg) = match accent {
            Some(a) => (a.opacity(0.14), Some(a.opacity(0.36)), c.warn_fg),
            None => (c.muted_bg, None, c.muted),
        };
        div()
            .size(rems(size_rem))
            .flex_shrink_0()
            .rounded(radius)
            .overflow_hidden()
            .bg(bg)
            .when_some(border, |d, b| d.border_1().border_color(b))
            .map(|d| match image {
                Some(img) => d.child(
                    img.image_cache(&self.images)
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                ),
                None => d.flex().items_center().justify_center().child(
                    Icon::new(IconName::Trophy)
                        .with_size(if accent.is_some() {
                            Size::Small
                        } else {
                            Size::XSmall
                        })
                        .text_color(fg),
                ),
            })
            .into_any_element()
    }
}

impl Render for AchievementsHubView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let icon_px = f32::from((window.rem_size() * 2.5 * window.scale_factor()).ceil()) as u32;
        let body = match self.tab {
            HubTab::Overview => self.render_overview_tab(icon_px, cx),
            HubTab::Timeline => self.render_timeline_tab(icon_px, cx),
            HubTab::HuntersQueue => self.render_hunters_tab(icon_px, cx),
        };

        v_flex()
            .id("achievements-hub")
            .track_focus(&self.focus)
            .size_full()
            .min_h_0()
            .child(self.render_header(cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        div()
                            .id("achievements-hub-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(
                                v_flex()
                                    .w_full()
                                    .max_w(rems(84.))
                                    .mx_auto()
                                    .px_6()
                                    .py_5()
                                    .gap_4()
                                    .child(body),
                            ),
                    )
                    .vertical_scrollbar(&self.scroll),
            )
    }
}
