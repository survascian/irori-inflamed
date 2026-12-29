//! Neutral Netflix-style Spotlight landing page for Big Picture: displays only
//! the clearlogo (or title) and description of a randomly cycling game over its
//! full-bleed hero artwork, with zero trailer autoplay. Preloads the next
//! game's description ahead of time so transitions never pop-in late. Pressing
//! Down reveals Play/Install, Details, Trailer, plus Left/Right edge arrows.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px, rems,
};
use irori_core::GameInfo;
use irori_ui::gamepad::GamepadInput;
use irori_ui::i18n::t;
use irori_ui::models;

use super::glyphs::glyph;
use super::home::InfoStyle;
use super::{BigPictureView, Colors, Tab};
use crate::layout::Metrics;
use crate::model::main_action;
use crate::text;

/// Interval between automatic Spotlight game rotations.
pub(super) const SPOTLIGHT_CYCLE_INTERVAL: Duration = Duration::from_secs(10);

/// Focus indices when Spotlight actions are revealed (`Down` from neutral):
/// `0` = Left-edge Previous arrow
/// `1` = Play / Install
/// `2` = Details
/// `3` = Trailer
/// `4` = Right-edge Next arrow
const ACT_PREV: usize = 0;
const ACT_PLAY: usize = 1;
const ACT_DETAILS: usize = 2;
const ACT_TRAILER: usize = 3;
const ACT_NEXT: usize = 4;

fn pseudo_random_index(len: usize, salt: u64) -> usize {
    if len <= 1 {
        return 0;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let mut z = nanos.wrapping_add(salt.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z as usize) % len
}

impl BigPictureView {
    /// Resolve the active Spotlight candidate pool from the user's configured
    /// `Landing pool` setting (`All games`, `Installed`, or a custom collection).
    pub(super) fn spotlight_pool(&self, cx: &App) -> Vec<Arc<GameInfo>> {
        let key = irori_ui_bigpicture::look::spotlight_source_key();
        let lib = models(cx).library.read(cx);
        let user = &lib.user;
        let all: Vec<Arc<GameInfo>> = lib
            .snapshot
            .games
            .iter()
            .filter(|g| !user.hidden.contains(&g.id().key()))
            .cloned()
            .collect();
        let filtered: Vec<Arc<GameInfo>> = if key == "installed" {
            all.iter().filter(|g| g.is_installed).cloned().collect()
        } else if let Some(col_name) = key.strip_prefix("collection:") {
            if let Some(keys) = user.categories.get(col_name) {
                all.iter()
                    .filter(|g| keys.contains(&g.id().key()))
                    .cloned()
                    .collect()
            } else {
                all.clone()
            }
        } else {
            all.clone()
        };
        let pool = if filtered.is_empty() { all } else { filtered };
        let with_hero: Vec<Arc<GameInfo>> = pool
            .iter()
            .filter(|g| g.hero_art().is_some())
            .cloned()
            .collect();
        if with_hero.is_empty() { pool } else { with_hero }
    }

    fn pick_random_excluding(
        &mut self,
        pool: &[Arc<GameInfo>],
        exclude: Option<&irori_core::GameId>,
    ) -> Option<Arc<GameInfo>> {
        if pool.is_empty() {
            return None;
        }
        self.spotlight_salt = self.spotlight_salt.wrapping_add(1);
        let mut ix = pseudo_random_index(pool.len(), self.spotlight_salt);
        if pool.len() > 1 && exclude == Some(&pool[ix].id()) {
            ix = (ix + 1) % pool.len();
        }
        Some(pool[ix].clone())
    }

    /// Pre-select the next Spotlight game and preload its description off the
    /// UI thread so when it rotates in, its description appears immediately.
    fn queue_next_spotlight(&mut self, pool: &[Arc<GameInfo>], cx: &mut Context<Self>) {
        let cur_id = self.spotlight_game.as_ref().map(|g| g.id());
        let next = self.pick_random_excluding(pool, cur_id.as_ref());
        self.spotlight_next = next.clone();
        let Some(next_game) = next else {
            self.spotlight_preload_task = None;
            return;
        };
        let id = next_game.id();
        if self.home_descriptions.contains_key(&id) {
            self.spotlight_preload_task = None;
            return;
        }
        if let Some((desc, user_locked)) = irori_ui::backend(cx).learned_description(&id)
            && (user_locked || !text::plain_text(&desc).is_empty())
        {
            self.spotlight_preload_task = None;
            return;
        }
        let b = irori_ui::backend(cx);
        let id_req = id.clone();
        let req = irori_ui::run(cx, async move { b.extra_info(&id_req).await }).abort_on_drop();
        self.spotlight_preload_task = Some(cx.spawn(async move |this, cx| {
            let fetched = req.await.ok().and_then(|e| {
                [e.short_description.as_deref(), e.description.as_deref()]
                    .into_iter()
                    .flatten()
                    .map(text::plain_text)
                    .find(|s| !s.is_empty())
            });
            let _ = this.update(cx, |this, _| {
                this.home_descriptions.insert(id, fetched);
            });
        }));
    }

    /// Advance to the preloaded next Spotlight game, smoothly crossfading the
    /// hero artwork and queuing/preloading the following game's description.
    pub(super) fn pick_next_spotlight(&mut self, cx: &mut Context<Self>) {
        let pool = self.spotlight_pool(cx);
        if pool.is_empty() {
            self.spotlight_game = None;
            self.spotlight_next = None;
            return;
        }
        self.spotlight_trailer_on = false;
        self.spotlight_changed_at = std::time::Instant::now();
        if let Some(prev) = self.spotlight_game.take() {
            if self.spotlight_history.len() >= 24 {
                self.spotlight_history.remove(0);
            }
            self.spotlight_history.push(prev);
        }
        let chosen = self
            .spotlight_next
            .take()
            .filter(|g| pool.iter().any(|p| p.id() == g.id()))
            .or_else(|| {
                let last_id = self.spotlight_history.last().map(|g| g.id());
                self.pick_random_excluding(&pool, last_id.as_ref())
            });
        self.spotlight_game = chosen.clone();
        if let Some(g) = chosen
            && self.tab == Tab::Spotlight
            && self.page.is_none()
        {
            self.replace_hero(Some(g));
            self.ensure_home_description(cx);
        }
        self.queue_next_spotlight(&pool, cx);
    }

    /// Step backward to the previously shown Spotlight game (or pick a fresh
    /// random one if history is empty).
    pub(super) fn pick_prev_spotlight(&mut self, cx: &mut Context<Self>) {
        self.spotlight_trailer_on = false;
        self.spotlight_changed_at = std::time::Instant::now();
        let Some(prev) = self.spotlight_history.pop() else {
            self.pick_next_spotlight(cx);
            return;
        };
        if let Some(cur) = self.spotlight_game.replace(prev.clone()) {
            self.spotlight_next = Some(cur);
        }
        if self.tab == Tab::Spotlight && self.page.is_none() {
            self.replace_hero(Some(prev));
            self.ensure_home_description(cx);
        }
    }

    /// Ensure the currently spotlighted game still belongs to the configured
    /// pool (e.g. right after the user changes `Landing pool` in Customize).
    pub(super) fn sync_spotlight_source(&mut self, cx: &mut Context<Self>) {
        let key = irori_ui_bigpicture::look::spotlight_source_key();
        if self.spotlight_source_key != key || self.spotlight_game.is_none() {
            self.spotlight_source_key = key;
            self.spotlight_history.clear();
            self.spotlight_next = None;
            self.pick_next_spotlight(cx);
        }
    }

    fn render_spotlight_actions(
        &self,
        game: &GameInfo,
        focused_ix: usize,
        c: Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = Self::game_state(game, cx);
        let action = main_action(state);
        let details_id = game.id();
        let trailer_on = self.spotlight_trailer_on;
        let connected_kind = irori_ui::gamepad::model(cx)
            .and_then(|p| p.read(cx).primary().map(|i| i.kind));

        let pill_btn = |id: &'static str,
                        ix: usize,
                        primary: bool,
                        shortcut: GamepadInput,
                        label: SharedString,
                        cx: &App| {
            let focused = focused_ix == ix;
            let bg = if primary {
                c.ring
            } else if focused {
                c.foreground.opacity(0.22)
            } else {
                c.foreground.opacity(0.12)
            };
            let fg = if primary { c.background } else { c.foreground };
            let btn_glyph = connected_kind.map(|k| glyph(shortcut, Some(k), c, cx));
            h_flex()
                .id(id)
                .role(Role::Button)
                .cursor_pointer()
                .gap_2()
                .items_center()
                .px_5()
                .py(px(10.))
                .rounded_full()
                .bg(bg)
                .border_2()
                .border_color(if focused {
                    c.ring
                } else if primary {
                    c.ring
                } else {
                    c.foreground.opacity(0.22)
                })
                .text_color(fg)
                .font_semibold()
                .text_sm()
                .when(focused, |d| d.shadow_md())
                .when_some(btn_glyph, |d, g| d.child(g))
                .child(label)
        };

        let play_btn = pill_btn(
            "bp-spotlight-play",
            ACT_PLAY,
            true,
            GamepadInput::Alt,
            action.label(),
            cx,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.spotlight_actions_ix = Some(ACT_PLAY);
            this.quick_action(window, cx);
            this.focus.focus(window, cx);
        }));

        let details_btn = pill_btn(
            "bp-spotlight-details",
            ACT_DETAILS,
            false,
            GamepadInput::Confirm,
            t("bigpicture.hint.details"),
            cx,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.spotlight_actions_ix = Some(ACT_DETAILS);
            this.open_page(details_id.clone(), cx);
            this.focus.focus(window, cx);
        }));

        let trailer_btn = pill_btn(
            "bp-spotlight-trailer",
            ACT_TRAILER,
            false,
            GamepadInput::Search,
            if trailer_on {
                SharedString::from("Stop Trailer")
            } else {
                SharedString::from("Trailer")
            },
            cx,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.spotlight_actions_ix = Some(ACT_TRAILER);
            this.spotlight_trailer_on = !this.spotlight_trailer_on;
            cx.notify();
            this.focus.focus(window, cx);
        }));

        h_flex()
            .flex_shrink_0()
            .gap_3()
            .items_center()
            .child(play_btn)
            .child(details_btn)
            .child(trailer_btn)
            .into_any_element()
    }

    fn render_edge_arrow(
        &self,
        id: &'static str,
        icon: IconName,
        focused: bool,
        c: Colors,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let fg = if focused { c.background } else { c.foreground };
        div()
            .id(id)
            .role(Role::Button)
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .size(rems(2.75))
            .rounded_full()
            .bg(if focused {
                c.ring
            } else {
                c.background.opacity(0.55)
            })
            .border_2()
            .border_color(if focused {
                c.ring
            } else {
                c.foreground.opacity(0.24)
            })
            .text_color(fg)
            .when(focused, |d| d.shadow_md())
            .child(Icon::new(icon).size(rems(1.35)).text_color(fg))
    }

    /// Render the minimalist Netflix-style Spotlight landing screen: full-bleed
    /// hero backdrop with ONLY the clearlogo (or title) and description at
    /// bottom-left, plus bottom-right Play/Install, Details, Trailer, and
    /// left/right edge carousel arrows revealed when the user presses Down.
    pub(super) fn render_spotlight_landing(
        &mut self,
        c: Colors,
        m: Metrics,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.sync_spotlight_source(cx);
        let game = self.spotlight_game.clone();
        let show_actions = self.spotlight_actions_ix;
        let hero_block = game.as_ref().map(|g| {
            let style = InfoStyle {
                title: if m.compact { 2.5 } else { 3.75 },
                logo: if m.compact { 4.2 } else { 7.0 },
                lines: if m.compact { 2 } else { 3 },
                centered: false,
                max_w: m.width * if show_actions.is_some() { 0.48 } else { 0.56 },
            };
            self.game_info(g, style, c, window, cx)
        });
        let actions = show_actions.and_then(|ix| {
            game.as_ref()
                .map(|g| self.render_spotlight_actions(g, ix, c, cx))
        });

        let left_arrow = show_actions.map(|ix| {
            div()
                .absolute()
                .left(rems(1.25))
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .child(
                    self.render_edge_arrow(
                        "bp-spotlight-prev",
                        IconName::ChevronLeft,
                        ix == ACT_PREV,
                        c,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.spotlight_actions_ix = Some(ACT_PREV);
                        this.pick_prev_spotlight(cx);
                        cx.notify();
                        this.focus.focus(window, cx);
                    })),
                )
        });

        let right_arrow = show_actions.map(|ix| {
            div()
                .absolute()
                .right(rems(1.25))
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .child(
                    self.render_edge_arrow(
                        "bp-spotlight-next",
                        IconName::ChevronRight,
                        ix == ACT_NEXT,
                        c,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.spotlight_actions_ix = Some(ACT_NEXT);
                        this.pick_next_spotlight(cx);
                        cx.notify();
                        this.focus.focus(window, cx);
                    })),
                )
        });

        div()
            .id("bp-spotlight-landing")
            .relative()
            .size_full()
            .child(
                h_flex()
                    .size_full()
                    .items_end()
                    .justify_between()
                    .gap_6()
                    .px(rems(m.gutter))
                    .pb(rems(2.2))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .justify_end()
                            .children(hero_block),
                    )
                    .when_some(actions, |d, a| d.child(a)),
            )
            .when_some(left_arrow, |d, a| d.child(a))
            .when_some(right_arrow, |d, a| d.child(a))
            .into_any_element()
    }

    /// Input handler while on the Spotlight landing screen.
    pub(super) fn spotlight_input(
        &mut self,
        input: GamepadInput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ix) = self.spotlight_actions_ix {
            match input {
                GamepadInput::Left => {
                    self.spotlight_actions_ix = Some(ix.saturating_sub(1));
                    cx.notify();
                }
                GamepadInput::Right => {
                    self.spotlight_actions_ix = Some((ix + 1).min(ACT_NEXT));
                    cx.notify();
                }
                GamepadInput::Up | GamepadInput::Back => {
                    self.spotlight_actions_ix = None;
                    self.spotlight_trailer_on = false;
                    self.spotlight_changed_at = std::time::Instant::now();
                    cx.notify();
                }
                GamepadInput::Confirm => match ix {
                    ACT_PREV => {
                        self.pick_prev_spotlight(cx);
                        cx.notify();
                    }
                    ACT_PLAY => self.quick_action(window, cx),
                    ACT_DETAILS => {
                        if let Some(id) = self.spotlight_game.as_ref().map(|g| g.id()) {
                            self.open_page(id, cx);
                        }
                    }
                    ACT_TRAILER => {
                        self.spotlight_trailer_on = !self.spotlight_trailer_on;
                        cx.notify();
                    }
                    ACT_NEXT => {
                        self.pick_next_spotlight(cx);
                        cx.notify();
                    }
                    _ => {}
                },
                GamepadInput::Alt => {
                    self.quick_action(window, cx);
                }
                GamepadInput::Search => {
                    self.spotlight_actions_ix = Some(ACT_TRAILER);
                    self.spotlight_trailer_on = !self.spotlight_trailer_on;
                    cx.notify();
                }
                _ => {}
            }
            return;
        }
        match input {
            GamepadInput::Down => {
                // Reveal bottom-right Play/Install, Details, Trailer + Left/Right edge arrows.
                self.spotlight_actions_ix = Some(ACT_PLAY);
                cx.notify();
            }
            GamepadInput::Left => {
                self.pick_prev_spotlight(cx);
                cx.notify();
            }
            GamepadInput::Right => {
                self.pick_next_spotlight(cx);
                cx.notify();
            }
            GamepadInput::Confirm => {
                if let Some(id) = self.spotlight_game.as_ref().map(|g| g.id()) {
                    self.open_page(id, cx);
                }
            }
            GamepadInput::Back => {
                if !irori_core::platform::in_standalone_session() {
                    crate::exit_big_picture(cx);
                }
            }
            _ => {}
        }
    }
}
