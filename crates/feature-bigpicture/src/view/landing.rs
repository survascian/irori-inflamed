//! Neutral Netflix-style Spotlight landing page for Big Picture: displays only
//! the clearlogo (or title) and description of a randomly cycling game over its
//! full-bleed hero artwork, with zero trailer autoplay. Moving Down or switching
//! to Home drops straight into the regular Installed Library dashboard.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui_kit::component::v_flex;
use gpui_kit::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Styled as _, Window, rems,
};
use irori_core::GameInfo;
use irori_ui::gamepad::GamepadInput;
use irori_ui::models;

use super::home::InfoStyle;
use super::{BigPictureView, Colors, Tab};
use crate::layout::Metrics;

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

    /// Render the minimalist Netflix-style Spotlight landing screen: full-bleed
    /// hero backdrop with ONLY the clearlogo (or title) and description at
    /// bottom-left, no buttons, no shelves, and no trailer autoplay.
    pub(super) fn render_spotlight_landing(
        &mut self,
        c: Colors,
        m: Metrics,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.sync_spotlight_source(cx);
        let game = self.spotlight_game.clone();
        let hero_block = game.as_ref().map(|g| {
            let style = InfoStyle {
                title: if m.compact { 2.5 } else { 3.75 },
                logo: if m.compact { 4.2 } else { 7.0 },
                lines: if m.compact { 2 } else { 3 },
                centered: false,
                max_w: m.width * 0.56,
            };
            self.game_info(g, style, c, window, cx)
        });
        v_flex()
            .id("bp-spotlight-landing")
            .size_full()
            .justify_end()
            .px(rems(m.gutter))
            .pb(rems(2.2))
            .children(hero_block)
            .into_any_element()
    }

    /// Input handler while on the Spotlight landing screen.
    pub(super) fn spotlight_input(
        &mut self,
        input: GamepadInput,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match input {
            GamepadInput::Down => {
                // Drop straight into the regular Home Game Dashboard (Installed Library).
                self.set_tab(Tab::Home, cx);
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
