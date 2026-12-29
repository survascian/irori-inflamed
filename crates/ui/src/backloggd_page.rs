//! Native GPUI Backloggd sidebar page: live profile overview, stats, rating
//! histogram, Favorites, Played / Playing / Backlog / Wishlist shelves,
//! Reviews, live catalog search, and 1-click full Backloggd WebView launcher.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, BoxShadow, Context, Entity, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription, Window, div,
    point, px, rems,
};
use irori_services::backloggd::{
    self, BackloggdProfile, BackloggdProfileGame, BackloggdProfileReview, BackloggdShelf,
};

/// Render only the earned gold stars (full `★` + crisp half-clipped `★` for
/// `.5` ratings) with no empty stars and no numeric text.
fn render_earned_stars(half_stars: u8, star_px: f32, gold: gpui_kit::Hsla) -> AnyElement {
    let full = half_stars / 2;
    let has_half = half_stars % 2 == 1;
    let cell_w = star_px;
    let cell_h = star_px + 2.0;
    let mut row = h_flex().gap(px(1.0)).items_center();
    for _ in 0..full {
        row = row.child(
            div()
                .w(px(cell_w))
                .h(px(cell_h))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(star_px))
                .line_height(px(cell_h))
                .text_color(gold)
                .child("★"),
        );
    }
    if has_half {
        row = row.child(
            div()
                .relative()
                .w(px(cell_w * 0.5))
                .h(px(cell_h))
                .overflow_hidden()
                .child(
                    div()
                        .w(px(cell_w))
                        .h(px(cell_h))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(star_px))
                        .line_height(px(cell_h))
                        .text_color(gold)
                        .child("★"),
                ),
        );
    }
    row.into_any_element()
}

use crate::backloggd::open_backloggd_dialog_for_game;
use crate::components::{art_img, physical_width};
use crate::state::run_infallible;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProfileTab {
    Overview,
    Played,
    Playing,
    Backlog,
    Wishlist,
    Reviews,
}

impl ProfileTab {
    const ALL: [Self; 6] = [
        Self::Overview,
        Self::Played,
        Self::Playing,
        Self::Backlog,
        Self::Wishlist,
        Self::Reviews,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Played => "Played",
            Self::Playing => "Playing",
            Self::Backlog => "Backlog",
            Self::Wishlist => "Wishlist",
            Self::Reviews => "Reviews",
        }
    }

    fn shelf(self) -> Option<BackloggdShelf> {
        match self {
            Self::Played => Some(BackloggdShelf::Played),
            Self::Playing => Some(BackloggdShelf::Playing),
            Self::Backlog => Some(BackloggdShelf::Backlog),
            Self::Wishlist => Some(BackloggdShelf::Wishlist),
            Self::Overview | Self::Reviews => None,
        }
    }
}

/// Full-page Backloggd hub mounted in Irori's main sidebar.
pub struct BackloggdView {
    focus_handle: FocusHandle,
    tab: ProfileTab,
    loading_profile: bool,
    signing_in: bool,
    error: Option<SharedString>,
    profile: Option<BackloggdProfile>,
    // Cached shelf/reviews data per tab
    shelf_loading: bool,
    played_games: Option<Vec<BackloggdProfileGame>>,
    playing_games: Option<Vec<BackloggdProfileGame>>,
    backlog_games: Option<Vec<BackloggdProfileGame>>,
    wishlist_games: Option<Vec<BackloggdProfileGame>>,
    all_reviews: Option<Vec<BackloggdProfileReview>>,
    // Quick Backloggd catalog search
    search_input: Entity<InputState>,
    search_busy: bool,
    search_results: Vec<BackloggdProfileGame>,
    hovered_card: Option<String>,
    _subs: Vec<Subscription>,
}

impl Focusable for BackloggdView {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BackloggdView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search any game on Backloggd to log or view…")
        });
        let sub = cx.subscribe_in(&search_input, window, |this, _, ev, _, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                let q = this.search_input.read(cx).value().to_string();
                this.run_search(q, cx);
            }
        });
        let mut view = Self {
            focus_handle: cx.focus_handle(),
            tab: ProfileTab::Overview,
            loading_profile: false,
            signing_in: false,
            error: None,
            profile: None,
            shelf_loading: false,
            played_games: None,
            playing_games: None,
            backlog_games: None,
            wishlist_games: None,
            all_reviews: None,
            search_input,
            search_busy: false,
            search_results: Vec::new(),
            hovered_card: None,
            _subs: vec![sub],
        };
        view.refresh_profile(cx);
        view
    }

    fn refresh_profile(&mut self, cx: &mut Context<Self>) {
        if self.loading_profile {
            return;
        }
        self.loading_profile = true;
        self.error = None;
        self.played_games = None;
        self.playing_games = None;
        self.backlog_games = None;
        self.wishlist_games = None;
        self.all_reviews = None;
        cx.notify();

        let task = run_infallible(cx, async move {
            let username = backloggd::detect_signed_in_username().await?;
            match username {
                Some(user) => Ok(Some(backloggd::fetch_profile(&user).await?)),
                None => Ok(None),
            }
        });
        cx.spawn(async move |this, cx| {
            let res: Option<anyhow::Result<Option<BackloggdProfile>>> = task.await;
            let _ = this.update(cx, |this, cx| {
                this.loading_profile = false;
                match res {
                    Some(Ok(Some(prof))) => {
                        this.profile = Some(prof);
                        this.error = None;
                        if this.tab != ProfileTab::Overview {
                            this.load_tab_data(this.tab, cx);
                        }
                    }
                    Some(Ok(None)) => {
                        this.profile = None;
                        this.error = None;
                    }
                    Some(Err(e)) => {
                        this.error = Some(SharedString::from(format!("{e:#}")));
                    }
                    None => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn select_tab(&mut self, tab: ProfileTab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.load_tab_data(tab, cx);
        cx.notify();
    }

    fn load_tab_data(&mut self, tab: ProfileTab, cx: &mut Context<Self>) {
        let Some(username) = self.profile.as_ref().map(|p| p.username.clone()) else {
            return;
        };
        if let Some(shelf) = tab.shelf() {
            let already = match shelf {
                BackloggdShelf::Played => self.played_games.is_some(),
                BackloggdShelf::Playing => self.playing_games.is_some(),
                BackloggdShelf::Backlog => self.backlog_games.is_some(),
                BackloggdShelf::Wishlist => self.wishlist_games.is_some(),
            };
            if already {
                return;
            }
            self.shelf_loading = true;
            cx.notify();
            let user_for_revs = username.clone();
            let need_revs = shelf == BackloggdShelf::Played && self.all_reviews.is_none();
            let task = run_infallible(cx, async move {
                let games = backloggd::fetch_profile_shelf(&username, shelf).await;
                let revs = if need_revs {
                    backloggd::fetch_profile_reviews(&user_for_revs).await.ok()
                } else {
                    None
                };
                (games, revs)
            });
            cx.spawn(async move |this, cx| {
                let res = task.await;
                let _ = this.update(cx, |this, cx| {
                    this.shelf_loading = false;
                    if let Some((Ok(games), maybe_revs)) = res {
                        match shelf {
                            BackloggdShelf::Played => this.played_games = Some(games),
                            BackloggdShelf::Playing => this.playing_games = Some(games),
                            BackloggdShelf::Backlog => this.backlog_games = Some(games),
                            BackloggdShelf::Wishlist => this.wishlist_games = Some(games),
                        }
                        if let Some(revs) = maybe_revs {
                            this.all_reviews = Some(revs);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        } else if tab == ProfileTab::Reviews && self.all_reviews.is_none() {
            self.shelf_loading = true;
            cx.notify();
            let task = run_infallible(cx, async move {
                backloggd::fetch_profile_reviews(&username).await
            });
            cx.spawn(async move |this, cx| {
                let res = task.await;
                let _ = this.update(cx, |this, cx| {
                    this.shelf_loading = false;
                    if let Some(Ok(reviews)) = res {
                        this.all_reviews = Some(reviews);
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    fn start_sign_in(&mut self, cx: &mut Context<Self>) {
        if self.signing_in {
            return;
        }
        self.signing_in = true;
        self.error = None;
        cx.notify();
        let task = run_infallible(cx, async move { backloggd::sign_in_via_webview().await });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |this, cx| {
                this.signing_in = false;
                match res {
                    Some(Ok(Some(_))) => this.refresh_profile(cx),
                    Some(Ok(None)) => {}
                    Some(Err(e)) => {
                        this.error = Some(SharedString::from(format!("Sign-in failed: {e:#}")));
                    }
                    None => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_search(&mut self, query: String, cx: &mut Context<Self>) {
        let trimmed = query.trim().to_owned();
        if trimmed.is_empty() {
            self.search_results.clear();
            cx.notify();
            return;
        }
        self.search_busy = true;
        cx.notify();
        let task = run_infallible(cx, async move {
            backloggd::search_games_with_covers(&trimmed).await
        });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |this, cx| {
                this.search_busy = false;
                if let Some(Ok(matches)) = res {
                    this.search_results = matches;
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn log_out(&mut self, cx: &mut Context<Self>) {
        let _ = backloggd::save_session_cookie(None);
        self.profile = None;
        self.played_games = None;
        self.playing_games = None;
        self.backlog_games = None;
        self.wishlist_games = None;
        self.all_reviews = None;
        self.hovered_card = None;
        self.error = None;
        cx.notify();
    }

    fn find_review_for_slug(&self, slug: &str) -> Option<&BackloggdProfileReview> {
        self.all_reviews
            .as_deref()
            .and_then(|revs| revs.iter().find(|r| r.slug.eq_ignore_ascii_case(slug)))
            .or_else(|| {
                self.profile.as_ref().and_then(|p| {
                    p.recent_reviews
                        .iter()
                        .find(|r| r.slug.eq_ignore_ascii_case(slug))
                })
            })
    }

    fn render_game_grid(
        &self,
        games: &[BackloggdProfileGame],
        empty_msg: &'static str,
        show_played_brief: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let border = theme.border.opacity(0.5);
        let gold = theme.warning;
        if games.is_empty() {
            return div()
                .py_8()
                .text_sm()
                .text_color(muted)
                .child(empty_msg)
                .into_any_element();
        }
        let mut grid = h_flex().flex_wrap().gap_3();
        for (idx, g) in games.iter().enumerate() {
            let cover = (!g.cover_url.is_empty())
                .then(|| art_img(&g.cover_url, physical_width(rems(8.5), window), false, cx))
                .flatten();
            let game_id = g.game_id;
            let slug = g.slug.clone();
            let hover_key = format!("{}-{idx}-{}", self.tab.label(), g.slug);
            let is_hovered = self.hovered_card.as_deref() == Some(hover_key.as_str());
            let title = g.title.clone();
            let cover_url = (!g.cover_url.is_empty()).then(|| g.cover_url.clone());

            let matched_rev = show_played_brief
                .then(|| self.find_review_for_slug(&g.slug))
                .flatten();
            let rating_half = g
                .rating_half_stars
                .or_else(|| matched_rev.filter(|r| r.rating_half_stars > 0).map(|r| r.rating_half_stars));
            let reviewed_date = matched_rev
                .map(|r| r.reviewed_date.clone())
                .filter(|d| !d.is_empty());

            let hover_glow = BoxShadow {
                color: theme.primary.opacity(0.45),
                offset: point(px(0.0), px(4.0)),
                blur_radius: px(16.0),
                spread_radius: px(1.0),
                inset: false,
            };

            let brief_overlay = (show_played_brief
                && is_hovered
                && (rating_half.is_some() || reviewed_date.is_some()))
            .then(|| {
                v_flex()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .px_2()
                    .py_1p5()
                    .gap_0p5()
                    .bg(gpui_kit::black().opacity(0.84))
                    .when_some(rating_half, |d, h| {
                        d.child(render_earned_stars(h, 17.0, gold))
                    })
                    .when_some(reviewed_date, |d, date| {
                        d.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(gpui_kit::white().opacity(0.88))
                                .child(date),
                        )
                    })
            });

            grid = grid.child(
                v_flex()
                    .id(SharedString::from(format!("bl-prof-game-{idx}-{}", g.slug)))
                    .relative()
                    .when(is_hovered, |el| el.top(px(-4.0)))
                    .w(rems(8.5))
                    .gap_1p5()
                    .cursor_pointer()
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            if this.hovered_card.as_deref() != Some(hover_key.as_str()) {
                                this.hovered_card = Some(hover_key.clone());
                                cx.notify();
                            }
                        } else if this.hovered_card.as_deref() == Some(hover_key.as_str()) {
                            this.hovered_card = None;
                            cx.notify();
                        }
                    }))
                    .on_click(move |_, window, cx| {
                        open_backloggd_dialog_for_game(
                            game_id,
                            slug.clone(),
                            title.clone(),
                            cover_url.clone(),
                            window,
                            cx,
                        );
                    })
                    .child(
                        div()
                            .relative()
                            .w(rems(8.5))
                            .h(rems(11.4))
                            .rounded(theme.radius)
                            .overflow_hidden()
                            .border_1()
                            .border_color(if is_hovered { theme.primary } else { border })
                            .when(is_hovered, |el| el.shadow(vec![hover_glow]))
                            .bg(theme.secondary.opacity(0.4))
                            .when_some(cover, |d, img| {
                                d.child(
                                    img.size_full()
                                        .rounded(theme.radius)
                                        .object_fit(ObjectFit::Cover),
                                )
                            })
                            .when_some(brief_overlay, |d, ov| d.child(ov)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_medium()
                            .text_color(if is_hovered {
                                theme.primary
                            } else {
                                theme.foreground
                            })
                            .truncate()
                            .child(g.title.clone()),
                    ),
            );
        }
        grid.into_any_element()
    }

    fn render_reviews_list(
        &self,
        reviews: &[BackloggdProfileReview],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let border = theme.border.opacity(0.5);
        let gold = theme.warning;
        if reviews.is_empty() {
            return div()
                .py_6()
                .text_sm()
                .text_color(muted)
                .child("No reviews found yet.")
                .into_any_element();
        }
        let mut list = v_flex().gap_3();
        for (idx, rev) in reviews.iter().enumerate() {
            let cover = (!rev.cover_url.is_empty())
                .then(|| art_img(&rev.cover_url, physical_width(rems(4.5), window), false, cx))
                .flatten();
            let game_id = rev.game_id;
            let slug = rev.slug.clone();
            let title = rev.title.clone();
            let cover_url = (!rev.cover_url.is_empty()).then(|| rev.cover_url.clone());
            let rating_half = (rev.rating_half_stars > 0).then_some(rev.rating_half_stars);

            list = list.child(
                h_flex()
                    .id(SharedString::from(format!("bl-prof-rev-{idx}")))
                    .gap_3()
                    .p_3()
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(border)
                    .bg(theme.secondary.opacity(0.25))
                    .hover(|s| s.border_color(theme.primary))
                    .cursor_pointer()
                    .on_click(move |_, window, cx| {
                        open_backloggd_dialog_for_game(
                            game_id,
                            slug.clone(),
                            title.clone(),
                            cover_url.clone(),
                            window,
                            cx,
                        );
                    })
                    .child(
                        div()
                            .w(rems(4.2))
                            .h(rems(5.6))
                            .flex_shrink_0()
                            .rounded(theme.radius)
                            .overflow_hidden()
                            .border_1()
                            .border_color(border)
                            .bg(theme.secondary.opacity(0.5))
                            .when_some(cover, |d, img| {
                                d.child(img.size_full().object_fit(ObjectFit::Cover))
                            }),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1p5()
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
                                            .child(rev.title.clone()),
                                    )
                                    .when_some(rating_half, |d, h| {
                                        d.child(render_earned_stars(h, 16.0, gold))
                                    })
                                    .when(!rev.status.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded(px(4.0))
                                                .bg(theme.primary.opacity(0.18))
                                                .text_xs()
                                                .text_color(theme.foreground)
                                                .child(rev.status.clone()),
                                        )
                                    })
                                    .when(!rev.reviewed_date.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .text_xs()
                                                .text_color(muted)
                                                .child(rev.reviewed_date.clone()),
                                        )
                                    }),
                            )
                            .when(!rev.body.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(rev.body.clone()),
                                )
                            }),
                    ),
            );
        }
        list.into_any_element()
    }
}

impl Render for BackloggdView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let border = theme.border.opacity(0.55);
        let gold = theme.warning;

        let profile_url = self.profile.as_ref().map_or_else(
            || "https://backloggd.com/".to_owned(),
            |p| format!("https://backloggd.com/u/{}/", p.username),
        );

        let top_bar = h_flex()
            .justify_between()
            .items_center()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(crate::backloggd::backloggd_icon().text_color(gpui_kit::rgb(0xB8DCFF)))
                    .child(
                        div()
                            .text_xl()
                            .font_bold()
                            .text_color(theme.foreground)
                            .child("Backloggd"),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .w(rems(18.0))
                            .child(Input::new(&self.search_input)),
                    )
                    .child(
                        Button::new("bl-page-search")
                            .outline()
                            .small()
                            .disabled(self.search_busy)
                            .icon(Icon::new(IconName::Search))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let q = this.search_input.read(cx).value().to_string();
                                this.run_search(q, cx);
                            })),
                    )
                    .child(
                        Button::new("bl-page-refresh")
                            .outline()
                            .small()
                            .disabled(self.loading_profile)
                            .icon(Icon::new(IconName::RefreshCw))
                            .label("Refresh")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_profile(cx);
                            })),
                    )
                    .child(
                        Button::new("bl-page-open-webview")
                            .primary()
                            .small()
                            .icon(Icon::new(IconName::ExternalLink))
                            .label("Open Full Backloggd")
                            .on_click(move |_, _, _| {
                                let _ = backloggd::open_full_backloggd_webview(&profile_url);
                            }),
                    )
                    .when(self.profile.is_some(), |row| {
                        row.child(
                            Button::new("bl-page-logout")
                                .danger()
                                .small()
                                .label("Log out")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.log_out(cx);
                                })),
                        )
                    }),
            );

        let search_strip = (!self.search_results.is_empty()).then(|| {
            let results = self.search_results.clone();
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
                                .child("Search results (click any game to log or review)"),
                        )
                        .child(
                            Button::new("bl-qsearch-clear")
                                .ghost()
                                .xsmall()
                                .label("Clear")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.search_results.clear();
                                    cx.notify();
                                })),
                        ),
                )
                .child(self.render_game_grid(
                    &results,
                    "No matching games found.",
                    false,
                    window,
                    cx,
                ))
        });

        let body: AnyElement = if self.loading_profile && self.profile.is_none() {
            h_flex()
                .py_12()
                .justify_center()
                .items_center()
                .gap_2()
                .child(Spinner::new())
                .child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child("Loading your Backloggd profile…"),
                )
                .into_any_element()
        } else if let Some(prof) = self.profile.clone() {
            let avatar = prof
                .avatar_url
                .as_deref()
                .and_then(|u| art_img(u, physical_width(rems(4.5), window), false, cx));

            let stat_box = |label: &'static str, value: String| {
                v_flex()
                    .px_4()
                    .py_2()
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(border)
                    .bg(theme.secondary.opacity(0.35))
                    .items_center()
                    .child(
                        div()
                            .text_lg()
                            .font_bold()
                            .text_color(theme.foreground)
                            .child(value),
                    )
                    .child(div().text_xs().text_color(muted).child(label))
            };

            let mut hist_bars = h_flex().gap_1().items_end().h(px(44.0));
            for (i, pct) in prof.rating_bars.iter().enumerate() {
                let h_px = (pct * 0.42).max(2.0);
                hist_bars = hist_bars.child(
                    div()
                        .id(SharedString::from(format!("bl-hist-{i}")))
                        .w(px(10.0))
                        .h(px(h_px))
                        .rounded_t(px(2.0))
                        .bg(theme.primary.opacity(0.8))
                        .tooltip(move |window, cx| {
                            crate::tooltip::plain(
                                format!("{:.1} ★", (i + 1) as f32 * 0.5),
                                window,
                                cx,
                            )
                        }),
                );
            }

            let profile_card = h_flex()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap_4()
                .p_4()
                .rounded(theme.radius)
                .border_1()
                .border_color(border)
                .bg(theme.secondary.opacity(0.22))
                .child(
                    h_flex()
                        .gap_3p5()
                        .items_center()
                        .child(
                            div()
                                .w(rems(4.5))
                                .h(rems(4.5))
                                .rounded_full()
                                .overflow_hidden()
                                .border_2()
                                .border_color(theme.primary)
                                .bg(theme.secondary)
                                .when_some(avatar, |d, img| {
                                    d.child(
                                        img.size_full()
                                            .rounded_full()
                                            .object_fit(ObjectFit::Cover),
                                    )
                                }),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .child(
                                    div()
                                        .text_lg()
                                        .font_bold()
                                        .text_color(theme.foreground)
                                        .child(prof.username.clone()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(format!("backloggd.com/u/{}/", prof.username)),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .gap_3()
                        .items_center()
                        .child(stat_box("Games Played", prof.total_played.clone()))
                        .child(stat_box("This Year", prof.played_this_year.clone()))
                        .child(stat_box("Backloggd", prof.total_backlog.clone()))
                        .child(
                            v_flex()
                                .gap_1()
                                .px_3()
                                .py_1p5()
                                .rounded(theme.radius)
                                .border_1()
                                .border_color(border)
                                .bg(theme.secondary.opacity(0.35))
                                .child(hist_bars)
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(muted)
                                        .child("Ratings (0.5★–5.0★)"),
                                ),
                        ),
                );

            let mut tab_bar = h_flex().gap_1p5().flex_wrap();
            for tab in ProfileTab::ALL {
                let active = self.tab == tab;
                let btn = Button::new(SharedString::from(format!("bl-tab-{}", tab.label())))
                    .small()
                    .label(tab.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_tab(tab, cx);
                    }));
                tab_bar = tab_bar.child(if active { btn.primary() } else { btn.outline() });
            }

            let tab_content: AnyElement = if self.shelf_loading {
                h_flex()
                    .py_8()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new())
                    .child(div().text_sm().text_color(muted).child("Loading from Backloggd…"))
                    .into_any_element()
            } else {
                match self.tab {
                    ProfileTab::Overview => v_flex()
                        .gap_5()
                        .child(
                            v_flex()
                                .gap_2p5()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_bold()
                                        .text_color(theme.foreground)
                                        .child("Favorite Games"),
                                )
                                .child(self.render_game_grid(
                                    &prof.favorites,
                                    "No favorite games pinned on your Backloggd profile yet.",
                                    false,
                                    window,
                                    cx,
                                )),
                        )
                        .child(
                            v_flex()
                                .gap_2p5()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_bold()
                                        .text_color(theme.foreground)
                                        .child("Recently Reviewed"),
                                )
                                .child(self.render_reviews_list(&prof.recent_reviews, window, cx)),
                        )
                        .into_any_element(),
                    ProfileTab::Played => self.render_game_grid(
                        self.played_games.as_deref().unwrap_or(&[]),
                        "No played games found.",
                        true,
                        window,
                        cx,
                    ),
                    ProfileTab::Playing => self.render_game_grid(
                        self.playing_games.as_deref().unwrap_or(&[]),
                        "Not currently playing any games on Backloggd.",
                        false,
                        window,
                        cx,
                    ),
                    ProfileTab::Backlog => self.render_game_grid(
                        self.backlog_games.as_deref().unwrap_or(&[]),
                        "Your Backloggd backlog is empty.",
                        false,
                        window,
                        cx,
                    ),
                    ProfileTab::Wishlist => self.render_game_grid(
                        self.wishlist_games.as_deref().unwrap_or(&[]),
                        "Your Backloggd wishlist is empty.",
                        false,
                        window,
                        cx,
                    ),
                    ProfileTab::Reviews => self.render_reviews_list(
                        self.all_reviews
                            .as_deref()
                            .unwrap_or(&prof.recent_reviews),
                        window,
                        cx,
                    ),
                }
            };

            v_flex()
                .gap_4()
                .child(profile_card)
                .child(tab_bar)
                .child(tab_content)
                .into_any_element()
        } else {
            v_flex()
                .py_12()
                .items_center()
                .gap_3()
                .child(crate::backloggd::backloggd_icon().size(px(36.0)).text_color(gpui_kit::rgb(0xB8DCFF)))
                .child(
                    div()
                        .text_base()
                        .font_bold()
                        .text_color(theme.foreground)
                        .child("Connect your Backloggd profile"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child("Sign in to browse your profile, shelves, rating graph, and reviews right inside Irori."),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("bl-page-signin")
                                .primary()
                                .disabled(self.signing_in)
                                .label(if self.signing_in {
                                    "Signing in…"
                                } else {
                                    "Sign in to Backloggd"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_sign_in(cx);
                                })),
                        ),
                )
                .into_any_element()
        };

        v_flex()
            .id("backloggd-page")
            .track_focus(&self.focus_handle)
            .size_full()
            .overflow_y_scroll()
            .p_6()
            .gap_4()
            .child(top_bar)
            .when_some(search_strip, |d, s| d.child(s))
            .when_some(self.error.clone(), |d, err| {
                d.child(
                    div()
                        .p_3()
                        .rounded(theme.radius)
                        .border_1()
                        .border_color(theme.danger)
                        .text_xs()
                        .text_color(theme.danger)
                        .child(err),
                )
            })
            .child(body)
    }
}
