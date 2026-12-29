//! Render methods for [`PlaytimeDialog`]: Total adjustment tab and dated/monthly manual log tab.

use chrono::{Datelike as _, Local, NaiveDate, Weekday};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    Disableable as _, Sizable as _, Size, StyledExt as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, ElementId, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, px, relative, rems,
};
use irori_services_backups::ManualSessionDate;
use irori_ui::components::{CapsuleBtn, CapsuleTab, CapsuleTabs, Pill, modal_footer};
use irori_ui::i18n::{t, t_args};
use irori_ui::style::max_h_scroll;
use irori_ui::surface::{hairline_color, surface_box};
use irori_ui::theme::UiColors;

use super::parse::{
    ManualPrecision, format_entry_date, format_playtime, parse_manual_date, short_month,
};
use super::{DialogTab, PlaytimeDialog};

fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    match (
        NaiveDate::from_ymd_opt(year, month, 1),
        NaiveDate::from_ymd_opt(ny, nm, 1),
    ) {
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

impl PlaytimeDialog {
    fn render_total_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = UiColors::of(cx);
        let counted = format_playtime(self.counted);
        let field = |input: &Entity<InputState>, unit: &'static str| {
            surface_box(cx)
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .p_3()
                .gap_1p5()
                .child(
                    div()
                        .text_xs()
                        .font_semibold()
                        .text_color(colors.muted)
                        .child(t(unit)),
                )
                .child(Input::new(input).small())
        };
        v_flex()
            .gap_3p5()
            .child(
                h_flex()
                    .w_full()
                    .gap_3()
                    .child(field(&self.hours, "library.playtime_edit.hours"))
                    .child(field(&self.minutes, "library.playtime_edit.minutes")),
            )
            .when(self.invalid_total, |c| {
                c.child(
                    div()
                        .text_xs()
                        .text_color(colors.danger)
                        .child(t("library.playtime_edit.invalid")),
                )
            })
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        Pill::neutral(t_args(
                            "library.playtime_edit.counted",
                            &[("time", &counted)],
                        ))
                        .icon(IconName::Clock),
                    )
                    .when(self.edited, |row| {
                        row.child(CapsuleBtn {
                            icon: Some(IconName::RotateCcw),
                            size: Size::XSmall,
                            disabled: self.saving,
                            on_click: Some(Box::new(cx.listener(|this, _, window, cx| {
                                this.write_total(None, window, cx)
                            }))),
                            ..CapsuleBtn::ghost("playtime-reset", t("library.playtime_edit.reset"))
                        })
                    }),
            )
            .child(
                div()
                    .pt_2()
                    .border_t_1()
                    .border_color(colors.hairline)
                    .child(modal_footer(
                        None,
                        vec![
                            CapsuleBtn {
                                disabled: self.saving,
                                on_click: Some(Box::new(|_, window, cx| window.close_dialog(cx))),
                                ..CapsuleBtn::outline("playtime-cancel", t("library.common.cancel"))
                            }
                            .into_any_element(),
                            CapsuleBtn {
                                icon: Some(IconName::Check),
                                loading: self.saving,
                                on_click: Some(Box::new(
                                    cx.listener(|this, _, window, cx| this.save_total(window, cx)),
                                )),
                                ..CapsuleBtn::primary(
                                    "playtime-save",
                                    t("library.playtime_edit.save"),
                                )
                            }
                            .into_any_element(),
                        ],
                        cx,
                    )),
            )
            .into_any_element()
    }

    fn render_visual_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = UiColors::of(cx);
        let border = hairline_color(cx);
        let today = Local::now().date_naive();
        let raw_text = self.date_input.read(cx).value().to_string();
        let parsed = parse_manual_date(self.precision, &raw_text);
        let year = self.cal_year;
        let month = self.cal_month;

        match self.precision {
            ManualPrecision::Day => {
                let selected_day = match parsed {
                    Some(ManualSessionDate::Day(d)) => Some(d),
                    _ => None,
                };
                let total_days = days_in_month(year, month);
                let first_offset = NaiveDate::from_ymd_opt(year, month, 1)
                    .map(|d| monday_offset(d.weekday()))
                    .unwrap_or(0);
                let (prev_y, prev_m) = if month == 1 {
                    (year - 1, 12)
                } else {
                    (year, month - 1)
                };
                let prev_days = days_in_month(prev_y, prev_m);
                let (next_y, next_m) = if month == 12 {
                    (year + 1, 1)
                } else {
                    (year, month + 1)
                };

                let header = h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                Button::new("pt-cal-prev-yr")
                                    .ghost()
                                    .xsmall()
                                    .label("«")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.step_cal_year(-1, cx);
                                    })),
                            )
                            .child(
                                Button::new("pt-cal-prev-mo")
                                    .ghost()
                                    .xsmall()
                                    .label("←")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.step_cal_month(-1, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(colors.fg)
                            .child(format!("{} {year}", short_month(month))),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                Button::new("pt-cal-next-mo")
                                    .ghost()
                                    .xsmall()
                                    .label("→")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.step_cal_month(1, cx);
                                    })),
                            )
                            .child(
                                Button::new("pt-cal-next-yr")
                                    .ghost()
                                    .xsmall()
                                    .label("»")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.step_cal_year(1, cx);
                                    })),
                            ),
                    );

                let weekdays = h_flex().gap_1().children(
                    ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
                        .into_iter()
                        .map(|w| {
                            div()
                                .flex_1()
                                .text_center()
                                .text_xs()
                                .text_color(colors.muted)
                                .child(w)
                        }),
                );

                let mut grid = v_flex().gap_1();
                for r in 0..6u32 {
                    let mut row = h_flex().gap_1();
                    for c in 0..7u32 {
                        let cell = r * 7 + c;
                        let (cy, cm, d, in_mo) = if cell < first_offset {
                            (prev_y, prev_m, prev_days - (first_offset - 1 - cell), false)
                        } else if cell >= first_offset + total_days {
                            (next_y, next_m, cell - (first_offset + total_days) + 1, false)
                        } else {
                            (year, month, cell - first_offset + 1, true)
                        };
                        let date_opt = NaiveDate::from_ymd_opt(cy, cm, d);
                        let is_sel = date_opt.is_some() && date_opt == selected_day;
                        let is_today = date_opt == Some(today);
                        row = row.child(
                            div()
                                .id(SharedString::from(format!("pt-cal-day-{r}-{c}")))
                                .flex_1()
                                .h(px(24.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(5.0))
                                .border_1()
                                .border_color(if is_sel {
                                    colors.primary
                                } else if is_today {
                                    colors.fg.opacity(0.45)
                                } else {
                                    border.opacity(if in_mo { 0.4 } else { 0.12 })
                                })
                                .bg(if is_sel {
                                    colors.primary.opacity(0.28)
                                } else {
                                    colors.bg.opacity(0.0)
                                })
                                .text_xs()
                                .font_semibold()
                                .text_color(if is_sel || is_today {
                                    colors.fg
                                } else if in_mo {
                                    colors.fg.opacity(0.85)
                                } else {
                                    colors.muted.opacity(0.45)
                                })
                                .cursor_pointer()
                                .hover(|s| s.border_color(colors.primary))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if let Some(day) = date_opt {
                                        this.pick_calendar_day(day, window, cx);
                                    }
                                }))
                                .child(d.to_string()),
                        );
                    }
                    grid = grid.child(row);
                }

                v_flex()
                    .gap_1p5()
                    .p_2()
                    .rounded(rems(0.5))
                    .border_1()
                    .border_color(border)
                    .child(header)
                    .child(weekdays)
                    .child(grid)
                    .into_any_element()
            }
            ManualPrecision::Month | ManualPrecision::MonthRange => {
                let is_range = self.precision == ManualPrecision::MonthRange;
                let selected_single = match parsed {
                    Some(ManualSessionDate::Month { year: y, month: m }) => Some((y, m)),
                    _ => None,
                };
                let (rs, re) = (self.range_start, self.range_end);

                let header = h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        Button::new("pt-mo-prev-yr")
                            .ghost()
                            .xsmall()
                            .label("←")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.step_cal_year(-1, cx);
                            })),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .font_bold()
                                    .text_color(colors.fg)
                                    .child(year.to_string()),
                            )
                            .when(is_range, |el| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(colors.primary)
                                        .child(if self.picking_range_end {
                                            "Pick end month"
                                        } else {
                                            "Pick start month"
                                        }),
                                )
                            }),
                    )
                    .child(
                        Button::new("pt-mo-next-yr")
                            .ghost()
                            .xsmall()
                            .label("→")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.step_cal_year(1, cx);
                            })),
                    );

                let mut grid = v_flex().gap_1();
                for r in 0..3u32 {
                    let mut row = h_flex().gap_1();
                    for c in 0..4u32 {
                        let m = r * 4 + c + 1;
                        let ym = (year, m);
                        let is_endpoint = if is_range {
                            ym == rs || ym == re
                        } else {
                            selected_single == Some(ym)
                        };
                        let in_span = is_range && ym > rs && ym < re;
                        row = row.child(
                            div()
                                .id(SharedString::from(format!("pt-mo-cell-{m}")))
                                .flex_1()
                                .h(px(26.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(5.0))
                                .border_1()
                                .border_color(if is_endpoint {
                                    colors.primary
                                } else if in_span {
                                    colors.primary.opacity(0.45)
                                } else {
                                    border
                                })
                                .bg(if is_endpoint {
                                    colors.primary.opacity(0.28)
                                } else if in_span {
                                    colors.primary.opacity(0.14)
                                } else {
                                    colors.bg.opacity(0.0)
                                })
                                .text_xs()
                                .font_semibold()
                                .text_color(if is_endpoint || in_span {
                                    colors.fg
                                } else {
                                    colors.muted
                                })
                                .cursor_pointer()
                                .hover(|s| s.border_color(colors.primary))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.pick_calendar_month(year, m, window, cx);
                                }))
                                .child(short_month(m)),
                        );
                    }
                    grid = grid.child(row);
                }

                v_flex()
                    .gap_1p5()
                    .p_2()
                    .rounded(rems(0.5))
                    .border_1()
                    .border_color(border)
                    .child(header)
                    .child(grid)
                    .into_any_element()
            }
        }
    }

    fn render_sessions_form(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = UiColors::of(cx);
        let selected_idx = match self.precision {
            ManualPrecision::Day => 0,
            ManualPrecision::Month => 1,
            ManualPrecision::MonthRange => 2,
        };
        let precision_tabs = CapsuleTabs::new("playtime-precision")
            .selected_index(selected_idx)
            .child(
                CapsuleTab::new(t("library.playtime_edit.precision_day"))
                    .icon(IconName::Calendar)
                    .debug_selector("playtime-precision-day"),
            )
            .child(
                CapsuleTab::new(t("library.playtime_edit.precision_month"))
                    .icon(IconName::CalendarDays)
                    .debug_selector("playtime-precision-month"),
            )
            .child(
                CapsuleTab::new("Month range")
                    .icon(IconName::CalendarDays)
                    .debug_selector("playtime-precision-range"),
            )
            .on_click(cx.listener(|this, &ix, window, cx| {
                let target = match ix {
                    0 => ManualPrecision::Day,
                    1 => ManualPrecision::Month,
                    _ => ManualPrecision::MonthRange,
                };
                this.set_precision(target, window, cx);
            }));

        let date_label: SharedString = match self.precision {
            ManualPrecision::Day => t("library.playtime_edit.date"),
            ManualPrecision::Month => t("library.playtime_edit.month"),
            ManualPrecision::MonthRange => "Month span".into(),
        };
        let err_key = match self.precision {
            ManualPrecision::Day => "library.playtime_edit.invalid_day",
            ManualPrecision::Month | ManualPrecision::MonthRange => {
                "library.playtime_edit.invalid_month"
            }
        };
        let is_editing = self.editing_id.is_some();

        surface_box(cx)
            .flex()
            .flex_col()
            .p_3()
            .gap_3()
            .child(precision_tabs)
            .child(self.render_visual_picker(cx))
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_end()
                    .child(
                        v_flex()
                            .flex_grow(2.0)
                            .flex_basis(relative(0.0))
                            .min_w(rems(8.5))
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(colors.muted)
                                    .child(date_label),
                            )
                            .child(Input::new(&self.date_input).small()),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(rems(4.5))
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(colors.muted)
                                    .child(t("library.playtime_edit.hours")),
                            )
                            .child(Input::new(&self.log_hours).small()),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(rems(4.5))
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(colors.muted)
                                    .child(t("library.playtime_edit.minutes")),
                            )
                            .child(Input::new(&self.log_minutes).small()),
                    ),
            )
            .when(self.invalid_log, |col| {
                col.child(div().text_xs().text_color(colors.danger).child(t(err_key)))
            })
            .child(
                h_flex()
                    .w_full()
                    .justify_end()
                    .gap_2()
                    .when(is_editing, |row| {
                        row.child(CapsuleBtn {
                            size: Size::Small,
                            disabled: self.saving,
                            on_click: Some(Box::new(
                                cx.listener(|this, _, window, cx| this.cancel_editing(window, cx)),
                            )),
                            ..CapsuleBtn::ghost(
                                "playtime-manual-cancel-edit",
                                t("library.common.cancel"),
                            )
                        })
                    })
                    .child(CapsuleBtn {
                        icon: Some(if is_editing {
                            IconName::Check
                        } else {
                            IconName::Plus
                        }),
                        size: Size::Small,
                        loading: self.saving,
                        on_click: Some(Box::new(
                            cx.listener(|this, _, window, cx| this.save_manual_entry(window, cx)),
                        )),
                        ..CapsuleBtn::primary(
                            "playtime-manual-submit",
                            t(if is_editing {
                                "library.playtime_edit.update"
                            } else {
                                "library.playtime_edit.add"
                            }),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_sessions_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = UiColors::of(cx);
        let border = hairline_color(cx);
        if self.loading_entries {
            return h_flex()
                .w_full()
                .justify_center()
                .py_4()
                .child(Spinner::new())
                .into_any_element();
        }
        if self.entries.is_empty() {
            return div()
                .w_full()
                .py_3()
                .text_xs()
                .text_color(colors.muted)
                .child(t("library.playtime_edit.sessions_empty"))
                .into_any_element();
        }
        let rows = self.entries.iter().enumerate().map(|(ix, entry)| {
            let entry_for_edit = entry.clone();
            let delete_id = entry.id.clone();
            let active_edit = self.editing_id.as_deref() == Some(entry.id.as_str());
            let badge_label: SharedString = match entry.date {
                ManualSessionDate::Day(_) => t("library.playtime_edit.badge_day"),
                ManualSessionDate::Month { .. } => t("library.playtime_edit.badge_month"),
                ManualSessionDate::MonthRange { .. } => "Span".into(),
            };
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap_2()
                .px_3()
                .py_2()
                .rounded(rems(0.625))
                .border_1()
                .border_color(if active_edit { colors.primary } else { border })
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .font_medium()
                                .truncate()
                                .child(format_entry_date(entry.date)),
                        )
                        .child(Pill::neutral(badge_label)),
                )
                .child(
                    h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .child(format_playtime(entry.seconds)),
                        )
                        .child(
                            Button::new(ElementId::Name(
                                format!("playtime-manual-edit-{ix}").into(),
                            ))
                            .ghost()
                            .xsmall()
                            .rounded_full()
                            .icon(IconName::Pencil)
                            .tooltip(t("library.playtime_edit.edit"))
                            .disabled(self.saving)
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.start_editing(&entry_for_edit, window, cx)
                                },
                            )),
                        )
                        .child(
                            Button::new(ElementId::Name(
                                format!("playtime-manual-delete-{ix}").into(),
                            ))
                            .ghost()
                            .xsmall()
                            .rounded_full()
                            .icon(IconName::Trash)
                            .tooltip(t("library.playtime_edit.remove"))
                            .disabled(self.saving)
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.remove_manual_entry(delete_id.clone(), window, cx)
                                },
                            )),
                        ),
                )
        });
        max_h_scroll(
            "playtime-manual-list",
            rems(13.0),
            v_flex().w_full().gap_1p5().children(rows),
        )
        .into_any_element()
    }

    fn render_sessions_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = UiColors::of(cx);
        v_flex()
            .gap_3()
            .child(self.render_sessions_form(cx))
            .child(self.render_sessions_list(cx))
            .child(
                div()
                    .pt_2()
                    .border_t_1()
                    .border_color(colors.hairline)
                    .child(modal_footer(
                        None,
                        vec![
                            CapsuleBtn {
                                disabled: self.saving,
                                on_click: Some(Box::new(|_, window, cx| window.close_dialog(cx))),
                                ..CapsuleBtn::outline(
                                    "playtime-close",
                                    t("library.playtime_edit.close"),
                                )
                            }
                            .into_any_element(),
                        ],
                        cx,
                    )),
            )
            .into_any_element()
    }
}

impl Render for PlaytimeDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count_badge = (!self.entries.is_empty()).then(|| self.entries.len().to_string());
        let tabs = CapsuleTabs::new("playtime-dialog-tabs")
            .selected_index(usize::from(self.tab == DialogTab::Sessions))
            .child(
                CapsuleTab::new(t("library.playtime_edit.tab_total"))
                    .icon(IconName::Clock)
                    .debug_selector("playtime-tab-total"),
            )
            .child(
                CapsuleTab::new(t("library.playtime_edit.tab_sessions"))
                    .icon(IconName::CalendarDays)
                    .opt_badge(count_badge.map(Into::into))
                    .debug_selector("playtime-tab-sessions"),
            )
            .on_click(cx.listener(|this, &ix, window, cx| {
                this.set_tab(
                    if ix == 0 {
                        DialogTab::Total
                    } else {
                        DialogTab::Sessions
                    },
                    window,
                    cx,
                );
            }));

        v_flex()
            .w_full()
            .gap_3p5()
            .child(tabs)
            .child(match self.tab {
                DialogTab::Total => self.render_total_tab(cx),
                DialogTab::Sessions => self.render_sessions_tab(cx),
            })
    }
}
