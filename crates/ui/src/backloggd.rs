//! Native GPUI "Backloggd it…" log & review modal, modelled after Backloggd's
//! own log editor with automatic live catalog verification & manual search picker.

use chrono::{Datelike as _, Local, NaiveDate, Weekday};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Subscription, Window, div, px, rems,
};
use irori_core::GameId;
use irori_services::backloggd::{
    self, BackloggdEntry, BackloggdGameMatch, BackloggdOwnership, BackloggdPlayStatus, PLATFORMS,
    PLAYED_ON_EXTRAS, RemoteLogData, SyncOutcome, delete_entry, find_exact_match,
    format_for_clipboard, load_entry, load_session_cookie, save_entry, save_session_cookie,
};

use crate::components::{art_img, physical_width};
use crate::state::run_infallible;
use crate::{backend, models};

/// Monochrome 24x24 SVG matching Backloggd's geometric "B" + rounded underline logo.
const BACKLOGGD_LOGO_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path fill-rule="evenodd" d="M5.2 2h8c3.2 0 4.8 1.5 4.8 4 0 1.7-1 2.9-2.4 3.4 1.9.5 3.2 1.9 3.2 4 0 2.6-2 4-5.2 4H5.2V2zm4.1 3v3.2h3.3c1.2 0 1.9-.6 1.9-1.6S13.8 5 12.6 5H9.3zm0 6v3.5H13c1.4 0 2.2-.6 2.2-1.7s-.8-1.8-2.2-1.8H9.3z"/><rect x="5.2" y="19.7" width="13.6" height="2.4" rx="0.85"/></svg>"#;

/// Custom Backloggd logo icon (bold geometric "B" with underline bar).
pub fn backloggd_icon() -> Icon {
    Icon::default().data(BACKLOGGD_LOGO_SVG)
}

/// Open the native GPUI "Backloggd it…" log & review dialog for `id`.
pub fn open_backloggd_dialog(id: GameId, window: &mut Window, cx: &mut App) {
    let title = models(cx)
        .library
        .read(cx)
        .snapshot
        .get(&id)
        .map(|g| g.title.clone())
        .unwrap_or_else(|| id.app_name.to_string());
    let view = cx.new(|cx| BackloggdModal::new(id, title, window, cx));
    let target_w = window.rem_size() * 64.0;
    let max_w = (window.viewport_size().width - px(48.0)).max(window.rem_size() * 38.0);
    let raw_w: f32 = target_w.min(max_w).into();
    let width = px((raw_w / 2.0).round() * 2.0);
    window.open_dialog(cx, move |dialog, _, _| {
        dialog.title("Backloggd Log").w(width).child(view.clone())
    });
}

/// Open the native GPUI Backloggd log & review dialog directly for a Backloggd
/// game (e.g. clicked from the Backloggd sidebar page), even if not in Irori's library.
pub fn open_backloggd_dialog_for_game(
    game_id: Option<u64>,
    slug: String,
    title: String,
    cover_url: Option<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let id = GameId::new(irori_core::Runner::Sideload, format!("backloggd:{slug}"));
    let view = cx.new(|cx| {
        let mut modal = BackloggdModal::new(id, title.clone(), window, cx);
        if let Some(gid) = game_id {
            modal.game_id = Some(gid);
        }
        if !slug.trim().is_empty() {
            modal.slug = slug;
        }
        if !title.trim().is_empty() {
            modal.matched_title = title;
        }
        if modal.cover_url.is_none() {
            modal.cover_url = cover_url;
        }
        if modal.game_id.is_some() && !modal.slug.is_empty() {
            modal.view = ModalView::Editor;
            modal.search_busy = false;
            modal.fetch_platforms(cx);
            modal.check_existing_log(cx);
        }
        modal
    });
    let target_w = window.rem_size() * 64.0;
    let max_w = (window.viewport_size().width - px(48.0)).max(window.rem_size() * 38.0);
    let raw_w: f32 = target_w.min(max_w).into();
    let width = px((raw_w / 2.0).round() * 2.0);
    window.open_dialog(cx, move |dialog, _, _| {
        dialog.title("Backloggd Log").w(width).child(view.clone())
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModalView {
    Searching,
    PickGame,
    ChooseAction,
    Editor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DateField {
    Started,
    Finished,
}

fn month_name(month: u32) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "",
    }
}

fn step_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month as i32 - 1) + delta;
    let new_year = total.div_euclid(12);
    let new_month = (total.rem_euclid(12) + 1) as u32;
    (new_year, new_month)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = step_month(year, month, 1);
    let first_this = NaiveDate::from_ymd_opt(year, month, 1);
    let first_next = NaiveDate::from_ymd_opt(ny, nm, 1);
    match (first_this, first_next) {
        (Some(a), Some(b)) => (b - a).num_days().clamp(28, 31) as u32,
        _ => 30,
    }
}

fn monday_offset(w: Weekday) -> u32 {
    match w {
        Weekday::Mon => 0,
        Weekday::Tue => 1,
        Weekday::Wed => 2,
        Weekday::Thu => 3,
        Weekday::Fri => 4,
        Weekday::Sat => 5,
        Weekday::Sun => 6,
    }
}

struct BackloggdModal {
    id: GameId,
    library_title: String,
    view: ModalView,
    // Verified Backloggd game reference
    game_id: Option<u64>,
    slug: String,
    matched_title: String,
    matched_year: String,
    // Manual search state
    search_input: Entity<InputState>,
    search_results: Vec<BackloggdGameMatch>,
    search_busy: bool,
    search_error: Option<SharedString>,
    // Top bar statuses (matching Backloggd)
    play_status: BackloggdPlayStatus,
    playing: bool,
    backlog: bool,
    wishlist: bool,
    liked: bool,
    // Platform / ownership
    platform: String,
    played_on: String,
    release_platforms: Vec<String>,
    platforms_loading: bool,
    ownership: BackloggdOwnership,
    // Dates (Calendar is always visible in the right column, editing `active_date_field`)
    started_on: String,
    finished_on: String,
    active_date_field: DateField,
    cal_year: i32,
    cal_month: u32,
    // Rating / Mastered trophy / Replay / Times
    rating_half_stars: Option<u8>,
    hovered_half_star: Option<u8>,
    mastered: bool,
    trophy_hovered: bool,
    replay: bool,
    replay_hovered: bool,
    add_times: bool,
    hours_played_input: Entity<InputState>,
    hours_finish_input: Entity<InputState>,
    // Review
    review_input: Entity<TextareaState>,
    spoilers: bool,
    review_height_px: f32,
    review_drag: Option<(f32, f32)>,
    cover_url: Option<String>,
    // Session sync
    cookie_input: Entity<InputState>,
    show_account: bool,
    linked: bool,
    signing_in: bool,
    saving: bool,
    remote_log: Option<RemoteLogData>,
    playthrough_id: Option<i64>,
    force_new_playthrough: bool,
    feedback: Option<(bool, SharedString)>,
    _subs: Vec<Subscription>,
}

impl BackloggdModal {
    fn new(id: GameId, library_title: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let existing = load_entry(&id);
        let cover_url = models(cx)
            .library
            .read(cx)
            .snapshot
            .get(&id)
            .and_then(|g| g.cover_art().map(str::to_owned));
        let tracked_hours = {
            let mins = models(cx).library.read(cx).playtime_minutes(&id);
            if mins > 0 {
                format!("{:.1}", mins as f64 / 60.0)
            } else {
                String::new()
            }
        };
        let today_date = Local::now().date_naive();
        let today = today_date.format("%Y-%m-%d").to_string();
        let entry = existing.unwrap_or_else(|| BackloggdEntry {
            finished_on: today.clone(),
            hours_played: tracked_hours.clone(),
            hours_to_finish: tracked_hours.clone(),
            add_times: !tracked_hours.is_empty(),
            ..Default::default()
        });

        let already_verified = entry.is_verified();
        let initial_view = if already_verified {
            ModalView::Editor
        } else {
            ModalView::Searching
        };

        let search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search Backloggd catalog…")
                .default_value(library_title.clone())
        });
        let started_on = entry.started_on.clone();
        let finished_on = if entry.finished_on.is_empty() {
            today
        } else {
            entry.finished_on.clone()
        };
        let hours_played_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. 42.5")
                .default_value(if entry.hours_played.is_empty() {
                    tracked_hours.clone()
                } else {
                    entry.hours_played.clone()
                })
        });
        let hours_finish_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. 35.0")
                .default_value(if entry.hours_to_finish.is_empty() {
                    tracked_hours
                } else {
                    entry.hours_to_finish.clone()
                })
        });
        let review_input = cx.new(|cx| {
            let mut st = TextareaState::new(window, cx).placeholder("What'd you think...");
            if !entry.review.is_empty() {
                st.set_value(entry.review.clone(), window, cx);
            }
            st
        });
        let cookie_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Paste _backloggd_session cookie…")
        });

        let search_sub = cx.subscribe_in(&search_input, window, |this, _, ev, _, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                let q = this.search_input.read(cx).value().to_string();
                this.run_search(q, false, cx);
            }
        });

        let mut modal = Self {
            id,
            library_title: library_title.clone(),
            view: initial_view,
            game_id: entry.game_id,
            slug: entry.slug,
            matched_title: entry.matched_title,
            matched_year: entry.matched_year,
            search_input,
            search_results: Vec::new(),
            search_busy: !already_verified,
            search_error: None,
            play_status: entry.play_status,
            playing: entry.playing,
            backlog: entry.backlog,
            wishlist: entry.wishlist,
            liked: entry.liked,
            platform: entry.platform,
            played_on: entry.played_on,
            release_platforms: Vec::new(),
            platforms_loading: false,
            ownership: entry.ownership,
            started_on,
            finished_on,
            active_date_field: DateField::Finished,
            cal_year: today_date.year(),
            cal_month: today_date.month(),
            rating_half_stars: entry.rating_half_stars,
            hovered_half_star: None,
            mastered: entry.mastered,
            trophy_hovered: false,
            replay: entry.replay,
            replay_hovered: false,
            add_times: entry.add_times,
            hours_played_input,
            hours_finish_input,
            review_input,
            spoilers: entry.spoilers,
            review_height_px: 136.0,
            review_drag: None,
            cover_url,
            cookie_input,
            show_account: false,
            linked: load_session_cookie().is_some(),
            signing_in: false,
            saving: false,
            remote_log: None,
            playthrough_id: entry.playthrough_id,
            force_new_playthrough: false,
            feedback: None,
            _subs: vec![search_sub],
        };

        if !already_verified {
            modal.run_search(library_title, true, cx);
        } else {
            modal.fetch_platforms(cx);
            modal.check_existing_log(cx);
        }
        modal
    }

    fn check_existing_log(&mut self, cx: &mut Context<Self>) {
        if !self.linked {
            return;
        }
        let Some(gid) = self.game_id else {
            return;
        };
        let task = run_infallible(cx, async move { backloggd::fetch_existing_log(gid).await });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(Ok(Some(remote))) = res
                    && !remote.playthroughs.is_empty()
                {
                    this.remote_log = Some(remote);
                    this.view = ModalView::ChooseAction;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn apply_remote_playthrough(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(remote) = self.remote_log.clone() else {
            self.view = ModalView::Editor;
            cx.notify();
            return;
        };
        self.play_status = remote.play_status;
        self.playing = remote.playing;
        self.backlog = remote.backlog;
        self.wishlist = remote.wishlist;
        self.liked = remote.liked;
        if let Some(pt) = remote.playthroughs.get(idx) {
            self.playthrough_id = Some(pt.id);
            self.force_new_playthrough = false;
            self.rating_half_stars = pt.rating_half_stars.or(remote.rating_half_stars);
            self.spoilers = pt.spoilers;
            self.mastered = pt.mastered;
            self.replay = pt.replay;
            self.platform = pt.platform.clone();
            self.played_on = pt.played_on.clone();
            self.ownership = pt.ownership;
            self.started_on = pt.started_on.clone();
            self.finished_on = pt.finished_on.clone();
            self.add_times = !pt.hours_played.is_empty() || !pt.hours_to_finish.is_empty();
            if let Ok(d) = NaiveDate::parse_from_str(
                if !pt.finished_on.is_empty() {
                    pt.finished_on.trim()
                } else {
                    pt.started_on.trim()
                },
                "%Y-%m-%d",
            ) {
                self.cal_year = d.year();
                self.cal_month = d.month();
            }
            let rev = pt.review.clone();
            let hp = pt.hours_played.clone();
            let hf = pt.hours_to_finish.clone();
            self.review_input.update(cx, |st, cx| {
                st.set_value(rev, window, cx);
            });
            self.hours_played_input.update(cx, |st, cx| {
                st.set_value(hp, window, cx);
            });
            self.hours_finish_input.update(cx, |st, cx| {
                st.set_value(hf, window, cx);
            });
        }
        self.view = ModalView::Editor;
        self.feedback = None;
        cx.notify();
    }

    fn start_new_playthrough(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.playthrough_id = None;
        self.force_new_playthrough = true;
        self.rating_half_stars = None;
        self.mastered = false;
        self.replay = true;
        self.spoilers = false;
        self.started_on.clear();
        self.finished_on = Local::now().date_naive().format("%Y-%m-%d").to_string();
        self.add_times = false;
        self.review_input.update(cx, |st, cx| {
            st.set_value("", window, cx);
        });
        self.hours_played_input.update(cx, |st, cx| {
            st.set_value("", window, cx);
        });
        self.hours_finish_input.update(cx, |st, cx| {
            st.set_value("", window, cx);
        });
        self.view = ModalView::Editor;
        self.feedback = None;
        cx.notify();
    }

    fn fetch_platforms(&mut self, cx: &mut Context<Self>) {
        let slug = self.slug.trim().to_owned();
        if slug.is_empty() {
            return;
        }
        self.platforms_loading = true;
        cx.notify();
        let task = run_infallible(cx, async move { backloggd::fetch_game_platforms(&slug).await });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |this, cx| {
                this.platforms_loading = false;
                if let Some(Ok(plats)) = res
                    && !plats.is_empty()
                {
                    let old_platform = this.platform.clone();
                    let platform_valid = plats
                        .iter()
                        .any(|p| p.eq_ignore_ascii_case(&this.platform));
                    if !platform_valid {
                        let preferred = plats
                            .iter()
                            .find(|p| p.eq_ignore_ascii_case("Windows PC"))
                            .or_else(|| plats.first())
                            .cloned();
                        if let Some(next_plat) = preferred {
                            this.platform = next_plat.clone();
                            if this.played_on.eq_ignore_ascii_case(&old_platform)
                                || this.played_on.eq_ignore_ascii_case("PC (Microsoft Windows)")
                                || this.played_on.trim().is_empty()
                            {
                                this.played_on = next_plat;
                            }
                        }
                    }
                    this.release_platforms = plats;
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_search(&mut self, query: String, auto_select_exact: bool, cx: &mut Context<Self>) {
        self.search_busy = true;
        self.search_error = None;
        cx.notify();
        let q_for_match = query.clone();
        let task = run_infallible(cx, async move { backloggd::search_games(&query).await });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |this, cx| {
                this.search_busy = false;
                match res {
                    Some(Ok(matches)) => {
                        if auto_select_exact
                            && let Some(exact) = find_exact_match(&q_for_match, &matches)
                        {
                            this.select_match(exact, cx);
                            return;
                        }
                        this.search_results = matches;
                        this.view = ModalView::PickGame;
                    }
                    Some(Err(e)) => {
                        this.search_results.clear();
                        this.search_error = Some(SharedString::from(format!("{e:#}")));
                        this.view = ModalView::PickGame;
                    }
                    None => {
                        this.view = ModalView::PickGame;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn select_match(&mut self, m: BackloggdGameMatch, cx: &mut Context<Self>) {
        self.game_id = Some(m.id);
        self.slug = m.slug;
        self.matched_title = m.title;
        self.matched_year = m.year;
        self.release_platforms.clear();
        self.remote_log = None;
        self.playthrough_id = None;
        self.force_new_playthrough = false;
        self.view = ModalView::Editor;
        self.feedback = None;
        self.fetch_platforms(cx);
        self.check_existing_log(cx);
        cx.notify();
    }

    fn current_entry(&self, cx: &App) -> BackloggdEntry {
        BackloggdEntry {
            game_id: self.game_id,
            slug: self.slug.clone(),
            matched_title: self.matched_title.clone(),
            matched_year: self.matched_year.clone(),
            play_status: self.play_status,
            playing: self.playing,
            backlog: self.backlog,
            wishlist: self.wishlist,
            liked: self.liked,
            platform: self.platform.clone(),
            played_on: self.played_on.clone(),
            ownership: self.ownership,
            started_on: self.started_on.trim().to_string(),
            finished_on: self.finished_on.trim().to_string(),
            rating_half_stars: self.rating_half_stars,
            mastered: self.mastered,
            replay: self.replay,
            add_times: self.add_times,
            hours_played: self.hours_played_input.read(cx).value().trim().to_string(),
            hours_to_finish: self.hours_finish_input.read(cx).value().trim().to_string(),
            review: self.review_input.read(cx).value().to_string(),
            spoilers: self.spoilers,
            synced_at: None,
            playthrough_id: self.playthrough_id,
            force_new_playthrough: self.force_new_playthrough,
        }
    }

    fn open_in_browser(&mut self, cx: &mut Context<Self>) {
        let entry = self.current_entry(cx);
        cx.write_to_clipboard(ClipboardItem::new_string(format_for_clipboard(&entry)));
        let _ = open::that(entry.page_url());
        self.feedback = Some((
            true,
            SharedString::from("Opened verified Backloggd page & copied review to clipboard."),
        ));
        cx.notify();
    }

    fn start_webview_sign_in(&mut self, cx: &mut Context<Self>) {
        if self.signing_in {
            return;
        }
        self.signing_in = true;
        self.feedback = Some((
            true,
            SharedString::from("Sign in to Backloggd in the popup window…"),
        ));
        cx.notify();
        let task = run_infallible(cx, async move { backloggd::sign_in_via_webview().await });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |this, cx| {
                this.signing_in = false;
                match res {
                    Some(Ok(Some(_))) => {
                        this.linked = true;
                        this.show_account = false;
                        this.feedback = Some((
                            true,
                            SharedString::from("Signed in to Backloggd! Ready to sync logs."),
                        ));
                    }
                    Some(Ok(None)) => {
                        this.feedback = Some((
                            false,
                            SharedString::from("Sign-in window closed before completing login."),
                        ));
                    }
                    Some(Err(e)) => {
                        this.feedback =
                            Some((false, SharedString::from(format!("Sign-in failed: {e:#}"))));
                    }
                    None => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn create_log(&mut self, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let entry = self.current_entry(cx);
        if let Err(e) = save_entry(&self.id, &entry) {
            self.feedback = Some((false, SharedString::from(format!("Save failed: {e}"))));
            cx.notify();
            return;
        }
        if let Some(irori_status) = entry.to_irori_play_status() {
            let b = backend(cx);
            let status_id = self.id.clone();
            run_infallible(cx, async move {
                let _ = b.userdata.set_play_status(&status_id, Some(irori_status));
            })
            .detach();
        }
        if !self.linked {
            self.feedback = Some((
                true,
                SharedString::from(
                    "Log saved in Irori! Link your Backloggd session or click Copy & Open Backloggd to post.",
                ),
            ));
            cx.notify();
            return;
        }
        self.saving = true;
        self.feedback = Some((true, SharedString::from("Pushing log to Backloggd…")));
        cx.notify();
        let id = self.id.clone();
        let task = run_infallible(cx, async move {
            backloggd::sync_entry_to_backloggd(&id, &entry).await
        });
        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                this.feedback = Some(match outcome {
                    Some(SyncOutcome::Synced) => (
                        true,
                        SharedString::from("Log pushed to Backloggd & saved in Irori!"),
                    ),
                    Some(SyncOutcome::LocalOnly) => {
                        (true, SharedString::from("Saved locally in Irori."))
                    }
                    Some(SyncOutcome::NeedsBrowser(msg)) => (false, SharedString::from(msg)),
                    None => (
                        false,
                        SharedString::from("Sync cancelled — saved locally in Irori."),
                    ),
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn render_picker(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let border = theme.border.opacity(0.6);

        let mut list = v_flex().gap_1p5().max_h(rems(16.0));
        if self.search_busy {
            list = list.child(
                h_flex()
                    .gap_2()
                    .py_4()
                    .items_center()
                    .justify_center()
                    .child(Spinner::new().small())
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child("Searching Backloggd catalog…"),
                    ),
            );
        } else if self.search_results.is_empty() {
            list = list.child(
                div()
                    .py_4()
                    .text_sm()
                    .text_color(muted)
                    .child(self.search_error.clone().unwrap_or_else(|| {
                        SharedString::from(
                            "No exact match found on Backloggd. Try editing the search title above.",
                        )
                    })),
            );
        } else {
            for item in self.search_results.clone() {
                let id_str = SharedString::from(format!("bl-pick-{}", item.id));
                let year_txt = if item.year.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", item.year)
                };
                let subtitle = format!("backloggd.com/games/{}/", item.slug);
                let title_line = format!("{}{}", item.title, year_txt);
                let picked = item.clone();
                list = list.child(
                    h_flex()
                        .id(id_str)
                        .px_3()
                        .py_2()
                        .rounded(theme.radius)
                        .border_1()
                        .border_color(border)
                        .bg(theme.secondary.opacity(0.4))
                        .justify_between()
                        .items_center()
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_match(picked.clone(), cx);
                        }))
                        .child(
                            v_flex()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .child(title_line),
                                )
                                .child(div().text_xs().text_color(muted).child(subtitle)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(theme.primary)
                                .child("Select →"),
                        ),
                );
            }
        }

        v_flex()
            .gap_3()
            .child(
                div()
                    .text_sm()
                    .text_color(muted)
                    .child(format!(
                        "Verify the Backloggd entry for \"{}\" before logging:",
                        self.library_title
                    )),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(Input::new(&self.search_input)))
                    .child(
                        Button::new("bl-do-search")
                            .primary()
                            .small()
                            .disabled(self.search_busy)
                            .label("Search")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let q = this.search_input.read(cx).value().to_string();
                                this.run_search(q, false, cx);
                            })),
                    ),
            )
            .child(list)
            .child(
                h_flex()
                    .pt_2()
                    .border_t_1()
                    .border_color(border)
                    .justify_between()
                    .child(
                        Button::new("bl-pick-cancel")
                            .ghost()
                            .small()
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .when(self.game_id.is_some(), |d| {
                        d.child(
                            Button::new("bl-pick-back")
                                .outline()
                                .small()
                                .label("Back to Log")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.view = ModalView::Editor;
                                    cx.notify();
                                })),
                        )
                    }),
            )
    }

    fn select_date_field(&mut self, field: DateField, cx: &mut Context<Self>) {
        self.active_date_field = field;
        let raw = match field {
            DateField::Started => &self.started_on,
            DateField::Finished => &self.finished_on,
        };
        if let Ok(d) = NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d") {
            self.cal_year = d.year();
            self.cal_month = d.month();
        }
        cx.notify();
    }

    fn set_date(&mut self, field: DateField, value: String, cx: &mut Context<Self>) {
        match field {
            DateField::Started => self.started_on = value,
            DateField::Finished => self.finished_on = value,
        }
        cx.notify();
    }

    fn render_calendar_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let field = self.active_date_field;
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let border = theme.border.opacity(0.6);
        let today = Local::now().date_naive();
        let start_date = NaiveDate::parse_from_str(self.started_on.trim(), "%Y-%m-%d").ok();
        let finish_date = NaiveDate::parse_from_str(self.finished_on.trim(), "%Y-%m-%d").ok();
        let start_color = theme.info;
        let finish_color = theme.success;

        let year = self.cal_year;
        let month = self.cal_month;
        let total_days = days_in_month(year, month);
        let first_offset = NaiveDate::from_ymd_opt(year, month, 1)
            .map(|d| monday_offset(d.weekday()))
            .unwrap_or(0);
        let (prev_y, prev_m) = step_month(year, month, -1);
        let prev_days = days_in_month(prev_y, prev_m);
        let (next_y, next_m) = step_month(year, month, 1);

        let entity = cx.weak_entity();
        let month_dd = Button::new("bl-cal-month-dd")
            .outline()
            .small()
            .dropdown_caret(true)
            .label(month_name(month))
            .dropdown_menu({
                let entity = entity.clone();
                move |mut menu, _, _| {
                    for m in 1u32..=12u32 {
                        let entity = entity.clone();
                        menu = menu.item(
                            PopupMenuItem::new(month_name(m))
                                .checked(m == month)
                                .on_click(move |_, _, cx| {
                                    let _ = entity.update(cx, |this, cx| {
                                        this.cal_month = m;
                                        cx.notify();
                                    });
                                }),
                        );
                    }
                    menu
                }
            });

        let max_year = today.year() + 1;
        let year_dd = Button::new("bl-cal-year-dd")
            .outline()
            .small()
            .dropdown_caret(true)
            .label(year.to_string())
            .dropdown_menu({
                let entity = entity.clone();
                move |mut menu, _, _| {
                    for y in (1995..=max_year).rev() {
                        let entity = entity.clone();
                        menu = menu.item(
                            PopupMenuItem::new(y.to_string())
                                .checked(y == year)
                                .on_click(move |_, _, cx| {
                                    let _ = entity.update(cx, |this, cx| {
                                        this.cal_year = y;
                                        cx.notify();
                                    });
                                }),
                        );
                    }
                    menu
                }
            });

        let weekday_headers = h_flex().gap_1().children(
            ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
                .into_iter()
                .map(|w| {
                    div()
                        .flex_1()
                        .text_center()
                        .text_xs()
                        .font_semibold()
                        .text_color(muted)
                        .child(w)
                }),
        );

        let hover_bg = theme.primary.opacity(0.24);
        let hover_border = theme.primary.opacity(0.9);
        let mut grid = v_flex().gap_1();
        for row_idx in 0..6u32 {
            let mut row = h_flex().gap_1();
            for col_idx in 0..7u32 {
                let cell = row_idx * 7 + col_idx;
                let (cy, cm, day, in_month) = if cell < first_offset {
                    let d = prev_days - (first_offset - 1 - cell);
                    (prev_y, prev_m, d, false)
                } else if cell >= first_offset + total_days {
                    let d = cell - (first_offset + total_days) + 1;
                    (next_y, next_m, d, false)
                } else {
                    (year, month, cell - first_offset + 1, true)
                };
                let date = NaiveDate::from_ymd_opt(cy, cm, day);
                let is_start = date.is_some() && date == start_date;
                let is_finish = date.is_some() && date == finish_date;
                let is_both = is_start && is_finish;
                let in_range = matches!(
                    (date, start_date, finish_date),
                    (Some(d), Some(s), Some(f)) if d > s && d < f
                );
                let is_today = date == Some(today);
                let formatted = format!("{cy:04}-{cm:02}-{day:02}");
                let cell_border = if is_both {
                    theme.primary
                } else if is_start {
                    start_color
                } else if is_finish {
                    finish_color
                } else if is_today {
                    theme.foreground.opacity(0.55)
                } else {
                    border.opacity(if in_month { 0.35 } else { 0.15 })
                };
                let cell_bg = if is_both {
                    theme.primary.opacity(0.34)
                } else if is_start {
                    start_color.opacity(0.30)
                } else if is_finish {
                    finish_color.opacity(0.30)
                } else if in_range {
                    theme.primary.opacity(0.14)
                } else if in_month {
                    theme.secondary.opacity(0.4)
                } else {
                    theme.secondary.opacity(0.15)
                };
                let dot_color = if is_both {
                    Some(theme.primary)
                } else if is_start {
                    Some(start_color)
                } else if is_finish {
                    Some(finish_color)
                } else {
                    None
                };
                row = row.child(
                    div()
                        // Stable slot ID avoids element-state churn on month changes or resize.
                        .id(SharedString::from(format!("bl-cal-cell-{row_idx}-{col_idx}")))
                        .relative()
                        .flex_1()
                        .h(rems(2.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(cell_border)
                        .bg(cell_bg)
                        .text_xs()
                        .line_height(px(14.0))
                        .font_semibold()
                        .text_color(if is_start || is_finish || is_today {
                            theme.foreground
                        } else if in_month {
                            theme.foreground.opacity(0.88)
                        } else {
                            muted.opacity(0.5)
                        })
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_date(field, formatted.clone(), cx);
                        }))
                        .child(day.to_string())
                        .when_some(dot_color, |el, col| {
                            el.child(
                                div()
                                    .absolute()
                                    .bottom(px(2.0))
                                    .w(px(4.0))
                                    .h(px(4.0))
                                    .rounded_full()
                                    .bg(col),
                            )
                        }),
                );
            }
            grid = grid.child(row);
        }

        let today_str = today.format("%Y-%m-%d").to_string();
        let target_pill = |id: &'static str, label: &'static str, f: DateField, dot: gpui_kit::Hsla| {
            let active = field == f;
            h_flex()
                .id(id)
                .h(px(22.0))
                .px_2()
                .gap_1()
                .items_center()
                .justify_center()
                .rounded(px(5.0))
                .border_1()
                .border_color(if active { dot } else { border })
                .bg(if active {
                    dot.opacity(0.22)
                } else {
                    theme.secondary.opacity(0.35)
                })
                .text_xs()
                .line_height(px(14.0))
                .font_semibold()
                .text_color(if active { theme.foreground } else { muted })
                .cursor_pointer()
                .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(dot))
                .child(label)
        };

        v_flex()
            .gap_2p5()
            .p_3()
            .rounded(theme.radius)
            .border_1()
            .border_color(border)
            .bg(theme.secondary.opacity(0.25))
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(muted)
                            .child("Setting date for:"),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(
                                target_pill(
                                    "bl-cal-tab-start",
                                    "Start",
                                    DateField::Started,
                                    start_color,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.select_date_field(DateField::Started, cx);
                                })),
                            )
                            .child(
                                target_pill(
                                    "bl-cal-tab-finish",
                                    "Finish",
                                    DateField::Finished,
                                    finish_color,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.select_date_field(DateField::Finished, cx);
                                })),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap_1p5()
                    .child(h_flex().gap_1p5().child(month_dd).child(year_dd))
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                Button::new("bl-cal-prev-yr")
                                    .outline()
                                    .small()
                                    .label("«")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cal_year -= 1;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("bl-cal-prev")
                                    .outline()
                                    .small()
                                    .label("←")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let (y, m) = step_month(this.cal_year, this.cal_month, -1);
                                        this.cal_year = y;
                                        this.cal_month = m;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("bl-cal-next")
                                    .outline()
                                    .small()
                                    .label("→")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let (y, m) = step_month(this.cal_year, this.cal_month, 1);
                                        this.cal_year = y;
                                        this.cal_month = m;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("bl-cal-next-yr")
                                    .outline()
                                    .small()
                                    .label("»")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cal_year += 1;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(weekday_headers)
            .child(grid)
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child("Click any day to set date"),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(
                                Button::new("bl-cal-today")
                                    .ghost()
                                    .small()
                                    .label("Today")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_date(field, today_str.clone(), cx);
                                    })),
                            )
                            .child(
                                Button::new("bl-cal-clear")
                                    .ghost()
                                    .small()
                                    .label("Clear")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_date(field, String::new(), cx);
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let border = theme.border.opacity(0.6);
        let gold = theme.warning;
        let pink = theme.primary;

        let display_title = if self.matched_title.is_empty() {
            self.library_title.clone()
        } else {
            self.matched_title.clone()
        };

        let poster = self
            .cover_url
            .as_deref()
            .and_then(|url| art_img(url, physical_width(rems(4.0), window), false, cx))
            .map(|img| {
                div()
                    .w(rems(3.6))
                    .h(rems(4.8))
                    .flex_shrink_0()
                    .rounded(theme.radius)
                    .overflow_hidden()
                    .border_1()
                    .border_color(border)
                    .child(img.size_full().object_fit(ObjectFit::Cover))
            });

        // Top game header + release year + Change game button
        let title_row = h_flex()
            .justify_between()
            .items_center()
            .child(
                h_flex()
                    .gap_2()
                    .items_baseline()
                    .child(
                        div()
                            .text_base()
                            .font_bold()
                            .text_color(theme.foreground)
                            .child(display_title),
                    )
                    .when(!self.matched_year.is_empty(), |d| {
                        d.child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(self.matched_year.clone()),
                        )
                    }),
            )
            .child(
                Button::new("bl-change-game")
                    .ghost()
                    .small()
                    .label("Change game…")
                    .on_click(cx.listener(|this, _, _, cx| {
                        let q = if this.matched_title.is_empty() {
                            this.library_title.clone()
                        } else {
                            this.matched_title.clone()
                        };
                        this.view = ModalView::PickGame;
                        if this.search_results.is_empty() {
                            this.run_search(q, false, cx);
                        } else {
                            cx.notify();
                        }
                    })),
            );

        // Backloggd top status strip: [Completed ▾] [Playing] [Backlog] [Wishlist] [♥ Like]
        let toggle_chip = |id: &'static str,
                           label: SharedString,
                           active: bool,
                           accent: gpui_kit::Hsla| {
            h_flex()
                .id(id)
                .h(px(28.0))
                .px_2p5()
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .border_1()
                .border_color(if active { accent } else { border })
                .bg(if active {
                    accent.opacity(0.22)
                } else {
                    theme.secondary.opacity(0.55)
                })
                .text_xs()
                .line_height(px(14.0))
                .font_semibold()
                .text_color(if active { theme.foreground } else { muted })
                .cursor_pointer()
                .child(label)
        };

        let entity = cx.weak_entity();
        let current_play_status = self.play_status;
        let play_status_dd = Button::new("bl-play-status-dd")
            .outline()
            .small()
            .dropdown_caret(true)
            .label(self.play_status.label())
            .dropdown_menu({
                let entity = entity.clone();
                move |mut menu, _, _| {
                    for st in BackloggdPlayStatus::ALL {
                        let entity = entity.clone();
                        menu = menu.item(
                            PopupMenuItem::new(st.label())
                                .checked(current_play_status == st)
                                .on_click(move |_, _, cx| {
                                    let _ = entity.update(cx, |this, cx| {
                                        this.play_status = st;
                                        cx.notify();
                                    });
                                }),
                        );
                    }
                    menu
                }
            });

        let status_bar = h_flex()
            .flex_wrap()
            .gap_1p5()
            .items_center()
            .child(play_status_dd)
            .child(
                toggle_chip("bl-flag-playing", "▶ Playing".into(), self.playing, theme.info)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.playing = !this.playing;
                        cx.notify();
                    })),
            )
            .child(
                toggle_chip("bl-flag-backlog", "Backlog".into(), self.backlog, pink).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.backlog = !this.backlog;
                        cx.notify();
                    }),
                ),
            )
            .child(
                toggle_chip("bl-flag-wishlist", "Wishlist".into(), self.wishlist, pink).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.wishlist = !this.wishlist;
                        cx.notify();
                    }),
                ),
            )
            .child(
                toggle_chip(
                    "bl-flag-like",
                    if self.liked { "♥ Liked" } else { "♡ Like" }.into(),
                    self.liked,
                    theme.danger,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.liked = !this.liked;
                    cx.notify();
                })),
            );

        // Row 1: Platform | Played on | Ownership (synced to Backloggd's release platforms)
        let release_options: Vec<String> = if !self.release_platforms.is_empty() {
            self.release_platforms.clone()
        } else {
            PLATFORMS.iter().map(|s| (*s).to_owned()).collect()
        };
        let current_platform = self.platform.clone();
        let platform_label = if self.platforms_loading && self.release_platforms.is_empty() {
            format!("{} (syncing…)", self.platform)
        } else {
            self.platform.clone()
        };
        let platform_dd = Button::new("bl-platform-dd")
            .outline()
            .small()
            .w_full()
            .dropdown_caret(true)
            .label(platform_label)
            .dropdown_menu({
                let entity = entity.clone();
                let options = release_options.clone();
                move |mut menu, _, _| {
                    for plat in &options {
                        let entity = entity.clone();
                        let plat_val = plat.clone();
                        let selected = current_platform.eq_ignore_ascii_case(plat);
                        menu = menu.item(
                            PopupMenuItem::new(plat.clone())
                                .checked(selected)
                                .on_click(move |_, _, cx| {
                                    let plat_val = plat_val.clone();
                                    let _ = entity.update(cx, |this, cx| {
                                        this.platform = plat_val;
                                        cx.notify();
                                    });
                                }),
                        );
                    }
                    menu
                }
            });

        let current_played_on = self.played_on.clone();
        let played_on_extras: Vec<String> = PLAYED_ON_EXTRAS
            .iter()
            .filter(|extra| {
                !release_options
                    .iter()
                    .any(|p| p.eq_ignore_ascii_case(extra))
            })
            .map(|s| (*s).to_owned())
            .collect();
        let played_on_dd = Button::new("bl-played-on-dd")
            .outline()
            .small()
            .w_full()
            .dropdown_caret(true)
            .label(self.played_on.clone())
            .dropdown_menu({
                let entity = entity.clone();
                let release_opts = release_options;
                move |mut menu, _, _| {
                    for plat in &release_opts {
                        let entity = entity.clone();
                        let plat_val = plat.clone();
                        let selected = current_played_on.eq_ignore_ascii_case(plat);
                        menu = menu.item(
                            PopupMenuItem::new(plat.clone())
                                .checked(selected)
                                .on_click(move |_, _, cx| {
                                    let plat_val = plat_val.clone();
                                    let _ = entity.update(cx, |this, cx| {
                                        this.played_on = plat_val;
                                        cx.notify();
                                    });
                                }),
                        );
                    }
                    if !played_on_extras.is_empty() {
                        menu = menu.separator();
                        for plat in &played_on_extras {
                            let entity = entity.clone();
                            let plat_val = plat.clone();
                            let selected = current_played_on.eq_ignore_ascii_case(plat);
                            menu = menu.item(
                                PopupMenuItem::new(plat.clone())
                                    .checked(selected)
                                    .on_click(move |_, _, cx| {
                                        let plat_val = plat_val.clone();
                                        let _ = entity.update(cx, |this, cx| {
                                            this.played_on = plat_val;
                                            cx.notify();
                                        });
                                    }),
                            );
                        }
                    }
                    menu
                }
            });

        let current_ownership = self.ownership;
        let ownership_dd = Button::new("bl-ownership-dd")
            .outline()
            .small()
            .w_full()
            .dropdown_caret(true)
            .label(self.ownership.label())
            .dropdown_menu({
                let entity = entity.clone();
                move |mut menu, _, _| {
                    for own in BackloggdOwnership::ALL {
                        let entity = entity.clone();
                        menu = menu.item(
                            PopupMenuItem::new(own.label())
                                .checked(current_ownership == own)
                                .on_click(move |_, _, cx| {
                                    let _ = entity.update(cx, |this, cx| {
                                        this.ownership = own;
                                        cx.notify();
                                    });
                                }),
                        );
                    }
                    menu
                }
            });

        let meta_row = h_flex()
            .gap_2p5()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(muted)
                            .child("Platform"),
                    )
                    .child(platform_dd),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(muted)
                            .child("Played on"),
                    )
                    .child(played_on_dd),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(muted)
                            .child("Ownership"),
                    )
                    .child(ownership_dd),
            );

        // Row 2: Started on | Finished on (clickable calendar boxes)
        let date_box = |id: &'static str, title: &'static str, value: &str, active: bool| {
            let empty = value.trim().is_empty();
            v_flex()
                .id(id)
                .flex_1()
                .gap_1()
                .cursor_pointer()
                .child(
                    div()
                        .text_xs()
                        .font_semibold()
                        .text_color(muted)
                        .child(title),
                )
                .child(
                    h_flex()
                        .h(px(28.0))
                        .px_2p5()
                        .rounded(theme.radius)
                        .border_1()
                        .border_color(if active { theme.primary } else { border })
                        .bg(theme.secondary.opacity(if active { 0.65 } else { 0.45 }))
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_xs()
                                .line_height(px(14.0))
                                .text_color(if empty { muted } else { theme.foreground })
                                .child(if empty {
                                    "Select date…".to_owned()
                                } else {
                                    value.to_owned()
                                }),
                        )
                        .child(Icon::new(IconName::Calendar).small()),
                )
        };

        let dates_row = h_flex()
            .gap_2p5()
            .child(
                date_box(
                    "bl-started-date",
                    "Started on",
                    &self.started_on,
                    self.active_date_field == DateField::Started,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.select_date_field(DateField::Started, cx);
                })),
            )
            .child(
                date_box(
                    "bl-finished-date",
                    "Finished on",
                    &self.finished_on,
                    self.active_date_field == DateField::Finished,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.select_date_field(DateField::Finished, cx);
                })),
            );

        let calendar_panel = self.render_calendar_panel(cx);

        // Row 3: Compact 5-star half/full rating + Mastered Trophy icon + Replay icon + Add times
        let display_half = self
            .hovered_half_star
            .or(self.rating_half_stars)
            .unwrap_or(0);
        let star_glow = self.hovered_half_star.is_some();
        let active_star_color = if star_glow { gold } else { gold.opacity(0.92) };

        let mut stars_strip = h_flex().gap_0p5().items_center();
        for star_idx in 0u8..5u8 {
            let left_half = star_idx * 2 + 1;
            let right_half = star_idx * 2 + 2;
            let is_full = display_half >= right_half;
            let is_half = display_half == left_half;

            let star_glyph = div()
                .relative()
                .w(px(32.0))
                .h(px(34.0))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_size(px(30.0))
                        .line_height(px(32.0))
                        .text_color(if is_full {
                            active_star_color
                        } else {
                            muted.opacity(0.32)
                        })
                        .child("★"),
                )
                .when(is_half, |el| {
                    el.child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .w(px(16.0))
                            .h(px(34.0))
                            .overflow_hidden()
                            .child(
                                div()
                                    .w(px(32.0))
                                    .h(px(34.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(30.0))
                                    .line_height(px(32.0))
                                    .text_color(active_star_color)
                                    .child("★"),
                            ),
                    )
                })
                .child(
                    h_flex()
                        .absolute()
                        .inset_0()
                        .child(
                            div()
                                .id(SharedString::from(format!("bl-star-l-{star_idx}")))
                                .flex_1()
                                .h_full()
                                .cursor_pointer()
                                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                    if *hovered {
                                        this.hovered_half_star = Some(left_half);
                                    } else if this.hovered_half_star == Some(left_half) {
                                        this.hovered_half_star = None;
                                    }
                                    cx.notify();
                                }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.rating_half_stars =
                                        if this.rating_half_stars == Some(left_half) {
                                            None
                                        } else {
                                            Some(left_half)
                                        };
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("bl-star-r-{star_idx}")))
                                .flex_1()
                                .h_full()
                                .cursor_pointer()
                                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                    if *hovered {
                                        this.hovered_half_star = Some(right_half);
                                    } else if this.hovered_half_star == Some(right_half) {
                                        this.hovered_half_star = None;
                                    }
                                    cx.notify();
                                }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.rating_half_stars =
                                        if this.rating_half_stars == Some(right_half) {
                                            None
                                        } else {
                                            Some(right_half)
                                        };
                                    cx.notify();
                                })),
                        ),
                );
            stars_strip = stars_strip.child(star_glyph);
        }

        let rating_readout = div()
            .w(px(28.0))
            .h(px(34.0))
            .flex()
            .items_center()
            .text_xs()
            .line_height(px(14.0))
            .font_semibold()
            .text_color(if display_half > 0 { gold } else { muted.opacity(0.5) })
            .child(if display_half > 0 {
                format!("{:.1}", f32::from(display_half) * 0.5)
            } else {
                String::new()
            });

        let trophy_btn = div()
            .id("bl-mastered-trophy")
            .relative()
            .when(self.trophy_hovered, |el| el.top(px(-2.0)))
            .w(px(34.0))
            .h(px(34.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(7.0))
            .border_1()
            .border_color(if self.mastered {
                gold
            } else if self.trophy_hovered {
                gold.opacity(0.6)
            } else {
                border.opacity(0.0)
            })
            .bg(if self.mastered {
                gold.opacity(if self.trophy_hovered { 0.30 } else { 0.22 })
            } else if self.trophy_hovered {
                gold.opacity(0.12)
            } else {
                theme.secondary.opacity(0.0)
            })
            .text_color(if self.mastered || self.trophy_hovered {
                gold
            } else {
                muted
            })
            .cursor_pointer()
            .tooltip(|window, cx| {
                crate::tooltip::plain(
                    "Mastered — Platinumed / Collected every achievement",
                    window,
                    cx,
                )
            })
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if this.trophy_hovered != *hovered {
                    this.trophy_hovered = *hovered;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(|this, _, _, cx| {
                this.mastered = !this.mastered;
                if this.mastered {
                    this.play_status = BackloggdPlayStatus::Completed;
                }
                cx.notify();
            }))
            .child(Icon::new(IconName::Trophy).size(px(22.0)));

        let replay_btn = div()
            .id("bl-replay")
            .relative()
            .when(self.replay_hovered, |el| el.top(px(-2.0)))
            .w(px(34.0))
            .h(px(34.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(7.0))
            .border_1()
            .border_color(if self.replay {
                theme.info
            } else if self.replay_hovered {
                theme.info.opacity(0.6)
            } else {
                border.opacity(0.0)
            })
            .bg(if self.replay {
                theme.info.opacity(if self.replay_hovered { 0.28 } else { 0.20 })
            } else if self.replay_hovered {
                theme.info.opacity(0.12)
            } else {
                theme.secondary.opacity(0.0)
            })
            .text_color(if self.replay || self.replay_hovered {
                theme.info
            } else {
                muted
            })
            .cursor_pointer()
            .tooltip(|window, cx| {
                crate::tooltip::plain(
                    "Replay — Played through this game again",
                    window,
                    cx,
                )
            })
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if this.replay_hovered != *hovered {
                    this.replay_hovered = *hovered;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(|this, _, _, cx| {
                this.replay = !this.replay;
                cx.notify();
            }))
            .child(Icon::new(IconName::RefreshCw).size(px(21.0)));

        let rating_and_actions = h_flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(stars_strip)
            .child(rating_readout)
            .child(trophy_btn)
            .child(replay_btn)
            .child(
                toggle_chip(
                    "bl-add-times",
                    if self.add_times {
                        "☑ Add played & finished times"
                    } else {
                        "☐ Add played & finished times"
                    }
                    .into(),
                    self.add_times,
                    pink,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.add_times = !this.add_times;
                    cx.notify();
                })),
            );

        let times_row = self.add_times.then(|| {
            h_flex()
                .gap_2p5()
                .child(
                    v_flex()
                        .flex_1()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(muted)
                                .child("Time played (hours)"),
                        )
                        .child(Input::new(&self.hours_played_input)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(muted)
                                .child("Time to finish (hours)"),
                        )
                        .child(Input::new(&self.hours_finish_input)),
                )
        });

        // Account bar
        let account_bar = v_flex()
            .gap_1p5()
            .p_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(border)
            .bg(theme.secondary.opacity(0.25))
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(div().size_2().rounded_full().bg(if self.linked {
                                theme.success
                            } else {
                                muted
                            }))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(if self.linked {
                                        format!("Linked · backloggd.com/games/{}/", self.slug)
                                    } else {
                                        format!("Not linked · backloggd.com/games/{}/", self.slug)
                                    }),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .items_center()
                            .child({
                                let btn = Button::new("bl-webview-signin")
                                    .small()
                                    .disabled(self.signing_in)
                                    .label(if self.signing_in {
                                        "Signing in…"
                                    } else if self.linked {
                                        "Re-sign in"
                                    } else {
                                        "Sign in to Backloggd"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_webview_sign_in(cx);
                                    }));
                                if self.linked {
                                    btn.outline()
                                } else {
                                    btn.primary()
                                }
                            })
                            .child(
                                Button::new("bl-toggle-acct")
                                    .ghost()
                                    .small()
                                    .label(if self.show_account {
                                        "Hide"
                                    } else if self.linked {
                                        "Manage"
                                    } else {
                                        "Cookie…"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_account = !this.show_account;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .when(self.show_account, |d| {
                d.child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(div().flex_1().child(Input::new(&self.cookie_input)))
                        .child(
                            Button::new("bl-save-cookie")
                                .primary()
                                .small()
                                .label("Save")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let val = this.cookie_input.read(cx).value().to_string();
                                    let _ = save_session_cookie(Some(&val));
                                    this.linked = load_session_cookie().is_some();
                                    this.cookie_input.update(cx, |st, cx| {
                                        st.set_value("", window, cx);
                                    });
                                    this.show_account = false;
                                    cx.notify();
                                })),
                        )
                        .when(self.linked, |row| {
                            row.child(
                                Button::new("bl-unlink")
                                    .ghost()
                                    .small()
                                    .label("Unlink")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let _ = save_session_cookie(None);
                                        this.linked = false;
                                        cx.notify();
                                    })),
                            )
                        }),
                )
            });

        let header_with_poster = h_flex()
            .gap_3()
            .items_center()
            .when_some(poster, |d, p| d.child(p))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(title_row)
                    .child(status_bar),
            );

        let review_h = self.review_height_px;
        let resize_grip = div()
            .id("bl-review-resize-grip")
            .absolute()
            .right_0()
            .bottom_0()
            .w(px(16.0))
            .h(px(16.0))
            .flex()
            .items_end()
            .justify_end()
            .pr_0p5()
            .pb_0p5()
            .cursor_ns_resize()
            .text_xs()
            .text_color(muted.opacity(0.85))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    let y: f32 = ev.position.y.into();
                    this.review_drag = Some((y, this.review_height_px));
                    cx.stop_propagation();
                }),
            )
            .child("◢");

        let review_panel = v_flex()
            .gap_1p5()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(muted)
                            .child("Review"),
                    )
                    .child(
                        toggle_chip(
                            "bl-spoilers",
                            if self.spoilers {
                                "☑ Contains spoilers"
                            } else {
                                "☐ Contains spoilers"
                            }
                            .into(),
                            self.spoilers,
                            theme.warning,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.spoilers = !this.spoilers;
                            cx.notify();
                        })),
                    ),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .child(Textarea::new(&self.review_input).h(px(review_h)))
                    .child(resize_grip),
            );

        let left_col = v_flex()
            .flex_1()
            .min_w_0()
            .gap_3()
            .child(meta_row)
            .child(dates_row)
            .child(
                v_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(muted)
                            .child("Rating"),
                    )
                    .child(rating_and_actions),
            )
            .when_some(times_row, |d, row| d.child(row))
            .child(review_panel);

        let right_col = div().w(rems(22.5)).flex_shrink_0().child(calendar_panel);

        v_flex()
            .id("backloggd-editor")
            .gap_3()
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if let Some((start_y, start_h)) = this.review_drag {
                    let cur_y: f32 = ev.position.y.into();
                    let raw = (start_h + (cur_y - start_y)).clamp(92.0, 360.0);
                    // Snap to even integer pixels so the centered dialog never shifts by 0.5px.
                    let snapped = (raw / 2.0).round() * 2.0;
                    if (snapped - this.review_height_px).abs() >= 1.5 {
                        this.review_height_px = snapped;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    if this.review_drag.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .child(header_with_poster)
            .child(
                h_flex()
                    .gap_4()
                    .min_h(px(384.0))
                    .items_start()
                    .child(left_col)
                    .child(right_col),
            )
            .child(account_bar)
            .when_some(self.feedback.clone(), |d, (ok, msg)| {
                d.child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .text_xs()
                        .text_color(if ok { theme.success } else { theme.warning })
                        .when(self.saving, |r| r.child(Spinner::new().small()))
                        .child(msg),
                )
            })
            .child(
                h_flex()
                    .pt_2()
                    .border_t_1()
                    .border_color(border)
                    .justify_between()
                    .items_center()
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(
                                Button::new("bl-open-web")
                                    .outline()
                                    .small()
                                    .icon(Icon::new(IconName::ExternalLink))
                                    .label("Copy & Open")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_in_browser(cx);
                                    })),
                            )
                            .child(
                                Button::new("bl-delete-log")
                                    .ghost()
                                    .small()
                                    .icon(Icon::new(IconName::Trash))
                                    .label("Delete log")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let _ = delete_entry(&this.id);
                                        window.close_dialog(cx);
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("bl-cancel")
                                    .ghost()
                                    .small()
                                    .label("Cancel")
                                    .on_click(|_, window, cx| window.close_dialog(cx)),
                            )
                            .child(
                                Button::new("bl-create-log")
                                    .primary()
                                    .small()
                                    .disabled(self.saving)
                                    .label(if self.playthrough_id.is_some() {
                                        "Save Changes"
                                    } else {
                                        "Create Log"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.create_log(cx);
                                    })),
                            ),
                    ),
            )
    }
    fn render_choose_action(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let border = theme.border.opacity(0.6);
        let gold = theme.warning;
        let display_title = if self.matched_title.is_empty() {
            self.library_title.clone()
        } else {
            self.matched_title.clone()
        };
        let poster = self
            .cover_url
            .as_deref()
            .and_then(|url| art_img(url, physical_width(rems(4.5), window), false, cx))
            .map(|img| {
                div()
                    .w(rems(4.0))
                    .h(rems(5.4))
                    .flex_shrink_0()
                    .rounded(theme.radius)
                    .overflow_hidden()
                    .border_1()
                    .border_color(border)
                    .child(img.size_full().object_fit(ObjectFit::Cover))
            });

        let mut list = v_flex().gap_2p5();
        if let Some(remote) = self.remote_log.clone() {
            for (idx, pt) in remote.playthroughs.iter().enumerate() {
                let date_label = match (pt.started_on.trim(), pt.finished_on.trim()) {
                    ("", "") => String::new(),
                    (s, "") => format!("Started {s}"),
                    ("", f) => format!("Finished {f}"),
                    (s, f) if s == f => f.to_owned(),
                    (s, f) => format!("{s} → {f}"),
                };
                let snippet = if pt.review.trim().is_empty() {
                    "No written review".to_owned()
                } else {
                    let clean = pt.review.split_whitespace().collect::<Vec<_>>().join(" ");
                    if clean.chars().count() > 140 {
                        let cut: String = clean.chars().take(140).collect();
                        format!("{cut}…")
                    } else {
                        clean
                    }
                };
                let stars = pt
                    .rating_half_stars
                    .or(remote.rating_half_stars)
                    .map(|h| {
                        let full = usize::from(h / 2);
                        let half = h % 2 == 1;
                        let mut s = "★".repeat(full);
                        if half {
                            s.push('½');
                        }
                        s
                    })
                    .unwrap_or_default();

                list = list.child(
                    h_flex()
                        .id(SharedString::from(format!("bl-existing-pt-{idx}")))
                        .justify_between()
                        .items_center()
                        .gap_3()
                        .p_3()
                        .rounded(theme.radius)
                        .border_1()
                        .border_color(border)
                        .bg(theme.secondary.opacity(0.3))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .items_center()
                                        .flex_wrap()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_bold()
                                                .text_color(theme.foreground)
                                                .child(remote.play_status.label()),
                                        )
                                        .when(!stars.is_empty(), |d| {
                                            d.child(
                                                div()
                                                    .text_sm()
                                                    .font_bold()
                                                    .text_color(gold)
                                                    .child(stars),
                                            )
                                        })
                                        .when(pt.mastered, |d| {
                                            d.child(
                                                Icon::new(IconName::Trophy)
                                                    .small()
                                                    .text_color(gold),
                                            )
                                        })
                                        .when(!date_label.is_empty(), |d| {
                                            d.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .child(date_label),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(snippet),
                                ),
                        )
                        .child(
                            Button::new(SharedString::from(format!("bl-edit-pt-{idx}")))
                                .primary()
                                .small()
                                .label("View / Edit")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.apply_remote_playthrough(idx, window, cx);
                                })),
                        ),
                );
            }
        }

        v_flex()
            .id("backloggd-choose-action")
            .gap_4()
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .when_some(poster, |d, p| d.child(p))
                    .child(
                        v_flex()
                            .flex_1()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .font_bold()
                                    .text_color(theme.foreground)
                                    .child(display_title),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child("You already have a log for this game on Backloggd. Edit an existing log or create a new playthrough:"),
                            ),
                    ),
            )
            .child(list)
            .child(
                h_flex()
                    .pt_2()
                    .border_t_1()
                    .border_color(border)
                    .justify_between()
                    .items_center()
                    .child(
                        Button::new("bl-choose-cancel")
                            .ghost()
                            .small()
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("bl-choose-new")
                            .outline()
                            .small()
                            .label("+ Create New Review / Log")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.start_new_playthrough(window, cx);
                            })),
                    ),
            )
    }
}

impl Render for BackloggdModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.view {
            ModalView::Searching | ModalView::PickGame => {
                self.render_picker(cx).into_any_element()
            }
            ModalView::ChooseAction => self.render_choose_action(window, cx).into_any_element(),
            ModalView::Editor => self.render_editor(window, cx).into_any_element(),
        }
    }
}
