//! What the view draws: on a desk the quickchats beside the open quickchat or the composer; under
//! a finger, or where a narrow pane or large letters leave no room for both, one at a time: the list
//! over the composer, or the open quickchat. Each pane's ids are its own (`quickchats`,
//! `quickchat-open`). What a link's card shows instead is `card`'s.
use std::ops::Range;

use quickchat_ask::Asking;
use quickchat_contract::QuickchatRow;
use view::design::{Nav, Page};
use view::nobody::Nobody;
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful, relative};

use crate::offered::Listed;
use crate::{Naming, Quickchats, Rename, Shown, words};

pub(crate) const AGENT: &str = "quickchat-agent";
pub(crate) const DRAFT: &str = "quickchat-draft";
const FINDER: &str = "quickchat-agent-named";
pub(crate) const NAME: &str = "quickchat-name";
pub(crate) const TITLE: &str = "quickchat-title";

const ONE_AT_A_TIME: f32 = 560.;

pub(crate) fn choice(agent: u64) -> String {
    format!("quickchat-agent-{agent}")
}

impl Render for Quickchats {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let touch = window.touch();
        let ladder = &window.ladder();
        if let Some(card) = self.in_its_card(ladder, &theme, cx) {
            return card;
        }
        let has_no_room = cx.measure(|size| size.width < px(ONE_AT_A_TIME));
        let one_at_a_time = touch | has_no_room;
        let body = match (one_at_a_time, self.opened) {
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
                        .children((!self.reads_only()).then(|| self.composer(ladder, &theme, cx)))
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
            (true, None) => {
                let compose = (!self.reads_only()).then(|| {
                    div()
                        .id("quickchat-compose")
                        .flex_none()
                        .max_h(relative(0.7))
                        .overflow_y_scroll()
                        .p(design::space::BLOCK)
                        .border_t_1()
                        .border_color(theme.border)
                        .child(self.composer(ladder, &theme, cx))
                });
                design::page("quickchats", say!(quickchats), Nav::Child, ladder, &theme)
                    .child(self.rows(ladder, &theme, cx))
                    .children(compose)
                    .into_any_element()
            }
        };
        let leaves = touch && self.visits.pops(1) && self.opened.is_some();
        let back = cx.listener(|view: &mut Quickchats, _: &BackEvent, _, cx| view.leave(cx));
        div()
            .id("quickchat-view")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(design::text::BODY)
            .when(leaves, |root| root.on_back(back))
            .child(body)
            .child(self.results.told(cx))
            .into_any_element()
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
        let new = design::button(
            "quickchat-new",
            say!(new_quickchat),
            ladder,
            theme,
            open_none,
        )
        .small()
        .enabled(self.nobody().is_none())
        .selected(self.opened.is_none());
        let new = (!self.reads_only()).then_some(new);
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .gap(design::space::SM)
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(say!(quickchats)),
            )
            .children(new);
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
            Listing::Nobody(nobody) => nobody
                .screen(
                    "quickchat",
                    "message-circle",
                    say!(your_quickchats),
                    ladder,
                    theme,
                    cx,
                )
                .into_any_element(),
            Listing::Reading => {
                let rows = design::coming("quickchat-reading", say!(reading), ladder, theme);
                let rows = rows.names(design::Lead::Nothing, design::placeholder::PAGE);
                rows.build().into_any_element()
            }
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
                say!(no_quickchats_yet),
                say!(write_to_agent_to_start),
                ladder,
                theme,
            )
            .into_any_element(),
            Listing::Rows(count) => {
                let (ladder, theme) = (*ladder, *theme);
                let list = design::composite("quickchat-rows", Role::ListBox, say!(quickchats))
                    .active(self.walked_to(), count)
                    .track_scroll(&self.scroll)
                    .on_move(cx.processor(|view: &mut Quickchats, index: usize, _, cx| {
                        view.walk_to(index, cx)
                    }))
                    .on_press(cx.listener(
                        |view: &mut Quickchats, press: &design::Press, _, cx| {
                            view.open_listed(press.index, cx)
                        },
                    ));
                let goes_on = self.listed.as_ref().is_some_and(view::Paged::goes_on);
                let items = list.items().goes_on(goes_on);
                let rows = cx.processor(move |view: &mut Quickchats, range: Range<usize>, _, _| {
                    let shown = view.shown_rows(range.clone());
                    (range.zip(shown))
                        .map(|(index, row)| match row {
                            Some(row) => {
                                let stands = Stands {
                                    index,
                                    is_open: view.opened == Some(row.id),
                                    is_walked: view.walked == Some(row.id),
                                };
                                quickchat_row(&row, stands, &items, &ladder, &theme)
                                    .when_some(view.link_to(row.id), |row, address| {
                                        row.resource(address)
                                    })
                                    .into_any_element()
                            }
                            None => {
                                let id = "reading";
                                let row = design::coming(id, say!(reading), &ladder, &theme);
                                let row = row.names(design::Lead::Nothing, 1);
                                row.build().into_any_element()
                            }
                        })
                        .collect::<Vec<_>>()
                });
                let rows = view::uniform_list("quickchat-list", count, rows)
                    .track_scroll(&self.scroll)
                    .flex_1()
                    .min_h(px(0.));
                design::focus_shown(list.build(), &theme, |style| style)
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_col()
                    .child(rows)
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
        let label = named.as_deref().map_or(say!(ask).to_owned(), words::ask);
        let input = design::field_box(Input::new(DRAFT, &self.draft, label.clone()), ladder, theme)
            .placeholder(label)
            .flex_1()
            .disabled(sending)
            .on_submit(cx.listener(|view: &mut Quickchats, _: &(), _, cx| view.send(cx)));
        let send = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.send(cx));
        let takes_a_press = chosen.is_some() | in_doubt;
        let has_something = in_doubt | !self.draft.is_blank();
        let arrow = design::icon(design::SENDS, ladder.icon);
        let send = design::icon_button("quickchat-send", arrow, say!(send), ladder, theme, send)
            .filled(design::Woken::sends(takes_a_press & has_something))
            .enabled(takes_a_press)
            .busy(sending)
            .told_on_hover()
            .size(ladder.control);
        let has_none = self.offered.is_nobody();
        let has_choice = self.offered.is_a_choice();
        let chip = has_choice.then(|| {
            let toggle = cx.listener(|view: &mut Quickchats, _: &ClickEvent, window, cx| {
                view.toggle_choosing(window, cx)
            });
            let said = named
                .clone()
                .unwrap_or_else(|| say!(choose_agent).to_owned());
            let name = named
                .as_deref()
                .map_or(say!(choose_agent).to_owned(), words::chooses);
            design::button(AGENT, said, ladder, theme, toggle)
                .named(name)
                .selected(self.choosing)
        });
        let choices = (self.choosing & has_choice).then(|| self.choices(ladder, theme, cx));
        let agents = has_none.then(|| {
            let open =
                cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.show_agents(cx));
            design::button(
                "quickchat-agents-open",
                say!(open_agents),
                ladder,
                theme,
                open,
            )
            .small()
            .leads_to(self.agents_link())
        });
        let gives_the_words_a_line_of_their_own = ladder.touch | ladder.narrow;
        let has_room_beside_send = gives_the_words_a_line_of_their_own & chip.is_none();
        let said = self.composer_line(named.as_deref());
        let said =
            said.filter(|(_, alarm)| *alarm | has_none | has_room_beside_send | !ladder.narrow);
        let line = said.map(|(said, alarm)| {
            let line = div()
                .id("quickchat-composer-said")
                .text_size(design::text::SECONDARY)
                .text_color(if alarm { theme.danger } else { theme.muted });
            match alarm {
                true => design::alerted(line).child(said),
                false => line.child(said),
            }
        });
        let (beside_send, line) = match has_room_beside_send {
            true => (line, None),
            false => (None, line),
        };
        let field = div().w_full().flex().gap(design::space::SM);
        let field = match gives_the_words_a_line_of_their_own {
            true => field
                .flex_wrap()
                .items_center()
                .child(input.min_w_full())
                .children(chip)
                .child(div().flex_1().min_w_0().children(beside_send))
                .child(send),
            false => field.children(chip).child(input).child(send),
        };
        div()
            .w_full()
            .max_w(design::widths::DETAIL)
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .child(field)
            .children(choices)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(design::space::SM)
                    .children(line)
                    .children(agents),
            )
    }

    fn composer_line(&self, named: Option<&str>) -> Option<(String, bool)> {
        let asked = match self.asking() {
            Asking::InDoubt { .. } => Some((say!(sent_but_no_answer_came).to_owned(), true)),
            Asking::Refused(why) => Some((why.clone(), true)),
            Asking::Idle | Asking::Sending { .. } => None,
        };
        let nobody = (self.nobody()).map(|nobody| (nobody.before(say!(ask_agent)), false));
        let agents = match self.offered.failed() {
            Some(refused) => Some((design::sentence(refused), true)),
            None if self.offered.is_nobody() => {
                Some((say!(no_agent_answers_you_here).to_owned(), false))
            }
            None => named.map(|name| (words::opens_with(name), false)),
        };
        asked.or(nobody).or(agents)
    }

    fn choices(&self, ladder: &design::Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let chosen = self.chosen();
        let puts_away = cx.listener(|view: &mut Quickchats, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                view.put_choices_away(window, cx);
            }
        });
        let list = div()
            .id("quickchat-agents")
            .role(Role::Group)
            .aria_label(say!(agent_new_quickchats_open_with))
            .consumes_keys(["escape"])
            .on_key_down(puts_away)
            .flex()
            .flex_wrap()
            .gap(design::space::XS);
        let finder = self.offered.goes_on().then(|| {
            let field = Input::new(FINDER, &self.offered.finder, say!(find_agent));
            let field = design::field_box(field, ladder, theme).placeholder(say!(find_agent));
            div().w_full().child(field)
        });
        let list = list.children(finder);
        let says = |list: Stateful<Div>, words: String| {
            div().child(list.child(design::quiet(words, theme)))
        };
        let answering = match self.offered.listed() {
            Listed::Reading => {
                let reading = design::reading("quickchat-agents-read", say!(reading), theme);
                return div().child(list.child(reading));
            }
            Listed::Refused(refused) => return says(list, design::sentence(refused)),
            Listed::Agents(agents) => agents,
        };
        if answering.is_empty() {
            return says(list, say!(no_agent_by_that_name).to_owned());
        }
        let buttons: Vec<_> = (answering.into_iter())
            .map(|agent| {
                let number = agent.agent;
                let pick = cx.listener(move |view: &mut Quickchats, _: &ClickEvent, window, cx| {
                    view.choose(number, window, cx)
                });
                design::button(choice(number), agent.name.clone(), ladder, theme, pick)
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
        let list = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.step_under(cx));
        let nav = match self.visits.landed_on(1) {
            true => Nav::landed(1, back, say!(quickchats), list),
            false => Nav::back(1, back),
        };
        let Some(shown) = self.shown().cloned() else {
            return design::page("quickchat-open", say!(quickchat), nav, ladder, theme)
                .child(self.unshown_pane(ladder, theme, cx));
        };
        let start = cx.listener(|view: &mut Quickchats, _: &ClickEvent, window, cx| {
            view.start_renaming(window, cx)
        });
        let rename = design::icon_button(
            TITLE,
            design::icon("pencil", ladder.icon_row),
            say!(rename_this_quickchat),
            ladder,
            theme,
            start,
        );
        let naming = self.rename.as_ref().map(|rename| {
            div()
                .flex_none()
                .p(design::space::BLOCK)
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
        .children(self.refused_line(ladder, theme, cx))
        .children(self.talk())
    }

    fn refused_line(
        &self,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let name_refused = match self.rename.as_ref().map(|rename| &rename.stands) {
            Some(Naming::Refused(why)) => Some(why),
            Some(Naming::Typed | Naming::Sent(_)) | None => None,
        };
        let stays = name_refused.is_none() && self.holds_what_they_wrote;
        let why = name_refused.or(self.told.as_ref())?.clone();
        let words = why.clone();
        let why = design::alerted(div().id("quickchat-refused-words")).child(why);
        let line = div()
            .px(design::space::BLOCK)
            .py(design::space::XS)
            .text_size(design::text::SECONDARY)
            .text_color(theme.danger);
        let id = "quickchat-refused";
        if stays {
            let dismiss = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| {
                view.dismiss_refused(cx);
            });
            return Some(design::stays_line(id, why, line, ladder, theme, dismiss));
        }
        let dismiss = cx.listener(|view: &mut Quickchats, _: &(), _, cx| {
            view.dismiss_refused(cx);
        });
        Some(design::goes_line(
            id, words, why, line, ladder, theme, dismiss,
        ))
    }

    pub(crate) fn talk(&self) -> Option<view::Embed> {
        let given = conversations_contract::frame::Given {
            story: true,
            compose: self.goes_on,
            inline: self.in_a_card,
            in_a_card: self.in_a_card,
            writes_to: (self.shown()).map(|shown| self.answers(shown.agent).unwrap_or_default()),
            ..Default::default()
        };
        self.talk_link().map(|link| {
            let talk = view::embed("quickchat-talk", link)
                .body()
                .given(conversations_contract::frame::encode(&given))
                .w_full();
            match self.in_a_card {
                true => talk.fits(),
                false => talk.flex_1().min_h_0(),
            }
        })
    }

    fn unshown_pane(&self, ladder: &design::Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let body = self.unshown(ladder, theme, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h(px(0.)).child(body))
    }

    pub(crate) fn unshown(
        &self,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match &*self.quickchat {
            Loadable::Failed(refusal) => {
                let retry =
                    cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.reread(cx));
                design::refused("quickchat", design::sentence(refusal), ladder, theme, retry)
                    .into_any_element()
            }
            Loadable::Ready(None) | Loadable::Reloading(None, _) => design::empty_state(
                "no-such-quickchat",
                "message-circle",
                say!(no_such_quickchat),
                say!(this_network_holds_no_quickchat),
                ladder,
                theme,
            )
            .into_any_element(),
            _ => {
                let said = design::coming("quickchat-reading", say!(reading), ladder, theme);
                let said = match self.in_a_card {
                    true => said
                        .inset()
                        .rows(design::Lead::Face, design::placeholder::ROWS),
                    false => said.rows(design::Lead::Face, design::placeholder::PAGE),
                };
                said.build().into_any_element()
            }
        }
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
                let start = cx.listener(|view: &mut Quickchats, _: &ClickEvent, window, cx| {
                    view.start_renaming(window, cx)
                });
                let title = design::one_line(div(), ladder)
                    .min_w_0()
                    .child(shown.title().to_owned());
                let pencil = design::icon("pencil", ladder.icon_row)
                    .flex_none()
                    .text_color(theme.muted);
                design::focus_shown(div().id(TITLE), theme, |style| style)
                    .map(design::beside)
                    .py(design::space::XXS)
                    .my(Rems(0.) - design::space::XXS)
                    .flex()
                    .items_center()
                    .gap(design::space::SM)
                    .font_weight(FontWeight::MEDIUM)
                    .role(Role::Button)
                    .aria_label(words::title(shown.title()))
                    .focusable()
                    .on_click(start)
                    .child(title)
                    .child(pencil)
                    .into_any_element()
            }
        };
        let head = div()
            .flex_none()
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .flex()
            .items_center()
            .gap(design::space::SM)
            .map(|head| design::wraps(head, ladder))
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
            .children(self.refused_line(ladder, theme, cx))
            .children(self.talk())
    }
}

fn name_field(
    rename: &Rename,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Quickchats>,
) -> Stateful<Div> {
    let input = design::field_box(
        Input::new(NAME, &rename.name, say!(rename_this_quickchat)),
        ladder,
        theme,
    )
    .flex_1()
    .disabled(rename.is_sent())
    .on_submit(cx.listener(|view: &mut Quickchats, _: &(), window, cx| view.send_name(window, cx)));
    let save =
        cx.listener(|view: &mut Quickchats, _: &ClickEvent, window, cx| view.send_name(window, cx));
    let save = design::button("quickchat-rename-save", say!(save), ladder, theme, save)
        .enabled(!rename.name.is_blank())
        .busy(rename.is_sent());
    let cancel = cx.listener(|view: &mut Quickchats, _: &ClickEvent, window, cx| {
        view.stop_renaming(window, cx)
    });
    let leaves = cx.listener(|view: &mut Quickchats, event: &KeyDownEvent, window, cx| {
        if event.keystroke.key == "escape" {
            view.stop_renaming(window, cx);
        }
    });
    div()
        .id("quickchat-naming")
        .role(Role::Group)
        .aria_label(say!(quickchats_name))
        .consumes_keys(["escape"])
        .on_key_down(leaves)
        .flex_1()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .child(input)
        .child(save)
        .child(design::icon_button(
            "quickchat-rename-cancel",
            design::icon("x", ladder.icon_row),
            say!(cancel),
            ladder,
            theme,
            cancel,
        ))
}

/// Where a row stands: its place in the list, and whether it is the open one or the one the arrow
/// keys are on.
struct Stands {
    index: usize,
    is_open: bool,
    is_walked: bool,
}

fn quickchat_row(
    row: &QuickchatRow,
    stands: Stands,
    items: &design::Items,
    ladder: &design::Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let title = row.shown_title().to_owned();
    let drawn = design::row(format!("quickchat-row-{}", row.id), ladder, theme)
        .aria_label(title.clone())
        .aria_selected(stands.is_open)
        .child(design::row_words(design::row_title(title, ladder, theme)));
    let drawn = match (stands.is_open, stands.is_walked) {
        (true, _) => drawn.bg(theme.accent_soft),
        (false, true) => drawn.bg(theme.hover),
        (false, false) => drawn,
    };
    items.item(stands.index, drawn, Role::ListBoxOption)
}
