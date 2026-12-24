//! What the view draws: on a desk the quickchats beside the open quickchat or the composer; under
//! a finger one at a time, the list with the composer under it, or the open quickchat. Each pane
//! is an identified scope (`quickchats`, `quickchat-open`), so an id in one never meets the other's.
use std::ops::Range;

use quickchat_ask::Asking;
use quickchat_contract::QuickchatRow;
use view::design::{Nav, Page};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::{Naming, Nobody, Quickchats, Rename, Shown, words};

impl Render for Quickchats {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let touch = window.touch();
        let ladder = &design::ladder(touch);
        let body = match (touch, self.opened) {
            (false, _) => {
                let list = (self.list(ladder, &theme, cx))
                    .w(design::widths::SIDE)
                    .flex_none()
                    .border_r_1()
                    .border_color(theme.border);
                let right = match self.opened {
                    Some(_) => self.opened_pane(ladder, &theme, cx).into_any_element(),
                    None => div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .p(design::space::BLOCK)
                        .child(self.composer(ladder, &theme, cx))
                        .into_any_element(),
                };
                div()
                    .size_full()
                    .min_h(px(0.))
                    .flex()
                    .child(list)
                    .child(div().flex_1().min_w_0().h_full().child(right))
                    .into_any_element()
            }
            (true, Some(_)) => self.opened_page(ladder, &theme, cx).into_any_element(),
            (true, None) => design::page("quickchats", words::LIST, Nav::Child, ladder, &theme)
                .child(self.rows(ladder, &theme, cx))
                .child(
                    div()
                        .flex_none()
                        .p(design::space::MD)
                        .border_t_1()
                        .border_color(theme.border)
                        .child(self.composer(ladder, &theme, cx)),
                )
                .into_any_element(),
        };
        let leaves = touch && self.visits.pops(1) && self.opened.is_some();
        let back = cx.listener(|view: &mut Quickchats, _: &BackEvent, _, cx| view.leave(cx));
        div()
            .id("quickchat-view")
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(design::text::BODY)
            .when(leaves, |root| root.on_back(back))
            .child(body)
    }
}

enum Listing {
    Nobody(Nobody),
    Reading,
    Refused(String),
    Empty,
    Rows(usize),
}

impl Quickchats {
    fn listing(&self) -> Listing {
        let Some(listed) = &self.listed else {
            return self.nobody().map_or(Listing::Reading, Listing::Nobody);
        };
        if let Some(refused) = listed.failed() {
            return Listing::Refused(design::sentence(refused));
        }
        match (listed.is_loading(), listed.count()) {
            (true, _) => Listing::Reading,
            (false, 0) => Listing::Empty,
            (false, count) => Listing::Rows(count),
        }
    }

    fn list(
        &self,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let open_none =
            cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.open(None, cx));
        let new = design::button("quickchat-new", words::NEW, ladder, theme, open_none)
            .small()
            .selected(self.opened.is_none());
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .gap(design::space::SM)
            .px(design::space::MD)
            .py(design::space::SM)
            .child(div().font_weight(FontWeight::MEDIUM).child(words::LIST))
            .child(new);
        div()
            .id("quickchats")
            .h_full()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .bg(theme.surface)
            .child(head)
            .child(self.rows(ladder, theme, cx))
    }

    fn rows(&self, ladder: &design::Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let rows = match self.listing() {
            Listing::Nobody(nobody) => {
                let [title, hint, _] = words::nobody(&nobody);
                design::empty_state("nobody", "message-circle", title, hint, ladder, theme)
                    .into_any_element()
            }
            Listing::Reading => div()
                .p(design::space::MD)
                .child(design::waiting("quickchat-reading", words::READING, theme))
                .into_any_element(),
            Listing::Refused(why) => {
                let retry = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| {
                    if let Some(listed) = view.listed.as_mut() {
                        listed.reread(cx);
                    }
                });
                design::refused("quickchat-list", why, ladder, theme, retry).into_any_element()
            }
            Listing::Empty => design::empty_state(
                "no-quickchats",
                "message-circle",
                words::NONE_YET,
                words::NONE_YET_HINT,
                ladder,
                theme,
            )
            .into_any_element(),
            Listing::Rows(count) => {
                let (ladder, theme) = (*ladder, *theme);
                let rows =
                    cx.processor(move |view: &mut Quickchats, range: Range<usize>, _, cx| {
                        let shown = view.shown_rows(range);
                        let opened = view.opened;
                        (shown.into_iter())
                            .map(|row| match row {
                                Some(row) => {
                                    let open = opened == Some(row.id);
                                    quickchat_row(&row, open, &ladder, &theme, cx)
                                        .into_any_element()
                                }
                                None => div()
                                    .px(design::space::MD)
                                    .child(design::spinner_after(
                                        design::quiet(words::READING, &theme).id("reading"),
                                        words::READING,
                                        &theme,
                                    ))
                                    .into_any_element(),
                            })
                            .collect::<Vec<_>>()
                    });
                view::uniform_list("quickchat-list", count, rows)
                    .flex_1()
                    .into_any_element()
            }
        };
        div().flex_1().min_h(px(0.)).flex().flex_col().child(rows)
    }

    fn shown_rows(&self, range: Range<usize>) -> Vec<Option<QuickchatRow>> {
        let Some(listed) = &self.listed else {
            return Vec::new();
        };
        listed.show(range.clone());
        range
            .map(|index| listed.rows().get(index).cloned())
            .collect()
    }

    fn composer(&self, ladder: &design::Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let sending = self.asking().sending();
        let in_doubt = matches!(self.asking(), Asking::InDoubt { .. });
        let chosen = self.chosen();
        let named = chosen.map(|agent| self.agent_named(agent));
        let label = named.as_deref().map_or(words::DRAFT.to_owned(), words::ask);
        let input = Input::new("quickchat-draft", &self.draft, label.clone())
            .placeholder(label)
            .flex_1()
            .h(design::size::CONTROL)
            .px(design::space::SM)
            .border_1()
            .border_color(theme.border_strong)
            .disabled(sending)
            .on_submit(cx.listener(|view: &mut Quickchats, _: &(), _, cx| view.send(cx)));
        let send = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.send(cx));
        let send = design::button("quickchat-send", words::SEND, ladder, theme, send)
            .kind(design::Kind::Primary)
            .enabled(chosen.is_some() | in_doubt)
            .busy(sending);
        let chip = self.agents.ready().is_some().then(|| {
            let toggle = cx
                .listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.toggle_choosing(cx));
            let said = named.clone().unwrap_or_else(|| words::CHOOSE.to_owned());
            design::button("quickchat-agent", said, ladder, theme, toggle)
                .small()
                .selected(self.choosing)
        });
        let field = div()
            .w_full()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .children(chip)
            .child(input)
            .child(send);
        let choices = self.choosing.then(|| self.choices(ladder, theme, cx));
        let said = self.composer_line(named.as_deref());
        let line = said.map(|(said, alarm)| {
            let line = div()
                .id("quickchat-composer-said")
                .text_size(design::text::SECONDARY)
                .text_color(if alarm { theme.danger } else { theme.muted });
            match alarm {
                true => line
                    .role(Role::Alert)
                    .aria_live(view::accesskit::Live::Assertive)
                    .child(said),
                false => line.child(said),
            }
        });
        div()
            .w_full()
            .max_w(design::widths::DETAIL)
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .child(field)
            .children(choices)
            .children(line)
    }

    fn composer_line(&self, named: Option<&str>) -> Option<(String, bool)> {
        let asked = match self.asking() {
            Asking::InDoubt { .. } => Some((words::IN_DOUBT.to_owned(), true)),
            Asking::Refused(why) => Some((why.clone(), true)),
            Asking::Idle | Asking::Sending { .. } => None,
        };
        let nobody = self.nobody().map(|nobody| {
            let [_, _, asks] = words::nobody(&nobody);
            (asks, false)
        });
        let agents = match (self.agents.ready(), self.agents.failed()) {
            (Some(agents), _) if agents.is_empty() => Some((words::NO_AGENTS.to_owned(), false)),
            (Some(_), _) => named.map(|name| (words::opens_with(name), false)),
            (None, Some(refused)) => Some((design::sentence(refused), true)),
            (None, None) => None,
        };
        asked.or(nobody).or(agents)
    }

    fn choices(&self, ladder: &design::Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let chosen = self.chosen();
        let answering = self.askable().to_vec();
        let list = div()
            .id("quickchat-agents")
            .role(Role::Group)
            .aria_label(words::CHOOSING)
            .flex()
            .flex_wrap()
            .gap(design::space::XS);
        if answering.is_empty() {
            return div().child(list.child(design::quiet(words::NO_AGENTS, theme)));
        }
        let buttons: Vec<_> = (answering.into_iter())
            .map(|agent| {
                let number = agent.agent;
                let pick = cx.listener(move |view: &mut Quickchats, _: &ClickEvent, _, cx| {
                    view.choose(number, cx)
                });
                design::button(
                    format!("quickchat-agent-{number}"),
                    agent.name,
                    ladder,
                    theme,
                    pick,
                )
                .small()
                .selected(chosen == Some(number))
            })
            .collect();
        div().child(list.children(buttons))
    }

    fn opened_pane(
        &self,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let pane = match self.shown().cloned() {
            Some(shown) => self.quickchat_pane(shown, ladder, theme, cx),
            None => self.unshown_pane(ladder, theme, cx),
        };
        pane.id("quickchat-open")
    }

    fn opened_page(&self, ladder: &design::Ladder, theme: &Theme, cx: &mut Context<Self>) -> Page {
        let back = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.leave(cx));
        let nav = Nav::back(1, back);
        let Some(shown) = self.shown().cloned() else {
            return design::page("quickchat-open", words::ONE, nav, ladder, theme)
                .child(self.unshown_pane(ladder, theme, cx));
        };
        let start =
            cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.start_renaming(cx));
        let rename = design::icon_button(
            "quickchat-title",
            design::icon("pencil", ladder.icon_row),
            words::RENAME,
            ladder,
            theme,
            start,
        );
        let naming = self.rename.as_ref().map(|rename| {
            div()
                .flex_none()
                .p(design::space::MD)
                .border_b_1()
                .border_color(theme.border)
                .child(name_field(rename, ladder, theme, cx))
        });
        let agent = self.agent(shown.agent);
        design::page(
            "quickchat-open",
            shown.title().to_owned(),
            nav,
            ladder,
            theme,
        )
        .caption(agent)
        .trailing(rename)
        .children(naming)
        .children(self.refused_line(theme))
        .children(self.talk())
    }

    fn refused_line(&self, theme: &Theme) -> Option<Stateful<Div>> {
        let name_refused = match self.rename.as_ref().map(|rename| &rename.stands) {
            Some(Naming::Refused(why)) => Some(why),
            Some(Naming::Typed | Naming::Sent(_)) | None => None,
        };
        name_refused.or(self.told.as_ref()).cloned().map(|why| {
            div()
                .id("quickchat-refused")
                .px(design::space::MD)
                .py(design::space::XS)
                .text_size(design::text::SECONDARY)
                .text_color(theme.danger)
                .role(Role::Alert)
                .aria_live(view::accesskit::Live::Assertive)
                .child(why)
        })
    }

    fn talk(&self) -> Option<impl IntoElement + use<>> {
        self.talk_link().map(|link| {
            view::embed("quickchat-talk", link)
                .body()
                .given(conversations_contract::frame::encode(
                    &conversations_contract::frame::Given {
                        story: true,
                        ..Default::default()
                    },
                ))
                .flex_1()
                .min_h_0()
                .w_full()
        })
    }

    fn unshown_pane(&self, ladder: &design::Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let body = match &*self.quickchat {
            Loadable::Failed(refusal) => {
                let retry =
                    cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.reread(cx));
                design::refused("quickchat", design::sentence(refusal), ladder, theme, retry)
                    .into_any_element()
            }
            Loadable::Ready(None) | Loadable::Reloading(None, _) => design::empty_state(
                "no-such-quickchat",
                "message-circle",
                words::GONE,
                words::GONE_HINT,
                ladder,
                theme,
            )
            .into_any_element(),
            _ => design::waiting("quickchat-reading", words::READING, theme).into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h(px(0.)).child(body))
    }

    fn quickchat_pane(
        &self,
        shown: Shown,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let agent = self.agent(shown.agent);
        let title = match &self.rename {
            Some(rename) => name_field(rename, ladder, theme, cx).into_any_element(),
            None => {
                let start = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| {
                    view.start_renaming(cx)
                });
                div()
                    .id("quickchat-title")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .role(Role::Button)
                    .aria_label(words::RENAME)
                    .focusable()
                    .cursor_pointer()
                    .on_click(start)
                    .child(shown.title().to_owned())
                    .into_any_element()
            }
        };
        let head = div()
            .flex_none()
            .px(design::space::MD)
            .py(design::space::SM)
            .flex()
            .items_center()
            .gap(design::space::SM)
            .border_b_1()
            .border_color(theme.border)
            .child(title)
            .child(
                div()
                    .id("quickchat-agent-name")
                    .flex_none()
                    .text_size(design::text::SECONDARY)
                    .text_color(theme.muted)
                    .child(agent),
            );
        div()
            .size_full()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .child(head)
            .children(self.refused_line(theme))
            .children(self.talk())
    }
}

fn name_field(
    rename: &Rename,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Quickchats>,
) -> Div {
    let input = Input::new("quickchat-name", &rename.name, words::RENAME)
        .flex_1()
        .h(design::size::CONTROL)
        .px(design::space::SM)
        .border_1()
        .border_color(theme.border_strong)
        .disabled(rename.is_sent())
        .on_submit(cx.listener(|view: &mut Quickchats, _: &(), _, cx| view.send_name(cx)));
    let cancel = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.stop_renaming(cx));
    div()
        .flex_1()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .child(input)
        .child(design::icon_button(
            "quickchat-rename-cancel",
            design::icon("x", ladder.icon_row),
            words::CANCEL,
            ladder,
            theme,
            cancel,
        ))
}

fn quickchat_row(
    row: &QuickchatRow,
    open: bool,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Quickchats>,
) -> Stateful<Div> {
    let quickchat = row.id;
    let click = cx.listener(move |view: &mut Quickchats, _: &ClickEvent, _, cx| {
        view.open(Some(quickchat), cx)
    });
    let title = row.shown_title().to_owned();
    let drawn = design::row(format!("quickchat-row-{quickchat}"), ladder, theme)
        .role(Role::Button)
        .aria_label(title.clone())
        .focusable()
        .cursor_pointer()
        .on_click(click)
        .child(design::row_words(design::row_title(title, ladder, theme)));
    match open {
        true => drawn.bg(theme.accent_soft),
        false => drawn,
    }
}
