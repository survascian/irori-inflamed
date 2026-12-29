//! Neutral Netflix-style Spotlight landing page for Big Picture: displays only
//! the clearlogo (or title) and description of a randomly cycling game over its
//! full-bleed hero artwork, with zero trailer autoplay. Pressing Down reveals
//! bottom-right Play/Install, Details, and Trailer buttons and pauses rotation.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, px, rems,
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

/// Interval between automatic Spotlight game rotations.
pub(super) const SPOTLIGHT_CYCLE_INTERVAL: Duration = Duration::from_secs(10);

fn pseudo_random_index(len: usize, salt: u64) -> usize {
    if len <= 1 {
        return 0;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    // SplitMix64 avalanche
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
        // Prefer games that have hero artwork so the Netflix-style canvas looks crisp.
        let with_hero: Vec<Arc<GameInfo>> = pool
            .iter()
            .filter(|g| g.hero_art().is_some())
            .cloned()
            .collect();
        if with_hero.is_empty() { pool } else { with_hero }
    }

    /// Pick a new random game from the Spotlight pool, smoothly crossfade the
    /// hero artwork, and ensure its description is loaded.
    pub(super) fn pick_next_spotlight(&mut self, cx: &mut Context<Self>) {
        let pool = self.spotlight_pool(cx);
        if pool.is_empty() {
            self.spotlight_game = None;
            return;
        }
        self.spotlight_salt = self.spotlight_salt.wrapping_add(1);
        self.spotlight_trailer_on = false;
        let cur_id = self.spotlight_game.as_ref().map(|g| g.id());
        let mut ix = pseudo_random_index(pool.len(), self.spotlight_salt);
        if pool.len() > 1 && cur_id.as_ref() == Some(&pool[ix].id()) {
            ix = (ix + 1) % pool.len();
        }
        let chosen = pool[ix].clone();
        self.spotlight_game = Some(chosen.clone());
        if self.tab == Tab::Spotlight && self.page.is_none() {
            self.replace_hero(Some(chosen));
            self.ensure_home_description(cx);
        }
    }

    /// Ensure the currently spotlighted game still belongs to the configured
    /// pool (e.g. right after the user changes `Landing pool` in Customize).
    pub(super) fn sync_spotlight_source(&mut self, cx: &mut Context<Self>) {
        let key = irori_ui_bigpicture::look::spotlight_source_key();
        if self.spotlight_source_key != key || self.spotlight_game.is_none() {
            self.spotlight_source_key = key;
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
        // Show controller-aware button glyphs (e.g. X/A/Y on Xbox, □/✕/△ on PS)
        // ONLY when a physical controller is currently connected.
        let connected_kind = irori_ui::gamepad::model(cx)
            .and_then(|p| p.read(cx).primary().map(|i| i.kind));

        let pill_btn = |id: &'static str,
                        ix: usize,
                        primary: bool,
                        icon: IconName,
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
                .child(Icon::new(icon).small().text_color(fg))
                .child(label)
        };

        let play_btn = pill_btn(
            "bp-spotlight-play",
            0,
            true,
            if state.installed {
                IconName::Play
            } else {
                IconName::Download
            },
            GamepadInput::Alt,
            action.label(),
            cx,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.spotlight_actions_ix = Some(0);
            this.quick_action(window, cx);
            this.focus.focus(window, cx);
        }));

        let details_btn = pill_btn(
            "bp-spotlight-details",
            1,
            false,
            IconName::Info,
            GamepadInput::Confirm,
            t("bigpicture.hint.details"),
            cx,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.spotlight_actions_ix = Some(1);
            this.open_page(details_id.clone(), cx);
            this.focus.focus(window, cx);
        }));

        let trailer_btn = pill_btn(
            "bp-spotlight-trailer",
            2,
            false,
            if trailer_on {
                IconName::Square
            } else {
                IconName::Video
            },
            GamepadInput::Search,
            if trailer_on {
                SharedString::from("Stop Trailer")
            } else {
                SharedString::from("Trailer")
            },
            cx,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.spotlight_actions_ix = Some(2);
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

    /// Render the minimalist Netflix-style Spotlight landing screen: full-bleed
    /// hero backdrop with ONLY the clearlogo (or title) and description at
    /// bottom-left, plus bottom-right Play/Install, Details, and Trailer buttons
    /// revealed when the user presses Down.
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
        h_flex()
            .id("bp-spotlight-landing")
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
            .when_some(actions, |d, a| d.child(a))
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
                    self.spotlight_actions_ix = Some((ix + 1).min(2));
                    cx.notify();
                }
                GamepadInput::Up | GamepadInput::Back => {
                    self.spotlight_actions_ix = None;
                    self.spotlight_trailer_on = false;
                    cx.notify();
                }
                GamepadInput::Confirm => match ix {
                    0 => self.quick_action(window, cx),
                    1 => {
                        if let Some(id) = self.spotlight_game.as_ref().map(|g| g.id()) {
                            self.open_page(id, cx);
                        }
                    }
                    2 => {
                        self.spotlight_trailer_on = !self.spotlight_trailer_on;
                        cx.notify();
                    }
                    _ => {}
                },
                GamepadInput::Alt => {
                    self.quick_action(window, cx);
                }
                GamepadInput::Search => {
                    self.spotlight_actions_ix = Some(2);
                    self.spotlight_trailer_on = !self.spotlight_trailer_on;
                    cx.notify();
                }
                _ => {}
            }
            return;
        }
        match input {
            GamepadInput::Down => {
                // Reveal bottom-right Play/Install, Details, and Trailer actions.
                self.spotlight_actions_ix = Some(0);
                cx.notify();
            }
            GamepadInput::Left | GamepadInput::Right => {
                self.pick_next_spotlight(cx);
                cx.notify();
            }
            GamepadInput::Confirm => {
                if let Some(id) = self.spotlight_game.as_ref().map(|g| g.id()) {
                    self.open_page(id, cx);
                }
            }
            _ => {}
        }
    }
}
