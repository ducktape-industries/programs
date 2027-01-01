//! The draft belongs to this reader and this edition. Changing even one choice lets go of the slide.
use std::collections::BTreeMap;

use approvals_contract::{Decision, DecisionAnswer, Point, Response, Undo};
use view::design::{Kind, Ladder, space};
use view::prelude::*;
use view::wire::TextChange;
use view::{Div, FontWeight, Stateful, TextField};

use super::{picked_yes, side};
use crate::read::Shown;
use crate::{Requests, ui};

#[derive(Default)]
pub(crate) struct Choices {
    picked: BTreeMap<usize, bool>,
    words: TextField,
    slid: design::Slid,
}

impl Choices {
    fn choice(&self, i: usize, point: &Point) -> Option<bool> {
        self.picked.get(&i).copied().or_else(|| point.initial())
    }

    fn all(&self, d: &Decision) -> Option<Submission> {
        let mut slide = false;
        let mut yes = Vec::new();
        let mut labels = Vec::new();
        for (i, p) in d.points.iter().enumerate() {
            let choose = self.choice(i, p)?;
            if choose {
                yes.push(i as u32);
                slide |= !p.reversible();
            }
            labels.push(side(choose));
        }
        let choices = labels.join(", ");
        Some(Submission {
            label: say!(send_choices, choices),
            yes,
            slide,
        })
    }
}

struct Submission {
    label: String,
    yes: Vec<u32>,
    slide: bool,
}

impl Requests {
    fn choose(&mut self, n: u64, i: usize, yes: bool, cx: &mut Context<Self>) {
        let unavailable = self.screen.request() != Some(n)
            || self.answering.is_sending()
            || self.answering.acting_on(n).is_some();
        if unavailable {
            return;
        }
        self.choices.picked.insert(i, yes);
        self.choices.slid = design::Slid::default();
        cx.notify();
    }

    fn in_words(&mut self, n: u64, cx: &mut Context<Self>) {
        let text = self.choices.words.text();
        let text = text.trim();
        if !text.is_empty() {
            self.decide(
                n,
                Some(DecisionAnswer::Words {
                    text: text.to_owned(),
                }),
                cx,
            );
        }
    }
}

pub(super) struct Form<'a> {
    pub view: &'a Requests,
    pub shown: &'a Shown,
    pub d: &'a Decision,
    pub ladder: &'a Ladder,
    pub theme: &'a Theme,
}

impl Form<'_> {
    fn free(&self) -> bool {
        !self.view.answering.is_sending()
            && self.view.answering.acting_on(self.shown.asked.n).is_none()
    }

    pub(super) fn options(
        &self,
        i: usize,
        point: &Point,
        cx: &mut Context<Requests>,
    ) -> AnyElement {
        let n = self.shown.asked.n;
        let id = format!("decision-{n}-{i}");
        let edges = |row: Stateful<Div>| {
            row.w_full()
                .flex()
                .flex_col()
                .border_1()
                .border_color(self.theme.border)
        };
        let show_buttons = !self.shown.waits || self.d.points.len() == 1;
        if show_buttons {
            let mut options = edges(div().id(id));
            for yes in [true, false] {
                let mut row = self.description(i, point, yes);
                if self.shown.waits {
                    let submit = Submission {
                        label: point.side(yes).says.clone(),
                        yes: if yes { vec![0] } else { Vec::new() },
                        slide: yes && !point.reversible(),
                    };
                    let key = if yes { "decision-yes" } else { "decision-no" };
                    row = row.child(self.submit(key, submit, point.recommends_yes == yes, cx));
                }
                options = options.child(row);
            }
            return options.into_any_element();
        }
        let choice = self.view.choices.choice(i, point);
        let active = usize::from(choice == Some(false));
        let label = point.asks.clone().unwrap_or_default();
        let group = design::composite(id, Role::RadioGroup, label)
            .active(active, 2)
            .wrap()
            .on_move(
                cx.processor(move |view: &mut Requests, index: usize, _, cx| {
                    view.choose(n, i, index == 0, cx)
                }),
            )
            .on_press(
                cx.listener(move |view: &mut Requests, press: &design::Press, _, cx| {
                    view.choose(n, i, press.index == 0, cx)
                }),
            );
        let items = group.items();
        let mut rows = edges(group.build());
        for (index, yes) in [true, false].into_iter().enumerate() {
            let checked = choice == Some(yes);
            let row = self
                .description(i, point, yes)
                .min_h(self.ladder.hit)
                .aria_toggled(checked.into())
                .aria_label(format!("{}: {}", side(yes), point.side(yes).says))
                .child(
                    div()
                        .flex()
                        .gap(space::SM)
                        .items_center()
                        .child(design::radio(checked, self.theme))
                        .child(div().min_w_0().child(point.side(yes).says.clone())),
                );
            let row = if self.free() {
                items.item(
                    index,
                    design::pressed_row(row, self.ladder),
                    Role::RadioButton,
                )
            } else {
                items.placed(index, row.aria_disabled(true), Role::RadioButton)
            };
            rows = rows.child(row);
        }
        rows.into_any_element()
    }

    fn description(&self, i: usize, p: &Point, yes: bool) -> Stateful<Div> {
        let (ladder, theme, view) = (self.ladder, self.theme, self.view);
        let asker = self.shown.asked.asker;
        let recommended = yes == p.recommends_yes;
        let mut head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space::SM)
            .child(
                div()
                    .text_type(ladder.title)
                    .font_weight(FontWeight::MEDIUM)
                    .child(side(yes)),
            );
        let answer = self.shown.answers.last().map(|reply| &reply.answered);
        let chosen =
            matches!(answer, Some(Response::Decided { yes: picks }) if picked_yes(picks, i) == yes);
        if chosen {
            head = head.child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::XS)
                    .text_type(ladder.secondary)
                    .font_weight(FontWeight::MEDIUM)
                    .child(design::icon("check", ladder.icon_row))
                    .child(say!(chosen)),
            );
        }
        if recommended {
            let who = ui::called(view.names(), asker);
            head = head.child(ui::tag(
                format!("decision-recommended-{i}"),
                say!(who_recommends, who),
                ladder,
                theme,
            ));
        }
        let mut row = div()
            .id(format!("decision-side-{i}-{yes}"))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::SM)
            .p(space::LG)
            .when(!yes, |row| row.border_t_1().border_color(theme.border))
            .child(head)
            .child(p.side(yes).does.clone());
        if yes {
            if let Some(cost) = &p.costs {
                row = row.child(
                    div()
                        .flex()
                        .gap(space::SM)
                        .child(design::icon("triangle-alert", ladder.icon_row))
                        .child(div().min_w_0().child(cost.clone())),
                );
            }
            let undo = match &p.undo {
                Undo::Can { how } => div().text_color(theme.muted).child(say!(undo_how, how)),
                Undo::Cannot { why } => div()
                    .flex()
                    .gap(space::SM)
                    .text_color(theme.danger)
                    .child(design::icon("lock", ladder.icon_row))
                    .child(div().min_w_0().child(say!(cannot_undo, why))),
            };
            row = row.child(undo);
        }
        if recommended {
            row = row.child(
                div()
                    .flex()
                    .gap(space::SM)
                    .child(design::face(
                        view.accounts.faces().of(asker),
                        ladder.avatar_inline,
                        theme,
                    ))
                    .child(div().min_w_0().child(format!("“{}”", p.why))),
            );
        }
        row
    }

    fn submit(
        &self,
        id: &'static str,
        submit: Submission,
        primary: bool,
        cx: &mut Context<Requests>,
    ) -> AnyElement {
        let n = self.shown.asked.n;
        let (ladder, theme) = (self.ladder, self.theme);
        let Submission { label, yes, slide } = submit;
        let send = move |view: &mut Requests, cx: &mut Context<Requests>| {
            view.decide(n, Some(DecisionAnswer::Points { yes: yes.clone() }), cx);
        };
        if slide {
            let says = design::Says {
                slide: say!(slide_to_send),
                done: say!(sending),
                glyph: "lock",
            };
            let track = design::slide_to(
                id,
                says,
                (self.view.choices.slid, !self.free()),
                ladder,
                theme,
                cx,
                |view| &mut view.choices.slid,
                move |view, _, cx| send(view, cx),
            );
            return div()
                .flex()
                .flex_col()
                .gap(space::XS)
                .child(label)
                .child(track)
                .into_any_element();
        }
        let press = cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| send(view, cx));
        let kind = if primary {
            Kind::Primary
        } else {
            Kind::Outline
        };
        design::button(id, label, ladder, theme, press)
            .wraps()
            .kind(kind)
            .enabled(self.free())
            .into_any_element()
    }

    pub(super) fn footer(&self, cx: &mut Context<Requests>) -> Div {
        let (ladder, theme) = (self.ladder, self.theme);
        let mut foot = div().flex().flex_col().gap(space::MD);
        if self.d.points.len() > 1 {
            foot = match self.view.choices.all(self.d) {
                Some(submit) => foot.child(self.submit("decision-all", submit, true, cx)),
                None => foot.child(div().text_color(theme.muted).child(say!(choose_each))),
            };
        }
        let n = self.shown.asked.n;
        let enter = cx.listener(move |view: &mut Requests, _: &(), _, cx| view.in_words(n, cx));
        let changed = cx.listener(|_: &mut Requests, _: &TextChange, _, cx| cx.notify());
        let field = &self.view.choices.words;
        let input = Input::new("decision-words", field, say!(answer_in_words))
            .placeholder(say!(answer_in_words))
            .read_only(!self.free())
            .on_change(changed)
            .on_submit(enter);
        let input = div()
            .min_w_0()
            .flex_1()
            .child(design::field_box(input, ladder, theme).w_full());
        let send =
            cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| view.in_words(n, cx));
        let send = design::button("decision-write", say!(send_reply), ladder, theme, send)
            .enabled(self.free() && !field.text().trim().is_empty());
        let clear = cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| {
            view.decide(n, Some(DecisionAnswer::Cleared), cx)
        });
        let clear = design::button("decision-clear", say!(take_off_list), ladder, theme, clear)
            .wraps()
            .kind(Kind::Quiet)
            .enabled(self.free());
        foot.child(
            div()
                .flex()
                .items_center()
                .gap(space::SM)
                .child(input)
                .child(send),
        )
        .child(clear)
    }

    pub(super) fn withdraw(&self, cx: &Context<Requests>) -> AnyElement {
        let n = self.shown.asked.n;
        let press =
            cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| view.decide(n, None, cx));
        design::button(
            "decision-withdraw",
            say!(withdraw),
            self.ladder,
            self.theme,
            press,
        )
        .kind(Kind::Quiet)
        .enabled(self.free())
        .into_any_element()
    }
}
