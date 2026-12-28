//! The agent whose conversation it is and how that stands, with what it does this moment; a hand on
//! the hours shows the hour it is over instead. Other agents at the same work stand in a line under
//! it.
use harness_contract::moved_at;
use identity_contract::Look as Wears;
use view::design::{Face, Rim, Stirs, rem, space};
use view::faces::{Picture, Wearer, Worn};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Stateful};
use working_view::Hold;
use working_view::lists::tool_card;

use super::hours::hour_said;
use super::{Ink, Look, said_in, writes_to};
use crate::Agents;
use crate::record::{Answered, How, State};
use crate::run::Bearing;
use crate::ui::worn_face;
use crate::waits::held_by;
use crate::words::{lasted, steps, when};

const PART: &str = "conversation-stands";
const STOOD: &str = "conversation-stood";
const BESIDE: Face = Face::of(20.);

#[derive(Clone, PartialEq)]
struct Stood {
    worn: Worn,
    rim: Option<Rim>,
    said: String,
    ink: Ink,
    aside: Option<String>,
    act: Option<(String, String)>,
    others: Vec<(Wearer, String)>,
    write: Option<(String, String)>,
    is_rewound: bool,
}

fn glad(view: &Agents, agent: u64) -> Worn {
    let faces = view.faces();
    let wearer = faces.of(agent);
    let looks = faces
        .stirring(agent, Some(Stirs::AtWork { called: false }))
        .looks;
    let glad = looks.of(Wears::Glad);
    match glad {
        Some(glad) => Wearer {
            picture: Picture::Drawn(glad),
            ..wearer
        },
        None => wearer,
    }
    .into()
}

fn beside(record: &State, how: &How) -> String {
    let at = |time: u64| when(record.now, time, say!(yesterday_in_text));
    match how {
        How::Works => say!(works).to_owned(),
        How::Stopped => say!(stopped_on_error_in_text).to_owned(),
        How::AsksAgain => say!(asks_its_model_again).to_owned(),
        How::Waits(_, since) => say!(waits_since_since, since = at(*since)),
        How::Answered(answered) => say!(answered_at_in_text, at = at(answered.at)),
        How::Rests => say!(rests).to_owned(),
    }
}

fn others(view: &Agents, record: &State, page: &[(u64, &Bearing)]) -> Vec<(Wearer, String)> {
    let mut told: Vec<u64> = page
        .first()
        .map(|(_, lead)| lead.row.agent)
        .into_iter()
        .collect();
    let mut others = Vec::new();
    for (conversation, bearing) in page.iter().skip(1) {
        let agent = bearing.row.agent;
        if told.contains(&agent) {
            continue;
        }
        told.push(agent);
        let name = view.called().name(agent);
        let how = beside(record, &record.how(*conversation));
        others.push((view.faces().of(agent), format!("{name} {how}")));
    }
    others
}

fn after(answered: &Answered) -> String {
    let took = say!(after_took, took = lasted(answered.took));
    let taken = answered.steps.filter(|taken| *taken > 0).map(steps);
    [Some(took), taken]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
}

impl Stood {
    fn of(view: &Agents, leads_to_write: bool) -> Option<Stood> {
        let record = view.record();
        let page = record.page_lead_first();
        let (lead, bearing) = *page.first()?;
        let agent = bearing.row.agent;
        let write = writes_to(view).filter(|_| leads_to_write);
        let plain = |said: String, ink: Ink, aside: Option<String>| Stood {
            worn: view
                .faces()
                .stirring(agent, Some(Stirs::Asleep { nods_off: None })),
            rim: None,
            said,
            ink,
            aside,
            act: None,
            others: others(view, &record, &page),
            write: write.clone(),
            is_rewound: false,
        };
        let hours = record.hours.as_ref();
        let hour = hours.and_then(|hours| Some((hours, record.rewound.read(hours)?)));
        if let Some((hours, hour)) = hour {
            return Some(Stood {
                worn: view.faces().of(agent).into(),
                others: Vec::new(),
                write: None,
                is_rewound: true,
                ..plain(
                    hour_said(hours.begins(hour)),
                    Ink::Plain,
                    Some(steps(hours.steps[hour])),
                )
            });
        }
        let at = |time: u64| when(record.now, time, say!(yesterday_in_text));
        let stirring = |stirs: Stirs| view.faces().stirring(agent, Some(stirs));
        let how = record.how(lead);
        Some(match &how {
            How::Works => {
                let doing = record.doing(lead);
                let rim = match record.runs_a_tool(lead) {
                    true => Rim::Runs,
                    false => Rim::Thinks,
                };
                Stood {
                    worn: stirring(Stirs::AtWork { called: false }),
                    rim: Some(rim),
                    act: Some((doing.drawn_as().to_owned(), doing.act())),
                    ..plain(say!(working_now).to_owned(), Ink::Highlight, None)
                }
            }
            How::Stopped => {
                let failed = bearing.failed.as_ref();
                let aside = failed.map(|failed| say!(at_time, time = at(failed.time)));
                Stood {
                    worn: stirring(Stirs::Stuck),
                    rim: Some(Rim::Stopped),
                    ..plain(say!(stopped_on_error).to_owned(), Ink::Danger, aside)
                }
            }
            How::AsksAgain => plain(
                say!(asking_its_model_again).to_owned(),
                Ink::Muted,
                Some(say!(by_itself).to_owned()),
            ),
            How::Waits(hold, since) => waits(view, &record, agent, (hold, at(*since)), plain),
            How::Answered(answered) => Stood {
                worn: glad(view, agent),
                ..plain(
                    say!(answered_at, at = at(answered.at)),
                    Ink::Plain,
                    Some(after(answered)),
                )
            },
            How::Rests => {
                let said = match bearing.row.closed {
                    true => say!(closed),
                    false => say!(at_rest),
                };
                let since =
                    moved_at(bearing.row.last_time).map(|last| say!(since_last, last = at(last)));
                plain(said.to_owned(), Ink::Muted, since)
            }
        })
    }

    fn face(&self, look: &Look) -> Stateful<Div> {
        let face = look.sizes.face;
        worn_face(
            "conversation-face",
            self.worn.clone(),
            self.rim,
            face,
            &look.theme,
        )
        .flex_none()
    }

    fn words(&self, look: &Look) -> Div {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let said = div()
            .id("conversation-state")
            .text_type(sizes.state)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.ink.hue(theme))
            .child(self.said.clone());
        let aside = self.aside.clone().map(|aside| {
            div()
                .id("conversation-aside")
                .text_type(sizes.small)
                .text_color(theme.muted)
                .child(aside)
        });
        let act = self.act.as_ref().map(|(icon, act)| {
            div()
                .id("conversation-act")
                .min_w_0()
                .flex()
                .items_center()
                .gap(space::SM)
                .child(tool_card(icon, (22., 22.), rem(12.), false, theme))
                .child(
                    div()
                        .min_w_0()
                        .when(!ladder.narrow, |act| act.line_clamp(2))
                        .text_type(sizes.small)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.highlight)
                        .child(act.clone()),
                )
        });
        design::beside(div())
            .flex()
            .flex_col()
            .gap(space::XXS)
            .child(said)
            .children(act)
            .children(aside)
    }

    fn beside(&self, look: &Look, cx: &mut Context<Agents>) -> Option<AnyElement> {
        let Look { ladder, theme, .. } = look;
        if self.is_rewound {
            let back = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.back_to_now(cx));
            let button = design::button(
                "conversation-to-now",
                say!(back_to_now),
                ladder,
                theme,
                back,
            );
            return Some(button.kind(design::Kind::Outline).into_any_element());
        }
        let (label, link) = self.write.clone()?;
        let button = design::open_button("conversation-write-to", label, link, ladder, theme);
        Some(button.into_any_element())
    }

    fn drawn(&self, look: &Look, cx: &mut Context<Agents>) -> Stateful<Div> {
        let Look {
            sizes,
            ladder,
            theme,
            ..
        } = look;
        let others = self.others.iter().map(|(wearer, said)| {
            div()
                .flex()
                .items_center()
                .gap(space::XS)
                .child(design::face(wearer.clone(), BESIDE, theme))
                .child(said.clone())
        });
        let others = (!self.others.is_empty()).then(|| {
            div()
                .id("conversation-others")
                .flex()
                .flex_wrap()
                .gap(space::MD)
                .pt(space::MD)
                .text_type(sizes.small)
                .text_color(theme.muted)
                .children(others)
        });
        let hero = design::wraps(div().flex(), ladder)
            .items_center()
            .gap_x(sizes.beside_the_face)
            .child(self.face(look))
            .child(self.words(look))
            .children(self.beside(look, cx));
        look.inset(div().id(STOOD))
            .pt(rem(18.))
            .child(hero)
            .children(others)
    }
}

fn waits(
    view: &Agents,
    record: &State,
    agent: u64,
    (hold, since): (&Hold, String),
    plain: impl Fn(String, Ink, Option<String>) -> Stood,
) -> Stood {
    let me = view.me.filter(|me| hold.is_on(*me));
    let Some(me) = me else {
        let held = held_by(hold, agent, view.called(), &view.waits());
        let said = say!(waits_held, held);
        return plain(said, Ink::Muted, Some(say!(since_since, since)));
    };
    let asked = record.last_said_to(me);
    let place = asked.map(|place| said_in(view, record, &place.resource()));
    let since = say!(since_since, since);
    let aside = [place, Some(since)].into_iter().flatten();
    Stood {
        worn: view.faces().stirring(agent, Some(Stirs::Asking)),
        rim: Some(Rim::AsksAPerson),
        ..plain(
            say!(waits_for_your_answer).to_owned(),
            Ink::Warning,
            Some(aside.collect::<Vec<_>>().join(", ")),
        )
    }
}

pub(super) fn drawn(view: &Agents, look: &Look, cx: &mut Context<Agents>) -> Option<Stateful<Div>> {
    Some(Stood::of(view, false)?.drawn(look, cx))
}

pub(super) fn part(cx: &Context<Agents>, look: Look) -> Memo {
    cx.part(PART, move |view, _, cx| {
        let stands = div().id(PART).flex_none();
        let Some(stood) = Stood::of(view, !look.ladder.touch) else {
            return stands;
        };
        let drawn = cx.memo(STOOD, stood.clone(), move |_, _, cx| stood.drawn(&look, cx));
        stands.child(drawn)
    })
}
