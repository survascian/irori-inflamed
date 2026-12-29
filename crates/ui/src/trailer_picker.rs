//! Desktop modal to choose or override the Big Picture preview trailer for a
//! game: browse Steam/IGDB/YouTube trailer candidates, search YouTube with a
//! custom query, or paste any YouTube URL / video ID / direct HTTPS video URL.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window,
    div, px,
};
use gpui_kit::component::WindowExt as _;
use irori_core::GameId;
use irori_services::custom_trailers::{
    CustomTrailer, TrailerCandidate, load_custom_trailer, parse_manual_input, save_custom_trailer,
};

use crate::{backend, models, run};

/// Open the desktop "Choose preview trailer…" modal for `id`.
pub fn open_trailer_picker_dialog(id: GameId, window: &mut Window, cx: &mut App) {
    let title = models(cx)
        .library
        .read(cx)
        .snapshot
        .get(&id)
        .map(|g| g.title.clone())
        .unwrap_or_else(|| id.app_name.to_string());
    let view = cx.new(|cx| TrailerPickerView::new(id, title, window, cx));
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title("Choose Big Picture Preview Trailer")
            .w(px(660.))
            .child(view.clone())
    });
}

struct TrailerPickerView {
    id: GameId,
    game_title: String,
    current: Option<CustomTrailer>,
    manual_input: Entity<InputState>,
    search_input: Entity<InputState>,
    candidates: Vec<TrailerCandidate>,
    loading: bool,
    status: Option<(bool, SharedString)>,
    _load_task: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

impl TrailerPickerView {
    fn new(id: GameId, game_title: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let current = load_custom_trailer(&id.key());
        let initial_manual = current
            .as_ref()
            .and_then(|c| {
                c.youtube_id
                    .as_ref()
                    .map(|vid| format!("https://www.youtube.com/watch?v={vid}"))
                    .or_else(|| c.direct_url.clone())
            })
            .unwrap_or_default();
        let manual_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx)
                .placeholder("Paste YouTube link, video ID, or https:// video URL…");
            if !initial_manual.is_empty() {
                s.set_value(initial_manual, window, cx);
            }
            s
        });
        let default_query = format!("{game_title} official trailer");
        let search_input = cx.new(|cx| {
            let mut s =
                InputState::new(window, cx).placeholder("Search YouTube for trailers…");
            s.set_value(default_query, window, cx);
            s
        });
        let sub_manual = cx.subscribe_in(
            &manual_input,
            window,
            |this, _, ev: &InputEvent, _w, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.save_manual(cx);
                }
            },
        );
        let sub_search = cx.subscribe_in(
            &search_input,
            window,
            |this, _, ev: &InputEvent, _w, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.fetch_candidates(cx);
                }
            },
        );
        let mut view = Self {
            id,
            game_title,
            current,
            manual_input,
            search_input,
            candidates: Vec::new(),
            loading: true,
            status: None,
            _load_task: None,
            _subs: vec![sub_manual, sub_search],
        };
        view.fetch_candidates(cx);
        view
    }

    fn fetch_candidates(&mut self, cx: &mut Context<Self>) {
        self.loading = true;
        self.status = None;
        let query = self.search_input.read(cx).value().trim().to_string();
        let b = backend(cx);
        let id = self.id.clone();
        let req = run(cx, async move {
            let q = (!query.is_empty()).then_some(query);
            Ok(b.trailer_candidates(&id, q.as_deref()).await)
        });
        self._load_task = Some(cx.spawn(async move |this, cx| {
            let found = req.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                this.candidates = found;
                this.loading = false;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn apply_selection(&mut self, choice: Option<CustomTrailer>, cx: &mut Context<Self>) {
        let key = self.id.key();
        match save_custom_trailer(&key, choice.clone()) {
            Ok(()) => {
                self.current = choice.clone();
                let msg = match choice {
                    Some(c) => format!("Saved: {} ({})", c.label, c.source),
                    None => "Reset to Automatic (Steam / IGDB / YouTube).".into(),
                };
                self.status = Some((true, msg.into()));
            }
            Err(e) => {
                self.status = Some((false, format!("Failed to save: {e:#}").into()));
            }
        }
        cx.notify();
    }

    fn save_manual(&mut self, cx: &mut Context<Self>) {
        let raw = self.manual_input.read(cx).value().to_string();
        let Some(parsed) = parse_manual_input(&raw) else {
            self.status = Some((
                false,
                "Paste a valid YouTube link, 11-char video ID, or https:// URL.".into(),
            ));
            cx.notify();
            return;
        };
        self.apply_selection(Some(parsed), cx);
    }

    fn is_selected(&self, c: &TrailerCandidate) -> bool {
        let Some(cur) = &self.current else {
            return false;
        };
        if c.youtube_id.is_some() && cur.youtube_id == c.youtube_id {
            return true;
        }
        c.direct_url.is_some() && cur.direct_url == c.direct_url
    }
}

impl Render for TrailerPickerView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let border = theme.border;
        let muted_fg = theme.muted_foreground;
        let card_bg = theme.secondary.opacity(0.45);
        let active_border = theme.primary;
        let active_bg = theme.primary.opacity(0.12);

        let current_summary: SharedString = match &self.current {
            Some(c) => format!("{} ({})", c.label, c.source).into(),
            None => "Automatic (Steam / IGDB / YouTube)".into(),
        };

        let header = h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .gap_3()
            .p_3()
            .rounded_md()
            .bg(card_bg)
            .border_1()
            .border_color(border)
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .gap_0p5()
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .truncate()
                            .child(self.game_title.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted_fg)
                            .truncate()
                            .child(format!("Active: {current_summary}")),
                    ),
            )
            .when(self.current.is_some(), |d| {
                d.child(
                    Button::new("trailer-picker-reset")
                        .ghost()
                        .small()
                        .icon(IconName::RotateCcw)
                        .label("Reset to Auto")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.apply_selection(None, cx);
                        })),
                )
            });

        let manual_row = v_flex()
            .w_full()
            .gap_1p5()
            .child(
                div()
                    .text_xs()
                    .font_semibold()
                    .text_color(muted_fg)
                    .child("PASTE YOUTUBE LINK OR DIRECT VIDEO URL"),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().min_w_0().child(Input::new(&self.manual_input)))
                    .child(
                        Button::new("trailer-picker-save-manual")
                            .primary()
                            .small()
                            .label("Save URL")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_manual(cx);
                            })),
                    ),
            );

        let search_row = v_flex()
            .w_full()
            .gap_1p5()
            .child(
                div()
                    .text_xs()
                    .font_semibold()
                    .text_color(muted_fg)
                    .child("PICK FROM STEAM, IGDB & YOUTUBE TRAILERS"),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().min_w_0().child(Input::new(&self.search_input)))
                    .child(
                        Button::new("trailer-picker-search")
                            .small()
                            .icon(IconName::Search)
                            .label("Search")
                            .loading(self.loading)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.fetch_candidates(cx);
                            })),
                    ),
            );

        let list_body = if self.loading {
            div()
                .w_full()
                .py_6()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(muted_fg)
                .child("Searching Steam, IGDB, and YouTube for trailers…")
                .into_any_element()
        } else if self.candidates.is_empty() {
            div()
                .w_full()
                .py_6()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(muted_fg)
                .child("No trailers found — try another search query or paste a YouTube link above.")
                .into_any_element()
        } else {
            let rows: Vec<_> = self
                .candidates
                .iter()
                .enumerate()
                .map(|(ix, cand)| {
                    let selected = self.is_selected(cand);
                    let watch_url = cand.watch_url.clone();
                    let cand_pick = cand.clone();
                    let tag = match cand.source.as_str() {
                        "Steam" => Tag::info(),
                        "IGDB" => Tag::primary(),
                        _ => Tag::danger(),
                    };
                    h_flex()
                        .id(("trailer-cand", ix))
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(if selected { active_bg } else { card_bg })
                        .border_1()
                        .border_color(if selected { active_border } else { border })
                        .child(
                            v_flex()
                                .min_w_0()
                                .flex_1()
                                .gap_1()
                                .child(
                                    h_flex()
                                        .w_full()
                                        .items_center()
                                        .gap_2()
                                        .child(tag.xsmall().child(cand.source.clone()))
                                        .child(
                                            div()
                                                .min_w_0()
                                                .flex_1()
                                                .text_sm()
                                                .font_medium()
                                                .truncate()
                                                .child(cand.label.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(muted_fg)
                                        .truncate()
                                        .child(cand.detail.clone()),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .gap_1p5()
                                .items_center()
                                .child(
                                    Button::new(("trailer-watch", ix))
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::ExternalLink)
                                        .tooltip("Watch in browser")
                                        .on_click(move |_, _, cx| {
                                            cx.open_url(&watch_url);
                                        }),
                                )
                                .child(if selected {
                                    Button::new(("trailer-use", ix))
                                        .primary()
                                        .xsmall()
                                        .icon(IconName::Check)
                                        .label("Active")
                                        .into_any_element()
                                } else {
                                    Button::new(("trailer-use", ix))
                                        .small()
                                        .label("Use")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.apply_selection(
                                                Some(cand_pick.clone().into_custom()),
                                                cx,
                                            );
                                        }))
                                        .into_any_element()
                                }),
                        )
                })
                .collect();
            v_flex()
                .id("trailer-picker-list")
                .w_full()
                .max_h(px(320.))
                .overflow_y_scroll()
                .gap_2()
                .pr_1()
                .children(rows)
                .into_any_element()
        };

        let status_banner = self.status.as_ref().map(|(ok, msg)| {
            let color = if *ok { theme.success } else { theme.danger };
            h_flex()
                .w_full()
                .gap_2()
                .items_center()
                .px_3()
                .py_2()
                .rounded_md()
                .bg(color.opacity(0.14))
                .border_1()
                .border_color(color.opacity(0.45))
                .child(
                    Icon::new(if *ok {
                        IconName::CircleCheck
                    } else {
                        IconName::CircleAlert
                    })
                    .small()
                    .text_color(color),
                )
                .child(div().text_xs().text_color(color).child(msg.clone()))
        });

        v_flex()
            .w_full()
            .gap_3()
            .p_1()
            .child(header)
            .children(status_banner)
            .child(manual_row)
            .child(search_row)
            .child(list_body)
    }
}
