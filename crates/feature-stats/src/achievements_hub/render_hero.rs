//! Sticky header bar, atmospheric Hero Trophy Cabinet (Hunter Level, Tier
//! Medallions, Completion Ring, 12-Month Activity Chart & Streak, Rarest
//! Spotlight), and Pinned Favorite Trophies showcase.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Hsla, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _, div,
    linear_color_stop, linear_gradient, px, relative, rems,
};
use irori_ui::UiColors;
use irori_ui::components::{Pill, PillTone, SectionTitle, art_img};
use irori_ui::nav;
use irori_ui::style::{KeyboardFocusable as _, caption, panel};
use irori_ui::surface::{hover_wash, surface_inset};

use super::{AchievementsHubView, HubTab};

impl AchievementsHubView {
    pub(super) fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = UiColors::of(cx);
        let (fg, primary) = {
            let th = cx.theme();
            (th.foreground, th.primary)
        };
        let hover_bg = hover_wash(cx);
        let hairline = irori_ui::surface::hairline_color(cx);

        let tabs = h_flex()
            .items_center()
            .gap_1()
            .p_1()
            .rounded_full()
            .bg(c.muted_bg.opacity(0.65))
            .border_1()
            .border_color(hairline)
            .children(HubTab::ALL.into_iter().map(|tab| {
                let active = self.tab == tab;
                let badge = match tab {
                    HubTab::HuntersQueue if !self.hunters_indices.is_empty() => {
                        Some(self.hunters_indices.len().to_string())
                    }
                    _ => None,
                };
                h_flex()
                    .id(tab.id())
                    .keyboard_focusable(cx)
                    .cursor_pointer()
                    .px_3()
                    .py_1()
                    .gap_1p5()
                    .rounded_full()
                    .text_xs()
                    .font_semibold()
                    .when(active, |d| {
                        d.bg(primary.opacity(0.20))
                            .border_1()
                            .border_color(primary.opacity(0.45))
                            .text_color(fg)
                    })
                    .when(!active, |d| {
                        d.border_1()
                            .border_color(gpui_kit::transparent_black())
                            .text_color(c.muted)
                            .hover(move |s| s.bg(hover_bg).text_color(fg))
                    })
                    .child(Icon::new(tab.icon()).xsmall())
                    .child(tab.label())
                    .when_some(badge, |d, count| {
                        d.child(
                            div()
                                .px_1p5()
                                .rounded_full()
                                .bg(c.warning.opacity(0.2))
                                .text_color(c.warn_fg)
                                .child(count),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.tab != tab {
                            this.tab = tab;
                            this.scroll_to_top();
                            cx.notify();
                        }
                    }))
            }));

        h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .px_6()
            .py_3p5()
            .border_b_1()
            .border_color(hairline)
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .min_w_0()
                    .child(
                        div()
                            .size(rems(2.35))
                            .flex_shrink_0()
                            .rounded(rems(0.75))
                            .bg(c.warning.opacity(0.16))
                            .border_1()
                            .border_color(c.warning.opacity(0.35))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(IconName::Trophy).size_5().text_color(c.warn_fg)),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_bold()
                                            .text_color(fg)
                                            .child("Achievements"),
                                    )
                                    .when(self.totals.games > 0, |d| {
                                        d.child(
                                            Pill::tonal(
                                                format!(
                                                    "Lv. {} · {}",
                                                    self.tiers.level, self.tiers.rank_title
                                                )
                                                .into(),
                                                PillTone::Warning,
                                            )
                                            .mono(),
                                        )
                                    }),
                            ),
                    )
                    .child(tabs),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div().w(rems(14.5)).child(
                            Input::new(&self.search)
                                .small()
                                .cleanable(true)
                                .prefix(Icon::new(IconName::Search).xsmall()),
                        ),
                    )
                    .child(
                        Button::new("ach-hub-download-icons")
                            .small()
                            .outline()
                            .icon(IconName::Download)
                            .loading(self.downloading_icons)
                            .disabled(self.downloading_icons)
                            .tooltip("Download & cache missing achievement icons locally")
                            .label(if self.downloading_icons {
                                "Downloading…"
                            } else {
                                "Download Icons"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.download_missing_icons(window, cx)
                            })),
                    )
                    .child(
                        Button::new("ach-hub-scan")
                            .small()
                            .primary()
                            .icon(IconName::RefreshCw)
                            .loading(self.scanning)
                            .disabled(self.scanning)
                            .label(if self.scanning {
                                "Scanning…"
                            } else {
                                "Scan Library"
                            })
                            .on_click(cx.listener(|this, _, window, cx| this.scan_all(window, cx))),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_hero_cabinet(&self, icon_px: u32, cx: &mut Context<Self>) -> AnyElement {
        let (mono, chart_2, primary, radius, bg_color) = {
            let th = cx.theme();
            (
                th.mono_font_family.clone(),
                th.chart_2,
                th.primary,
                th.radius,
                th.background,
            )
        };
        let c = UiColors::of(cx);
        let totals = &self.totals;
        let overall_pct = if totals.total == 0 {
            0.0
        } else {
            (totals.known_unlocked as f32 / totals.total as f32 * 100.0).clamp(0.0, 100.0)
        };
        let pct_round = overall_pct.round() as u32;

        let backdrop_img = self
            .hero_backdrop_url
            .as_deref()
            .and_then(|url| art_img(url, 960, true, cx));

        let ring = ProgressCircle::new("ach-hub-overall-ring")
            .size(rems(6.25))
            .color(chart_2)
            .value(overall_pct)
            .child(
                v_flex()
                    .items_center()
                    .font_family(mono.clone())
                    .child(div().text_xl().font_extrabold().child(format!("{pct_round}%")))
                    .child(div().text_xs().text_color(c.muted).child("overall")),
            );

        // Hunter Level XP bar + Trophy Tier Medallions
        let tier_chip = |label: &'static str, count: usize, color: Hsla| {
            h_flex()
                .px_2p5()
                .py_1()
                .gap_1p5()
                .rounded_full()
                .bg(color.opacity(0.14))
                .border_1()
                .border_color(color.opacity(0.32))
                .items_center()
                .child(div().size_2().rounded_full().bg(color))
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_xs()
                        .font_bold()
                        .text_color(color)
                        .child(count.to_string()),
                )
                .child(div().text_xs().text_color(c.muted).child(label))
        };

        let tier_row = h_flex()
            .flex_wrap()
            .gap_2()
            .child(tier_chip("Platinum", self.tiers.platinum, c.info))
            .child(tier_chip("Diamond <5%", self.tiers.diamond, chart_2))
            .child(tier_chip("Gold <15%", self.tiers.gold, c.warn_fg))
            .child(tier_chip("Silver <40%", self.tiers.silver, c.fg.opacity(0.75)))
            .child(tier_chip("Bronze", self.tiers.bronze, primary.opacity(0.85)));

        let level_strip = v_flex()
            .w_full()
            .gap_1()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_bold()
                                    .child(format!("Level {} · {}", self.tiers.level, self.tiers.rank_title)),
                            )
                            .child(
                                div()
                                    .font_family(mono.clone())
                                    .text_xs()
                                    .text_color(c.warn_fg)
                                    .child(format!("{} Trophy Score", self.tiers.score)),
                            ),
                    )
                    .child(
                        div()
                            .font_family(mono.clone())
                            .text_xs()
                            .text_color(c.muted)
                            .child(format!(
                                "{} / {} unlocked · {} games ({:.0}% avg)",
                                totals.unlocked, totals.total, totals.games, self.avg_pct
                            )),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(6.))
                    .rounded_full()
                    .overflow_hidden()
                    .bg(c.muted_bg)
                    .child(
                        div()
                            .h_full()
                            .w(relative((self.tiers.level_progress / 100.0).clamp(0.02, 1.0)))
                            .rounded_full()
                            .bg(linear_gradient(
                                90.,
                                linear_color_stop(c.warning, 0.0),
                                linear_color_stop(chart_2, 1.0),
                            )),
                    ),
            );

        // 12-Month Activity Bar Chart + Streak
        let max_month = self
            .monthly_activity
            .iter()
            .map(|b| b.count)
            .max()
            .unwrap_or(1)
            .max(1);
        let chart_bars = h_flex()
            .w_full()
            .h(rems(3.8))
            .items_end()
            .gap_1p5()
            .children(self.monthly_activity.iter().enumerate().map(|(ix, b)| {
                let ratio = (b.count as f32 / max_month as f32).clamp(0.0, 1.0);
                let h_px = if b.count == 0 {
                    px(3.)
                } else {
                    px(8. + ratio * 38.)
                };
                let tip: SharedString = format!("{}: {} unlocks", b.label, b.count).into();
                v_flex()
                    .id(SharedString::from(format!("ach-month-bar-{ix}")))
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .justify_end()
                    .gap_1()
                    .tooltip(move |window, cx| irori_ui::tooltip::plain(tip.clone(), window, cx))
                    .child(
                        div()
                            .w_full()
                            .max_w(rems(1.1))
                            .h(h_px)
                            .rounded_t(px(3.))
                            .bg(if b.count == 0 {
                                c.muted_bg
                            } else {
                                chart_2.opacity(0.45 + 0.55 * ratio)
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(c.muted)
                            .truncate()
                            .child(b.label.clone()),
                    )
            }));

        let activity_card = surface_inset(cx)
            .flex()
            .flex_col()
            .flex_grow(4.)
            .flex_basis(rems(20.))
            .min_w(rems(18.))
            .p_4()
            .gap_2p5()
            .bg(bg_color.opacity(0.72))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(caption("12-Month Unlock Pulse", cx))
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .when_some(self.best_month.clone(), |d, (m, cnt)| {
                                d.child(
                                    Pill::tonal(format!("Best: {m} ({cnt})").into(), PillTone::Info)
                                        .mono(),
                                )
                            })
                            .when(self.longest_streak_days > 1, |d| {
                                d.child(
                                    Pill::tonal(
                                        format!("{}d streak", self.longest_streak_days).into(),
                                        PillTone::Success,
                                    )
                                    .mono(),
                                )
                            }),
                    ),
            )
            .child(chart_bars);

        let rarest_card = self.rarest_spotlight.as_ref().map(|entry| {
            let u = &entry.unlock;
            let rarity_pill = (u.rarity > 0.0).then(|| {
                Pill::tonal(format!("{:.1}% rare", u.rarity).into(), PillTone::Warning).mono()
            });
            let icon = self.achievement_icon(&u.icon, icon_px, 3.25, Some(c.warning), cx);
            v_flex()
                .id("ach-hub-rarest-spotlight")
                .flex_grow(3.)
                .flex_basis(rems(17.))
                .min_w(rems(15.))
                .justify_between()
                .gap_2p5()
                .p_4()
                .rounded(radius)
                .bg(bg_color.opacity(0.76))
                .border_1()
                .border_color(c.warning.opacity(0.38))
                .when_some(entry.game_id.clone(), |d, id| {
                    d.keyboard_focusable(cx)
                        .cursor_pointer()
                        .hover(move |s| s.bg(c.warning.opacity(0.16)))
                        .on_click(move |_, _, cx| nav::open_game_achievements(id.clone(), cx))
                })
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(caption("Rarest Trophy", cx).text_color(c.warn_fg))
                        .children(rarity_pill),
                )
                .child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .items_center()
                        .gap_3()
                        .child(icon)
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_bold()
                                        .line_clamp(2)
                                        .child(u.name.clone()),
                                )
                                .when(!entry.game_title.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_xs()
                                            .text_color(c.muted)
                                            .truncate()
                                            .child(entry.game_title.clone()),
                                    )
                                }),
                        ),
                )
        });

        // Atmospheric Hero Container with subtle blurred game artwork behind the cabinet
        div()
            .relative()
            .w_full()
            .rounded(rems(0.9))
            .overflow_hidden()
            .border_1()
            .border_color(irori_ui::surface::hairline_color(cx))
            .when_some(backdrop_img, |d, img_el| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .opacity(0.24)
                        .child(
                            img_el
                                .image_cache(&self.images)
                                .size_full()
                                .object_fit(ObjectFit::Cover),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(linear_gradient(
                            180.,
                            linear_color_stop(bg_color.opacity(0.45), 0.0),
                            linear_color_stop(bg_color.opacity(0.94), 1.0),
                        )),
                )
            })
            .child(
                v_flex()
                    .relative()
                    .w_full()
                    .p_5()
                    .gap_4()
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .items_center()
                            .gap_5()
                            .child(ring)
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(rems(18.))
                                    .gap_3()
                                    .child(level_strip)
                                    .child(tier_row),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .items_stretch()
                            .gap_3()
                            .child(activity_card)
                            .children(rarest_card),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_pinned_showcase(
        &self,
        icon_px: u32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.pinned_resolved.is_empty() {
            return None;
        }
        let c = UiColors::of(cx);
        let items: Vec<AnyElement> = self
            .pinned_resolved
            .iter()
            .enumerate()
            .map(|(ix, entry)| {
                self.render_unlock_tile(
                    format!("ach-pinned-{ix}").into(),
                    entry,
                    icon_px,
                    true,
                    cx,
                )
            })
            .collect();
        Some(
            panel(cx)
                .gap_3()
                .bg(c.info.opacity(0.04))
                .border_color(c.info.opacity(0.24))
                .child(
                    SectionTitle::new("Pinned Trophy Showcase").trailing(
                        Pill::tonal(
                            format!("{}/{} Pinned", self.pinned_resolved.len(), super::MAX_PINNED)
                                .into(),
                            PillTone::Info,
                        )
                        .mono(),
                    ),
                )
                .child(div().grid().grid_cols(3).gap_2().children(items))
                .into_any_element(),
        )
    }
}
