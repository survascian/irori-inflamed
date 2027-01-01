//! Overview sections (Hall of Fame, Recent/Rarest Showcases, Paginated Games
//! Directory with Compact/Rich Art mode, store filters, icon tooltips, and
//! inline Quick-Peek), plus the Unlock Timeline and Hunter's Queue tabs.

use chrono::Local;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _, div,
    linear_color_stop, linear_gradient, px, relative, rems,
};
use irori_core::settings::CoverShape;
use irori_ui::UiColors;
use irori_ui::components::{
    GameCover, Pill, PillTone, SectionTitle, StoreBadge, art_img, inline_empty_state,
};
use irori_ui::nav;
use irori_ui::style::{KeyboardFocusable as _, caption, panel};
use irori_ui::surface::{hover_wash, surface_inset};

use crate::stats::text;

use super::{
    AchievementsHubView, CardStyle, GAMES_PER_PAGE, HubFilter, HubSort, ResolvedUnlock,
    TIMELINE_PER_PAGE, runner_label,
};

impl AchievementsHubView {
    pub(super) fn render_overview_tab(&self, icon_px: u32, cx: &mut Context<Self>) -> AnyElement {
        if self.totals.games == 0 {
            return panel(cx)
                .child(inline_empty_state(
                    IconName::Trophy,
                    "No achievements indexed yet — click Scan Library to pull achievements from all your games."
                        .into(),
                    None,
                    cx,
                ))
                .into_any_element();
        }
        let query = self.search.read(cx).value().trim().to_string();
        if !query.is_empty() {
            let matching_ach: Vec<AnyElement> = self
                .filtered_timeline_indices
                .iter()
                .take(8)
                .enumerate()
                .map(|(ix, &t_ix)| {
                    let entry = &self.all_timeline[t_ix];
                    self.render_unlock_tile(
                        format!("ach-search-hit-{ix}").into(),
                        entry,
                        icon_px,
                        entry.unlock.rarity > 0.0 && entry.unlock.rarity < 10.0,
                        cx,
                    )
                })
                .collect();
            let ach_panel = (!matching_ach.is_empty()).then(|| {
                let total_hits = self.filtered_timeline_indices.len();
                panel(cx)
                    .gap_3()
                    .child(
                        SectionTitle::new(format!("Matching Achievements ({total_hits})"))
                            .when(total_hits > 8, |st| {
                                st.trailing(
                                    Button::new("ach-search-see-timeline")
                                        .xsmall()
                                        .ghost()
                                        .label("View all in Timeline →")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.tab = super::HubTab::Timeline;
                                            this.scroll_to_top();
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
                    .child(div().grid().grid_cols(2).gap_2().children(matching_ach))
            });
            return v_flex()
                .w_full()
                .gap_4()
                .child(self.render_games_directory(icon_px, cx))
                .children(ach_panel)
                .into_any_element();
        }
        v_flex()
            .w_full()
            .gap_4()
            .child(self.render_hero_cabinet(icon_px, cx))
            .children(self.render_pinned_showcase(icon_px, cx))
            .children(self.render_hall_of_fame(cx))
            .children(self.render_showcases(icon_px, cx))
            .child(self.render_games_directory(icon_px, cx))
            .into_any_element()
    }

    pub(super) fn render_hall_of_fame(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.perfect_indices.is_empty() {
            return None;
        }
        let c = UiColors::of(cx);
        let (radius, mono) = {
            let th = cx.theme();
            (th.radius, th.mono_font_family.clone())
        };
        let count_pill = Pill::tonal(
            format!("{} Perfect", self.perfect_indices.len()).into(),
            PillTone::Warning,
        )
        .mono();
        Some(
            panel(cx)
                .gap_3()
                .bg(c.warning.opacity(0.04))
                .border_color(c.warning.opacity(0.24))
                .child(SectionTitle::new("Hall of Fame · 100% Completed").trailing(count_pill))
                .child(
                    div()
                        .w_full()
                        .grid()
                        .grid_cols(4)
                        .gap_3()
                        .children(self.perfect_indices.iter().enumerate().map(|(ix, &row_ix)| {
                            let row = &self.all_rows[row_ix];
                            let id = row.id.clone();
                            let hover_bg = c.warning.opacity(0.14);
                            h_flex()
                                .id(SharedString::from(format!("ach-hof-{ix}")))
                                .keyboard_focusable(cx)
                                .cursor_pointer()
                                .w_full()
                                .min_w_0()
                                .p_2p5()
                                .gap_2p5()
                                .items_center()
                                .rounded(radius)
                                .bg(c.warning.opacity(0.07))
                                .border_1()
                                .border_color(c.warning.opacity(0.28))
                                .hover(move |s| s.bg(hover_bg))
                                .on_click(move |_, _, cx| {
                                    nav::open_game_achievements(id.clone(), cx)
                                })
                                .child(
                                    GameCover::new(row.game.clone())
                                        .shape(CoverShape::Portrait)
                                        .width(rems(2.6))
                                        .radius(px(5.)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_bold()
                                                .line_clamp(2)
                                                .child(row.game.title.clone()),
                                        )
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap_1()
                                                .child(
                                                    Icon::new(IconName::Trophy)
                                                        .xsmall()
                                                        .text_color(c.warn_fg),
                                                )
                                                .child(
                                                    div()
                                                        .font_family(mono.clone())
                                                        .text_xs()
                                                        .font_semibold()
                                                        .text_color(c.warn_fg)
                                                        .child(format!(
                                                            "{}/{} · {}",
                                                            row.unlocked,
                                                            row.total,
                                                            if row.mastered { "Mastered" } else { "100%" }
                                                        )),
                                                ),
                                        ),
                                )
                        })),
                )
                .into_any_element(),
        )
    }

    pub(super) fn render_unlock_tile(
        &self,
        id: SharedString,
        entry: &ResolvedUnlock,
        icon_px: u32,
        gold_accent: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = UiColors::of(cx);
        let u = &entry.unlock;
        let when = irori_core::util::parse_rfc3339(&u.at)
            .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0))
            .map(|d| text::short_date(d.with_timezone(&Local).date_naive()))
            .unwrap_or_default();
        let sub = match (!entry.game_title.is_empty(), !when.is_empty()) {
            (true, true) => format!("{} · {when}", entry.game_title),
            (true, false) => entry.game_title.clone(),
            (false, true) => when.to_string(),
            (false, false) => String::new(),
        };
        let rarity_pill = (u.rarity > 0.0).then(|| {
            let tone = if u.rarity < 10.0 {
                PillTone::Warning
            } else {
                PillTone::Neutral
            };
            Pill::tonal(format!("{:.1}%", u.rarity).into(), tone).mono()
        });
        let hover_bg = if gold_accent {
            c.warning.opacity(0.14)
        } else {
            hover_wash(cx)
        };
        let pinned = self.is_pinned(&entry.pin_key);
        let pin_key = entry.pin_key.clone();
        let pin_btn_id: SharedString = format!("pin-{id}").into();
        let icon = self.achievement_icon(&u.icon, icon_px, 2.5, gold_accent.then_some(c.warning), cx);

        surface_inset(cx)
            .id(id)
            .flex()
            .flex_row()
            .min_w_0()
            .p_2p5()
            .gap_2p5()
            .items_center()
            .when(gold_accent, |d| {
                d.bg(c.warning.opacity(0.06))
                    .border_1()
                    .border_color(c.warning.opacity(0.24))
            })
            .when_some(entry.game_id.clone(), |d, target| {
                d.keyboard_focusable(cx)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(move |_, _, cx| nav::open_game_achievements(target.clone(), cx))
            })
            .child(icon)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_xs()
                            .font_semibold()
                            .truncate()
                            .child(u.name.clone()),
                    )
                    .when(!sub.is_empty(), |d| {
                        d.child(div().text_xs().text_color(c.muted).truncate().child(sub))
                    }),
            )
            .children(rarity_pill.map(|p| div().flex_shrink_0().child(p)))
            .child(
                div()
                    .id(pin_btn_id)
                    .flex_shrink_0()
                    .p_1()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(move |s| s.bg(c.muted_bg))
                    .tooltip(move |window, cx| {
                        irori_ui::tooltip::plain(
                            if pinned {
                                "Unpin from showcase"
                            } else {
                                "Pin to showcase"
                            },
                            window,
                            cx,
                        )
                    })
                    .child(
                        Icon::new(IconName::Star)
                            .xsmall()
                            .text_color(if pinned {
                                c.warn_fg
                            } else {
                                c.muted.opacity(0.55)
                            }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_pin(pin_key.clone(), cx);
                    })),
            )
            .into_any_element()
    }

    fn render_showcases(&self, icon_px: u32, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.recent_resolved.is_empty() && self.rarest_list.is_empty() {
            return None;
        }
        let recent_panel = (!self.recent_resolved.is_empty()).then(|| {
            let items: Vec<AnyElement> = self
                .recent_resolved
                .iter()
                .enumerate()
                .map(|(ix, entry)| {
                    self.render_unlock_tile(
                        format!("ach-hub-recent-{ix}").into(),
                        entry,
                        icon_px,
                        false,
                        cx,
                    )
                })
                .collect();
            panel(cx)
                .flex_grow(6.)
                .flex_basis(rems(28.))
                .min_w(rems(22.))
                .gap_3()
                .child(SectionTitle::new("Recent Unlocks"))
                .child(div().grid().grid_cols(2).gap_2().children(items))
        });

        let rarest_panel = (!self.rarest_list.is_empty()).then(|| {
            let items: Vec<AnyElement> = self
                .rarest_list
                .iter()
                .enumerate()
                .map(|(ix, entry)| {
                    self.render_unlock_tile(
                        format!("ach-hub-rare-{ix}").into(),
                        entry,
                        icon_px,
                        true,
                        cx,
                    )
                })
                .collect();
            panel(cx)
                .flex_grow(4.)
                .flex_basis(rems(20.))
                .min_w(rems(18.))
                .gap_3()
                .child(SectionTitle::new("Rarest Achievements"))
                .child(v_flex().w_full().gap_2().children(items))
        });

        Some(
            h_flex()
                .w_full()
                .flex_wrap()
                .items_stretch()
                .gap_3()
                .children(recent_panel)
                .children(rarest_panel)
                .into_any_element(),
        )
    }

    fn render_pagination_bar(
        &self,
        id_prefix: &'static str,
        page: usize,
        total_items: usize,
        per_page: usize,
        is_timeline: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let total_pages = (total_items + per_page - 1) / per_page;
        if total_pages <= 1 {
            return None;
        }
        let start = page * per_page + 1;
        let end = ((page + 1) * per_page).min(total_items);
        let c = UiColors::of(cx);
        let (primary, fg, mono) = {
            let th = cx.theme();
            (th.primary, th.foreground, th.mono_font_family.clone())
        };
        let hover_bg = hover_wash(cx);

        // Compute compact window of page numbers (up to 7 buttons)
        let mut pages_to_show: Vec<Option<usize>> = Vec::new();
        for p in 0..total_pages {
            let keep = p == 0
                || p + 1 == total_pages
                || (p as isize - page as isize).abs() <= 1;
            if keep {
                pages_to_show.push(Some(p));
            } else if pages_to_show.last().is_some_and(Option::is_some) {
                pages_to_show.push(None);
            }
        }

        Some(
            h_flex()
                .w_full()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .pt_2()
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_xs()
                        .text_color(c.muted)
                        .child(format!("Showing {start}–{end} of {total_items}")),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new(SharedString::from(format!("{id_prefix}-prev")))
                                .xsmall()
                                .ghost()
                                .icon(IconName::ChevronLeft)
                                .label("Prev")
                                .disabled(page == 0)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if is_timeline {
                                        this.timeline_page = this.timeline_page.saturating_sub(1);
                                    } else {
                                        this.dir_page = this.dir_page.saturating_sub(1);
                                    }
                                    this.scroll_to_top();
                                    cx.notify();
                                })),
                        )
                        .children(pages_to_show.into_iter().enumerate().map(|(ix, opt_p)| {
                            let Some(p) = opt_p else {
                                return div()
                                    .px_1p5()
                                    .text_xs()
                                    .text_color(c.muted)
                                    .child("…")
                                    .into_any_element();
                            };
                            let active = p == page;
                            div()
                                .id(SharedString::from(format!("{id_prefix}-p-{ix}-{p}")))
                                .keyboard_focusable(cx)
                                .cursor_pointer()
                                .min_w(rems(1.75))
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .text_center()
                                .font_family(mono.clone())
                                .text_xs()
                                .when(active, |d| {
                                    d.bg(primary.opacity(0.22))
                                        .text_color(fg)
                                        .font_bold()
                                })
                                .when(!active, |d| {
                                    d.text_color(c.muted).hover(move |s| s.bg(hover_bg))
                                })
                                .child((p + 1).to_string())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if is_timeline {
                                        this.timeline_page = p;
                                    } else {
                                        this.dir_page = p;
                                    }
                                    this.scroll_to_top();
                                    cx.notify();
                                }))
                                .into_any_element()
                        }))
                        .child(
                            Button::new(SharedString::from(format!("{id_prefix}-next")))
                                .xsmall()
                                .ghost()
                                .label("Next")
                                .icon(IconName::ChevronRight)
                                .disabled(page + 1 >= total_pages)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if is_timeline {
                                        if this.timeline_page + 1 < total_pages {
                                            this.timeline_page += 1;
                                        }
                                    } else if this.dir_page + 1 < total_pages {
                                        this.dir_page += 1;
                                    }
                                    this.scroll_to_top();
                                    cx.notify();
                                })),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn render_game_card(
        &self,
        row_ix: usize,
        icon_px: u32,
        show_remaining_badge: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row = &self.all_rows[row_ix];
        let (mono, primary, fg, bg_color, radius) = {
            let th = cx.theme();
            (
                th.mono_font_family.clone(),
                th.primary,
                th.foreground,
                th.background,
                th.radius,
            )
        };
        let c = UiColors::of(cx);
        let id = row.id.clone();
        let id_peek = row.id.clone();
        let row_key = row.key.clone();
        let expanded = self.expanded_peek.as_deref() == Some(row.key.as_str());
        let rem = row.total.saturating_sub(row.unlocked);
        let almost = !row.perfect && row.percent >= 75.0;
        let bar_color = if row.perfect {
            c.success
        } else if almost {
            c.warning
        } else {
            primary
        };
        let status_pill = if show_remaining_badge && rem > 0 {
            Some(Pill::tonal(format!("{rem} left to 100%").into(), PillTone::Warning).mono())
        } else if row.mastered {
            Some(Pill::tonal("Mastered".into(), PillTone::Warning))
        } else if row.perfect {
            Some(Pill::tonal("100% Perfect".into(), PillTone::Success))
        } else if row.beaten {
            Some(Pill::tonal("Beaten".into(), PillTone::Info))
        } else if almost {
            Some(Pill::tonal("Almost There".into(), PillTone::Warning))
        } else {
            None
        };

        // Mini unlocked achievement icons WITH hover tooltips!
        let mini_icons: Vec<AnyElement> = row
            .recent_unlocks
            .iter()
            .enumerate()
            .map(|(m_ix, u)| {
                let when = irori_core::util::parse_rfc3339(&u.at)
                    .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0))
                    .map(|d| text::short_date(d.with_timezone(&Local).date_naive()).to_string())
                    .unwrap_or_default();
                let mut tip_parts = vec![u.name.clone()];
                if u.rarity > 0.0 {
                    tip_parts.push(format!("{:.1}% rare", u.rarity));
                }
                if !when.is_empty() {
                    tip_parts.push(when);
                }
                let tip: SharedString = tip_parts.join(" · ").into();
                let icon_el = self.achievement_icon(&u.icon, icon_px, 1.55, None, cx);
                div()
                    .id(SharedString::from(format!("ach-mini-{row_ix}-{m_ix}")))
                    .tooltip(move |window, cx| irori_ui::tooltip::plain(tip.clone(), window, cx))
                    .child(icon_el)
                    .into_any_element()
            })
            .collect();

        let rich_art_bg = (self.card_style == CardStyle::RichArt).then(|| {
            row.game
                .art_wide
                .as_deref()
                .or(row.game.art_background.as_deref())
                .and_then(|url| art_img(url, 480, true, cx))
        }).flatten();

        let peek_panel = expanded.then(|| {
            let mut lines: Vec<AnyElement> = Vec::new();
            if let Some(rare) = &row.rarest {
                lines.push(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_2()
                        .child(caption("Rarest:", cx).text_color(c.warn_fg))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .font_semibold()
                                .truncate()
                                .child(rare.name.clone()),
                        )
                        .when(rare.rarity > 0.0, |d| {
                            d.child(
                                Pill::tonal(format!("{:.1}%", rare.rarity).into(), PillTone::Warning)
                                    .mono(),
                            )
                        })
                        .into_any_element(),
                );
            }
            for u in row.recent_unlocks.iter().take(3) {
                lines.push(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_2()
                        .child(Icon::new(IconName::Check).xsmall().text_color(c.success))
                        .child(div().flex_1().min_w_0().text_xs().truncate().child(u.name.clone()))
                        .into_any_element(),
                );
            }
            v_flex()
                .w_full()
                .pt_2()
                .mt_1()
                .border_t_1()
                .border_color(irori_ui::surface::hairline_color(cx))
                .gap_1p5()
                .children(lines)
                .child(
                    h_flex().w_full().justify_end().pt_1().child(
                        Button::new(SharedString::from(format!("ach-peek-open-{row_ix}")))
                            .xsmall()
                            .primary()
                            .label("Open Achievements →")
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                nav::open_game_achievements(id_peek.clone(), cx);
                            }),
                    ),
                )
        });

        let hover_bg = hover_wash(cx);
        let border_col = if row.perfect {
            c.warning.opacity(0.45)
        } else {
            irori_ui::surface::hairline_color(cx)
        };

        div()
            .id(SharedString::from(format!("ach-game-card-{row_ix}")))
            .relative()
            .overflow_hidden()
            .rounded(radius)
            .border_1()
            .border_color(border_col)
            .bg(bg_color.opacity(0.55))
            .keyboard_focusable(cx)
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .on_click(move |_, _, cx| nav::open_game_achievements(id.clone(), cx))
            .when_some(rich_art_bg, |d, img_el| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .opacity(0.18)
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
                            90.,
                            linear_color_stop(bg_color.opacity(0.88), 0.0),
                            linear_color_stop(bg_color.opacity(0.68), 1.0),
                        )),
                )
            })
            .child(
                v_flex()
                    .relative()
                    .w_full()
                    .p_3()
                    .gap_2()
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .gap_3()
                            .items_center()
                            .child(
                                GameCover::new(row.game.clone())
                                    .shape(CoverShape::Portrait)
                                    .width(rems(3.5))
                                    .radius(px(6.)),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_1p5()
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .min_w_0()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .text_sm()
                                                    .font_bold()
                                                    .truncate()
                                                    .child(row.game.title.clone()),
                                            )
                                            .children(status_pill),
                                    )
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .child(StoreBadge::new(&row.runner))
                                                    .child(
                                                        div()
                                                            .font_family(mono.clone())
                                                            .text_xs()
                                                            .text_color(c.muted)
                                                            .child(format!(
                                                                "{} / {}",
                                                                row.unlocked, row.total
                                                            )),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .font_family(mono)
                                                    .text_xs()
                                                    .font_bold()
                                                    .text_color(if row.perfect {
                                                        c.success
                                                    } else {
                                                        fg
                                                    })
                                                    .child(format!("{:.0}%", row.percent)),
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
                                                    .w(relative(
                                                        (row.percent / 100.0).clamp(0.0, 1.0),
                                                    ))
                                                    .rounded_full()
                                                    .bg(bar_color),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .pt_0p5()
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1()
                                                    .children(mini_icons),
                                            )
                                            .child(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "ach-peek-btn-{row_ix}"
                                                    )))
                                                    .px_1p5()
                                                    .py_0p5()
                                                    .rounded_md()
                                                    .text_xs()
                                                    .text_color(c.muted)
                                                    .cursor_pointer()
                                                    .hover(move |s| s.bg(c.muted_bg).text_color(fg))
                                                    .child(if expanded { "Hide ▲" } else { "Peek ▼" })
                                                    .on_click(cx.listener(
                                                        move |this, _, _, cx| {
                                                            cx.stop_propagation();
                                                            if this.expanded_peek.as_deref()
                                                                == Some(row_key.as_str())
                                                            {
                                                                this.expanded_peek = None;
                                                            } else {
                                                                this.expanded_peek =
                                                                    Some(row_key.clone());
                                                            }
                                                            cx.notify();
                                                        },
                                                    )),
                                            ),
                                    ),
                            ),
                    )
                    .children(peek_panel),
            )
            .into_any_element()
    }

    fn render_games_directory(&self, icon_px: u32, cx: &mut Context<Self>) -> AnyElement {
        let c = UiColors::of(cx);
        let (primary, fg, mono) = {
            let th = cx.theme();
            (th.primary, th.foreground, th.mono_font_family.clone())
        };
        let hairline = irori_ui::surface::hairline_color(cx);
        let hover_bg = hover_wash(cx);

        // Store / Source filter chips
        let store_chips = (self.available_runners.len() > 1).then(|| {
            h_flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child({
                    let active = self.store_filter.is_none();
                    div()
                        .id("ach-store-all")
                        .keyboard_focusable(cx)
                        .cursor_pointer()
                        .px_2()
                        .py_0p5()
                        .rounded_md()
                        .text_xs()
                        .font_semibold()
                        .when(active, |d| d.bg(primary.opacity(0.18)).text_color(fg))
                        .when(!active, |d| {
                            d.text_color(c.muted).hover(move |s| s.bg(hover_bg))
                        })
                        .child("All Sources")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.store_filter.is_some() {
                                this.store_filter = None;
                                this.dir_page = 0;
                                this.recompute_filtered(cx);
                                cx.notify();
                            }
                        }))
                })
                .children(self.available_runners.iter().enumerate().map(|(ix, r)| {
                    let active = self.store_filter.as_ref() == Some(r);
                    let r_click = r.clone();
                    div()
                        .id(SharedString::from(format!("ach-store-{ix}")))
                        .keyboard_focusable(cx)
                        .cursor_pointer()
                        .px_2()
                        .py_0p5()
                        .rounded_md()
                        .text_xs()
                        .font_semibold()
                        .when(active, |d| d.bg(primary.opacity(0.18)).text_color(fg))
                        .when(!active, |d| {
                            d.text_color(c.muted).hover(move |s| s.bg(hover_bg))
                        })
                        .child(runner_label(r))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.store_filter.as_ref() != Some(&r_click) {
                                this.store_filter = Some(r_click.clone());
                                this.dir_page = 0;
                                this.recompute_filtered(cx);
                                cx.notify();
                            }
                        }))
                }))
        });

        let filter_pills = h_flex().flex_wrap().items_center().gap_1p5().children(
            HubFilter::ALL.into_iter().map(|f| {
                let count = self.filter_counts[f.idx()];
                let active = self.filter == f;
                let bg = if active {
                    primary.opacity(0.18)
                } else {
                    c.muted_bg.opacity(0.6)
                };
                let border = if active {
                    primary.opacity(0.45)
                } else {
                    hairline
                };
                h_flex()
                    .id(f.id())
                    .keyboard_focusable(cx)
                    .cursor_pointer()
                    .px_2p5()
                    .py_1()
                    .gap_1p5()
                    .rounded_full()
                    .bg(bg)
                    .border_1()
                    .border_color(border)
                    .text_xs()
                    .font_semibold()
                    .when(active, |d| d.text_color(fg))
                    .when(!active, |d| {
                        d.text_color(c.muted).hover(move |s| s.bg(hover_bg))
                    })
                    .child(f.label())
                    .child(
                        div()
                            .font_family(mono.clone())
                            .text_color(c.muted)
                            .child(count.to_string()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.filter != f {
                            this.filter = f;
                            this.dir_page = 0;
                            this.recompute_filtered(cx);
                            cx.notify();
                        }
                    }))
            }),
        );

        let sort_and_style = h_flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .children(HubSort::ALL.into_iter().map(|s| {
                let active = self.sort == s;
                div()
                    .id(s.id())
                    .keyboard_focusable(cx)
                    .cursor_pointer()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .text_xs()
                    .font_medium()
                    .when(active, |d| {
                        d.bg(primary.opacity(0.16))
                            .text_color(fg)
                            .font_semibold()
                    })
                    .when(!active, |d| {
                        d.text_color(c.muted).hover(move |s| s.bg(hover_bg))
                    })
                    .child(s.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.sort != s {
                            this.sort = s;
                            this.dir_page = 0;
                            this.recompute_filtered(cx);
                            cx.notify();
                        }
                    }))
            }))
            .child(
                div()
                    .id("ach-card-style-toggle")
                    .ml_2()
                    .keyboard_focusable(cx)
                    .cursor_pointer()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(hairline)
                    .text_xs()
                    .font_semibold()
                    .text_color(fg)
                    .hover(move |s| s.bg(hover_bg))
                    .child(match self.card_style {
                        CardStyle::Compact => "Rich Art",
                        CardStyle::RichArt => "Compact",
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.card_style = match this.card_style {
                            CardStyle::Compact => CardStyle::RichArt,
                            CardStyle::RichArt => CardStyle::Compact,
                        };
                        cx.notify();
                    })),
            );

        let start = self.dir_page * GAMES_PER_PAGE;
        let page_slice = self
            .filtered_indices
            .get(start..(start + GAMES_PER_PAGE).min(self.filtered_indices.len()))
            .unwrap_or(&[]);
        let cards: Vec<AnyElement> = page_slice
            .iter()
            .map(|&row_ix| self.render_game_card(row_ix, icon_px, false, cx))
            .collect();

        let top_pager = self.render_pagination_bar(
            "ach-dir-top",
            self.dir_page,
            self.filtered_indices.len(),
            GAMES_PER_PAGE,
            false,
            cx,
        );
        let bottom_pager = self.render_pagination_bar(
            "ach-dir-bot",
            self.dir_page,
            self.filtered_indices.len(),
            GAMES_PER_PAGE,
            false,
            cx,
        );

        panel(cx)
            .gap_3()
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(SectionTitle::new(format!(
                        "Games with Achievements ({})",
                        self.filtered_indices.len()
                    )))
                    .child(sort_and_style),
            )
            .child(filter_pills)
            .children(store_chips)
            .children(top_pager)
            .child(if cards.is_empty() {
                inline_empty_state(
                    IconName::Trophy,
                    "No games match this filter.".into(),
                    None,
                    cx,
                )
                .into_any_element()
            } else {
                div()
                    .grid()
                    .grid_cols(2)
                    .gap_3()
                    .children(cards)
                    .into_any_element()
            })
            .children(bottom_pager)
            .into_any_element()
    }

    pub(super) fn render_timeline_tab(&self, icon_px: u32, cx: &mut Context<Self>) -> AnyElement {
        let total = self.filtered_timeline_indices.len();
        if total == 0 {
            return panel(cx)
                .child(inline_empty_state(
                    IconName::Clock,
                    "No unlocked achievements match your search.".into(),
                    None,
                    cx,
                ))
                .into_any_element();
        }
        let start = self.timeline_page * TIMELINE_PER_PAGE;
        let slice = self
            .filtered_timeline_indices
            .get(start..(start + TIMELINE_PER_PAGE).min(total))
            .unwrap_or(&[]);

        // Group current page's unlocks by month_label in chronological order
        let mut groups: Vec<(String, Vec<&ResolvedUnlock>)> = Vec::new();
        for &idx in slice {
            let entry = &self.all_timeline[idx];
            if groups
                .last()
                .is_some_and(|(m, _)| m == &entry.month_label)
            {
                if let Some((_, list)) = groups.last_mut() {
                    list.push(entry);
                }
            } else {
                groups.push((entry.month_label.clone(), vec![entry]));
            }
        }

        let top_pager = self.render_pagination_bar(
            "ach-tl-top",
            self.timeline_page,
            total,
            TIMELINE_PER_PAGE,
            true,
            cx,
        );
        let bottom_pager = self.render_pagination_bar(
            "ach-tl-bot",
            self.timeline_page,
            total,
            TIMELINE_PER_PAGE,
            true,
            cx,
        );

        let group_els: Vec<AnyElement> = groups
            .into_iter()
            .enumerate()
            .map(|(g_ix, (month, entries))| {
                let count = entries.len();
                let tiles: Vec<AnyElement> = entries
                    .into_iter()
                    .enumerate()
                    .map(|(t_ix, entry)| {
                        self.render_unlock_tile(
                            format!("ach-tl-{g_ix}-{t_ix}").into(),
                            entry,
                            icon_px,
                            entry.unlock.rarity > 0.0 && entry.unlock.rarity < 10.0,
                            cx,
                        )
                    })
                    .collect();
                panel(cx)
                    .gap_3()
                    .child(
                        SectionTitle::new(month).trailing(
                            Pill::tonal(format!("{count} unlocks").into(), PillTone::Neutral).mono(),
                        ),
                    )
                    .child(div().grid().grid_cols(2).gap_2().children(tiles))
                    .into_any_element()
            })
            .collect();

        v_flex()
            .w_full()
            .gap_3()
            .children(top_pager)
            .children(group_els)
            .children(bottom_pager)
            .into_any_element()
    }

    pub(super) fn render_hunters_tab(&self, icon_px: u32, cx: &mut Context<Self>) -> AnyElement {
        if self.hunters_indices.is_empty() {
            return panel(cx)
                .child(inline_empty_state(
                    IconName::Flag,
                    "No games are close to 100% right now — once a game reaches 70%+ or has 5 or fewer achievements left, it appears here."
                        .into(),
                    None,
                    cx,
                ))
                .into_any_element();
        }
        let cards: Vec<AnyElement> = self
            .hunters_indices
            .iter()
            .map(|&row_ix| self.render_game_card(row_ix, icon_px, true, cx))
            .collect();

        panel(cx)
            .gap_3()
            .child(
                SectionTitle::new("Hunter's Queue · Next to 100%").trailing(
                    Pill::tonal(
                        format!("{} games in reach", cards.len()).into(),
                        PillTone::Warning,
                    )
                    .mono(),
                ),
            )
            .child(div().grid().grid_cols(2).gap_3().children(cards))
            .into_any_element()
    }
}
