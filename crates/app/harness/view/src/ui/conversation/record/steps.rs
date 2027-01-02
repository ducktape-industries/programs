//! What an agent did, step by step: each thought and each call by itself, with how it came back, the
//! call opened in its place where it is pressed, and the reply that is being written.
use harness_contract::{Partial, Said, ToolKind};
use view::design::{fonts, rem, space};
use view::prelude::*;
use view::{Div, Memo, Stateful};
use working_view::{kind_drawn_as, steps};

use super::super::Look;
use super::super::call::Shown;
use super::rail::{self, Hung, Joined};
use super::told::{Saying, alarmed, small, toned};
use crate::Agents;
use crate::entries::{Call, described_step, named};
use crate::talk::Talk;
use crate::words::{flow_failed, lasted};

const FORMING: &str = "record-forming";
const WHY: usize = 3;
/// The most letters of a title that what the call took still stands beside under a finger.
const SHORT: usize = 22;
const CUT_AT: usize = 240;

/// How far a step came, as far as its record says.
#[derive(Clone, PartialEq)]
pub(super) enum Stood {
    Unsaid,
    /// It goes on since then.
    Runs(u64),
    /// How long it took, where that is known.
    Well(Option<u64>),
    Badly {
        why: String,
        took: Option<u64>,
    },
}

/// One call, or how one ended that was made before what is drawn.
#[derive(Clone, PartialEq)]
pub(super) struct Step {
    pub title: String,
    pub kind: Option<ToolKind>,
    /// What it took, on one line.
    pub line: String,
    pub stood: Stood,
    /// Whether harness could not make it, which its agent was told nothing else of.
    pub is_alarm: bool,
    pub call: Option<Call>,
    /// What was sent and what came back, where it is opened.
    pub shown: Option<Shown>,
}

fn since(now: u64, then: u64) -> String {
    lasted(now.saturating_sub(then))
}

impl Step {
    pub(super) fn of(
        view: &Agents,
        talk: &Talk,
        time: u64,
        call: &Call,
        meta: &str,
        cx: &App,
    ) -> Step {
        let part = &call.part;
        let came_back = talk.came_back(call);
        let took = came_back.map(|came| came.time.saturating_sub(time));
        let stood = match talk.why(call) {
            Some(why) => Stood::Badly {
                why: why.clone(),
                took: took.filter(|_| call.why.is_none()),
            },
            None if took.is_some() || call.answered.is_some() => Stood::Well(took),
            None if talk
                .holds
                .read
                .as_ref()
                .is_some_and(|holds| holds.runs(&part.call)) =>
            {
                Stood::Runs(time)
            }
            None => Stood::Unsaid,
        };
        let shown = talk.is_open(call);
        Step {
            title: design::capital(&call.doing),
            kind: call.kind,
            line: call.line().chars().take(CUT_AT).collect(),
            stood,
            is_alarm: false,
            shown: shown.then(|| Shown::of(view, talk, call, meta, cx)),
            call: Some(call.clone()),
        }
    }

    fn mark(&self, theme: &Theme) -> AnyElement {
        match &self.stood {
            Stood::Badly { .. } if self.is_alarm => rail::icon("ban", theme.danger),
            Stood::Badly { .. } => steps::cross(theme).into_any_element(),
            Stood::Well(_) => steps::check(theme).into_any_element(),
            Stood::Runs(_) => steps::ring(theme).into_any_element(),
            Stood::Unsaid => rail::icon(kind_drawn_as(self.kind), theme.muted),
        }
    }

    fn head(&self, id: &str, look: &Look) -> Div {
        let Look { ladder, theme, .. } = look;
        let step = self.title.clone();
        let (title, tone) = match &self.stood {
            Stood::Badly { .. } if self.is_alarm => (say!(refused_step, step), theme.danger),
            Stood::Badly { .. } => (say!(step_failed, step), theme.danger),
            Stood::Runs(_) => (step, theme.highlight),
            Stood::Well(_) | Stood::Unsaid => (step, theme.muted),
        };
        let has_room = !ladder.touch || title.chars().count() <= SHORT;
        let own = self.call.as_ref().and_then(|call| call.own.as_ref());
        let below = own.is_some_and(|step| step.hidden || ladder.touch) && !self.line.is_empty();
        let stands_beside = has_room && !below && !self.is_alarm && !self.line.is_empty();
        let title = design::beside(div())
            .min_w_0()
            .text_color(tone)
            .child(title);
        let line = stands_beside.then(|| {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_family(fonts::FAMILY_MONO)
                .text_color(theme.muted)
                .child(self.line.clone())
        });
        let end = match &self.stood {
            Stood::Runs(then) => {
                let id = SharedString::from(format!("{id}-lasts"));
                Some(design::aged(id, *then, since).into_any_element())
            }
            Stood::Well(took) | Stood::Badly { took, .. } => {
                let took = took.filter(|took| *took >= 1_000);
                took.map(|took| div().child(lasted(took)).into_any_element())
            }
            Stood::Unsaid => None,
        };
        let end = end.map(|end| div().flex_none().ml_auto().child(end));
        let head = small(look)
            .flex()
            .items_start()
            .gap(space::SM)
            .child(title)
            .children(line)
            .children(end);
        let caption = below.then(|| small(look).line_clamp(2).child(self.line.clone()));
        div().child(head).children(caption)
    }

    fn heard(&self) -> String {
        let state = match &self.stood {
            Stood::Badly { why, .. } => Some(say!(failed_why, why)),
            Stood::Runs(_) => Some(say!(working).to_owned()),
            Stood::Well(_) | Stood::Unsaid => None,
        };
        design::heard([self.title.clone()].into_iter().chain(state))
    }

    pub(super) fn drawn(
        &self,
        id: &str,
        joined: Joined,
        look: &Look,
        cx: &mut Context<Agents>,
    ) -> Stateful<Div> {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let why = match &self.stood {
            Stood::Badly { why, .. } if !why.is_empty() => Some(why),
            _ => None,
        };
        let why = why.map(|why| {
            let why: String = why.chars().take(CUT_AT).collect();
            small(look)
                .when(self.is_alarm, |why| why.text_color(theme.foreground))
                .line_clamp(WHY)
                .child(why)
        });
        let hung = Hung {
            mark: self.mark(theme),
            tall: sizes.small.line_h(),
            room: match (self.is_alarm, ladder.touch) {
                (true, _) => space::MD,
                (false, true) => rem(6.),
                (false, false) => space::XS,
            },
            joined,
        };
        let row = div().id(SharedString::from(format!("{id}-press")));
        let words = div().child(self.head(id, look)).children(why);
        let row = design::dense(hung.drawn(row, words, look));
        let row = match self.call.clone() {
            Some(call) => design::pressed_row(row, ladder)
                .role(Role::Button)
                .aria_label(self.heard())
                .aria_description(design::heard([self.line.clone()]))
                .aria_expanded(self.shown.is_some())
                .focusable()
                .on_click(
                    cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                        view.unfold_call(&call, cx);
                    }),
                ),
            None => row,
        };
        let shown = self.shown.as_ref().zip(self.call.as_ref());
        let held = shown.map(|(shown, call)| shown.drawn(id, call, look, cx));
        let held = held.map(|held| rail::passed(held, joined, look));
        let step = div()
            .w_full()
            .id(SharedString::from(id.to_owned()))
            .child(row)
            .child(design::unfolded(format!("{id}-unfolded"), held));
        match self.is_alarm {
            true => alarmed(step, look),
            false => step,
        }
    }
}

pub(super) fn thought(
    id: &str,
    (saying, time): (&Saying, u64),
    joined: Joined,
    view: &Agents,
    look: &Look,
    cx: &mut Context<Agents>,
) -> Stateful<Div> {
    let named = say!(thinking).to_owned();
    let words = saying.drawn(id, named, look.sizes.small, view, look, cx);
    let (stamp, room) = saying.clock(id, time, space::XS, look, cx);
    let words = div()
        .flex()
        .items_start()
        .gap(space::SM)
        .child(words.flex_1().min_w_0())
        .child(stamp);
    let hung = Hung {
        mark: rail::icon("brain", look.theme.muted),
        tall: look.sizes.small.line_h(),
        room,
        joined,
    };
    hung.drawn(div().id(SharedString::from(id.to_owned())), words, look)
}

/// The reply that is written now, drawn from what came of it alone, so that a word more draws no row
/// of the record again.
pub(super) fn forming(talk: &Talk, is_joined: bool, look: Look, cx: &Context<Agents>) -> Memo {
    let reply = talk.forming.clone();
    cx.memo(FORMING, (talk.id, is_joined), move |_, _, _| {
        let row = div().id(FORMING).w_full();
        match reply.get().partial() {
            Some(partial) => row.children(written(partial, is_joined, &look)),
            None => row,
        }
    })
}

/// What is told of a reply so far: each part of it by its mark, its words and their colour.
fn written(partial: &Partial, is_joined: bool, look: &Look) -> Vec<Stateful<Div>> {
    let theme = &look.theme;
    let last = partial.said.len().saturating_sub(1);
    let is_doing = |does: String| {
        let ring = steps::ring(theme).into_any_element();
        (ring, design::capital(&does), theme.highlight)
    };
    let said = partial.said.iter().enumerate();
    let said = said.filter_map(|(at, said)| match said {
        Said::Text(text) | Said::Cited { text, .. } if text.trim().is_empty() => None,
        Said::Text(text) | Said::Cited { text, .. } => {
            let icon = match at == last {
                true => rail::icon("message-square-off", theme.faint),
                false => rail::icon("brain", theme.muted),
            };
            Some((icon, text.trim().to_owned(), theme.muted))
        }
        Said::Thinking { text, .. } if text.trim().is_empty() => None,
        Said::Thinking { text, .. } => {
            let icon = rail::icon("brain", theme.muted);
            Some((
                icon,
                text.replace("**", "").trim().to_owned(),
                theme.foreground,
            ))
        }
        Said::ToolUse { name, .. } => Some(is_doing(named(name))),
        Said::ServerToolUse { name, input, .. } => {
            let own = described_step(name, input).map(|(words, _)| words.to_owned());
            Some(is_doing(own.unwrap_or_else(|| named(name))))
        }
        Said::RedactedThinking(_) | Said::ServerToolResult(_) => None,
    });
    let mut parts: Vec<(AnyElement, String, Hsla)> = said.collect();
    if let Some(why) = flow_failed(partial) {
        let cross = steps::cross(theme).into_any_element();
        parts.push((cross, why, theme.danger));
    }
    if parts.is_empty() {
        parts.push(is_doing(say!(thinking).to_owned()));
    }
    let last = parts.len() - 1;
    let rows = parts.into_iter().enumerate().map(|(at, part)| {
        let (mark, words, tone) = part;
        let hung = Hung {
            mark,
            tall: look.sizes.small.line_h(),
            room: space::XS,
            joined: Joined {
                above: at > 0 || is_joined,
                below: at < last,
            },
        };
        let whole = 0..words.len();
        let words = small(look).child(toned(words, [(whole, tone)]));
        hung.drawn(div().id(("forming-part", at)), words, look)
    });
    rows.collect()
}
