//! What is said of the work under its agent's face: the line that says how far it is, or the whole of
//! an answer; then the one thing a person does next, where it waits for that.
use harness_contract::{Op, Place};
use view::design::{Face, rem, space};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, FontWeight, Memo, Stateful};

use super::Look;
use super::kinds::{self, Taken};
use crate::Agents;
use crate::places::Opening;
use crate::record::{How, Says, State};
use crate::ui::said::Text;
use crate::ui::{opened, toggler};

const PART: &str = "conversation-now";
const SAID: &str = "conversation-said";
const NEXT: &str = "conversation-next";
const SO_FAR: &str = "conversation-so-far";
const WHOLE_ERROR: &str = "conversation-whole-error";
const RISES: f32 = 6.;
const WRITER: Face = Face::of(18.);

#[derive(Clone, PartialEq)]
struct Said {
    text: Text,
    is_an_answer: bool,
    by: Option<(Wearer, String)>,
    moved: Option<u64>,
}

impl Said {
    fn of(view: &Agents, cx: &App) -> Option<Said> {
        let record = view.record();
        let (says, moment) = record.said_under_the_face()?;
        let (words, is_an_answer) = match &says {
            Says::Line(words) => (words, false),
            Says::Answer(words) => (words, true),
        };
        let names = view.called().names;
        let text = Text::of(words, &record.labels, names);
        let (lead, bearing) = record.lead()?;
        let writer = moment.and_then(|moment| moment.by);
        let writer = writer.filter(|by| *by != bearing.row.agent && !is_an_answer);
        let line = text.line(names);
        let moved = record.rewound_to().is_none().then(|| {
            let moved = record.spoke.row(lead, line, cx);
            moved.map(|moved| moved.times)
        });
        Some(Said {
            text,
            is_an_answer,
            by: writer.map(|by| (view.faces().of(by), view.called().name(by))),
            moved: moved.flatten(),
        })
    }

    fn drawn(&self, view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Stateful<Div> {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let read = (view.called().names, &view.fences);
        let (size, weight) = match self.is_an_answer {
            true => (sizes.answer, FontWeight::NORMAL),
            false => (sizes.now, FontWeight::MEDIUM),
        };
        let words = self
            .text
            .whole("conversation-words", size, read, cx, theme, ladder)
            .font_weight(weight);
        let words = match self.moved {
            Some(times) => div()
                .id(("conversation-words-moved", times))
                .motion(design::arrives_from(RISES))
                .child(words)
                .into_any_element(),
            None => words.into_any_element(),
        };
        let by = self.by.clone().map(|(wearer, name)| {
            div()
                .flex()
                .items_center()
                .gap(space::XS)
                .pb(space::XS)
                .text_type(sizes.small)
                .text_color(theme.muted)
                .child(design::face(wearer, WRITER, theme))
                .child(name)
        });
        look.inset(div().id(SAID))
            .pt(rem(14.))
            .children(by)
            .child(words)
    }
}

/// What a person does next.
#[derive(Clone, PartialEq)]
enum Next {
    Answers {
        link: String,
    },
    TriesAgain {
        conversation: u64,
        why: String,
        whole: Option<String>,
        is_unfolded: bool,
        is_busy: bool,
    },
}

fn error(
    why: &str,
    whole: Option<&String>,
    is_unfolded: bool,
    look: &Look,
    cx: &mut Context<Agents>,
) -> Stateful<Div> {
    let Look {
        sizes,
        ladder,
        theme,
        ..
    } = look;
    let fold = whole.map(|_| {
        let fold = div()
            .id(WHOLE_ERROR)
            .flex()
            .items_center()
            .gap(space::XXS)
            .min_h(ladder.hit)
            .text_type(sizes.small)
            .text_color(theme.muted);
        design::pressed_row(fold, ladder)
            .role(Role::Button)
            .aria_expanded(is_unfolded)
            .focusable()
            .on_click(toggler(WHOLE_ERROR.to_owned(), cx))
            .child(say!(whole_error))
            .child(design::fold_mark(is_unfolded, rem(11.)))
    });
    let held = whole.filter(|_| is_unfolded).map(|whole| {
        div()
            .min_w_0()
            .pb(space::SM)
            .text_type(sizes.small)
            .text_color(theme.muted)
            .child(whole.clone())
    });
    div()
        .id("conversation-error")
        .w_full()
        .px(space::LG)
        .pt(space::MD)
        .when(whole.is_none(), |card| card.pb(space::MD))
        .bg(theme.danger_soft)
        .text_type(sizes.words)
        .child(div().min_w_0().child(why.to_owned()))
        .children(fold)
        .child(design::unfolded("conversation-error-whole", held))
}

fn asked_at(view: &Agents, record: &State, me: u64) -> Option<String> {
    let rooms = view.keeps_rooms.program();
    let opening = match record.last_said_to(me)? {
        Place::Channel { channel } => Opening::room(rooms, channel, None),
        Place::Thread { channel, root } => Opening::room(rooms, channel, Some(*root)),
        Place::Resource { .. } | Place::Part { .. } => return None,
    };
    opening?.link(&view.chain)
}

impl Next {
    fn of(view: &Agents) -> Option<Next> {
        let record = view.record();
        if record.rewound_to().is_some() {
            return None;
        }
        let (lead, bearing) = record.lead()?;
        match record.how(lead) {
            How::Waits(hold, _) => {
                let me = view.me.filter(|me| hold.is_on(*me))?;
                let link = asked_at(view, &record, me);
                let link = link.or_else(|| record.about().cloned())?;
                Some(Next::Answers { link })
            }
            How::Stopped => {
                let error = bearing.failed.as_ref()?.text.trim();
                let why = error.lines().next().unwrap_or_default();
                Some(Next::TriesAgain {
                    conversation: lead,
                    why: why.to_owned(),
                    whole: (why.len() < error.len()).then(|| error.to_owned()),
                    is_unfolded: opened(view, WHOLE_ERROR, false),
                    is_busy: view.acting.is_some(),
                })
            }
            _ => None,
        }
    }

    fn drawn(&self, look: &Look, cx: &mut Context<Agents>) -> Stateful<Div> {
        let Look { ladder, theme, .. } = look;
        let next = look.inset(div().id(NEXT)).pt(space::LG);
        match self {
            Next::Answers { link } => {
                let (address, link) = (link.clone(), link.clone());
                let open = cx.listener(move |_: &mut Agents, _: &ClickEvent, _, cx| {
                    cx.host().open_link_beside(&link);
                });
                let answer =
                    design::button("conversation-answer", say!(answer), ladder, theme, open);
                let answer = answer.kind(design::Kind::Primary).leads_to(Some(address));
                next.flex().child(answer)
            }
            Next::TriesAgain {
                conversation,
                why,
                whole,
                is_unfolded,
                is_busy,
            } => {
                let thread = *conversation;
                let again = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                    view.converse(Op::Retry { thread }, cx);
                });
                let again =
                    design::button("conversation-again", say!(try_again), ladder, theme, again)
                        .kind(design::Kind::Outline)
                        .busy(*is_busy);
                let why = error(why, whole.as_ref(), *is_unfolded, look, cx);
                next.flex()
                    .flex_col()
                    .items_start()
                    .gap(space::MD)
                    .child(why)
                    .child(again)
            }
        }
    }
}

fn so_far(cx: &Context<Agents>, look: Look) -> Memo {
    cx.part(SO_FAR, move |view, _, cx| {
        let taken = {
            let record = view.record();
            let leg = record.steps_so_far();
            leg.map(|leg| Taken::of(&record, &leg))
        };
        let every = opened(view, SO_FAR, false);
        let kinds = taken.map(|taken| {
            let kinds = kinds::listed(SO_FAR, &taken, every, kinds::Mark::Done, &look, cx);
            look.inset(div()).pt(space::MD).child(kinds)
        });
        div().id(SO_FAR).children(kinds)
    })
}

pub(super) fn said(view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Option<Stateful<Div>> {
    let said = Said::of(view, cx)?;
    Some(said.drawn(view, look, cx))
}

pub(super) fn why_it_stopped(
    view: &Agents,
    look: &Look,
    cx: &mut Context<Agents>,
) -> Option<Stateful<Div>> {
    let Some(Next::TriesAgain {
        why,
        whole,
        is_unfolded,
        ..
    }) = Next::of(view)
    else {
        return None;
    };
    Some(error(&why, whole.as_ref(), is_unfolded, look, cx).mt(space::MD))
}

pub(super) fn part(cx: &Context<Agents>, look: Look) -> Memo {
    cx.part(PART, move |view, _, cx| {
        let said = Said::of(view, cx).map(|said| {
            cx.memo(SAID, said.clone(), move |view, _, cx| {
                said.drawn(view, &look, cx)
            })
        });
        let next = Next::of(view)
            .map(|next| cx.memo(NEXT, next.clone(), move |_, _, cx| next.drawn(&look, cx)));
        div()
            .id(PART)
            .flex_none()
            .children(said)
            .child(so_far(cx, look))
            .children(next)
    })
}
