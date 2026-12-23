//! How the thing a duck:// link names stands, composed once for every view that draws it: over in
//! its program's word, else the agent at work there, else what holds it, else that nothing says so.
use harness_contract::{ActivityState, Asking, BoundConversation, WaitFor};
use store::standings::{On, Stage, Standing, Tone};
use view::design::Ladder;
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, ElementId, Stateful};

use crate::{Doing, Turns};

/// How a thing stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stands {
    /// This agent is at work there, doing this.
    Working { agent: u64, doing: String },
    /// It is held until this moves.
    Held(Hold),
    /// It is begun, nobody is at work there, and nothing says what holds it.
    Stopped,
    /// What its program says of it, not begun or over.
    Said { word: String, tone: Tone },
}

/// What holds a thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hold {
    /// This account's next move.
    Account(u64),
    /// The next move of any of these accounts.
    Accounts(Vec<u64>),
    /// A message in a channel or place, as harness names it, from this account if one is named.
    Message { channel: String, from: Option<u64> },
    /// What it is, in words.
    Words(String),
}

/// How a thing stands and the time (ms) it last moved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stood {
    pub stands: Stands,
    pub since: u64,
}

/// The names a standing is said in: an account's, and a harness channel's where the reader has one.
pub struct Names<'a> {
    pub account: &'a mut dyn FnMut(u64) -> String,
    pub place: &'a dyn Fn(&str) -> Option<String>,
}

impl Hold {
    pub fn of(wait: &WaitFor) -> Hold {
        let words = match wait {
            WaitFor::Message { channel, from, .. } => {
                return Hold::Message {
                    channel: channel.clone(),
                    from: *from,
                };
            }
            WaitFor::Height { height } => format!("block {height}"),
            WaitFor::Pod { name } => name.clone(),
            WaitFor::Change { repo, n } | WaitFor::Settled { repo, n, .. } => {
                format!("{repo} #{n}")
            }
            WaitFor::Ref { repo, reference } => {
                let branch = reference.strip_prefix("refs/heads/").unwrap_or(reference);
                format!("{repo} {branch}")
            }
            WaitFor::File { path } => path.clone(),
            WaitFor::Status { repo, commit, .. } => {
                let short = commit.get(..12).unwrap_or(commit);
                format!("the checks of {repo} {short}")
            }
        };
        Hold::Words(words)
    }

    pub fn by(on: &On) -> Hold {
        match on {
            On::Account(account) => Hold::Account(*account),
            On::Words(words) => Hold::Words(words.clone()),
            On::Accounts(accounts) => Hold::Accounts(accounts.clone()),
        }
    }

    pub fn is_on(&self, account: u64) -> bool {
        match self {
            Hold::Account(held_by) => *held_by == account,
            Hold::Accounts(held_by) => held_by.contains(&account),
            Hold::Message { from, .. } => *from == Some(account),
            Hold::Words(_) => false,
        }
    }

    pub fn said(&self, names: &mut Names) -> String {
        joined(&self.spans(names))
    }

    fn spans(&self, names: &mut Names) -> Vec<Span> {
        let (channel, from) = match self {
            Hold::Account(account) => return vec![Span::Strong((names.account)(*account))],
            Hold::Accounts(accounts) => {
                let named = accounts.iter().map(|account| (names.account)(*account));
                let named: Vec<String> = named.collect();
                return vec![Span::Strong(named.join(", "))];
            }
            Hold::Words(words) => return vec![Span::Strong(words.clone())],
            Hold::Message { channel, from } => (channel, from),
        };
        let message = match from {
            Some(from) => format!("{}’s answer", (names.account)(*from)),
            None => "a message".to_owned(),
        };
        match (names.place)(channel) {
            Some(place) => vec![Span::Quiet(format!("{message} in")), Span::Strong(place)],
            None => vec![Span::Quiet(message)],
        }
    }
}

impl Stood {
    /// `there` is who harness says is bound there, None until it has said it of this thing: a thing
    /// under way then stands as nothing, since that nobody is there is harness's to say.
    pub fn of(
        owner: Option<&Standing>,
        there: Option<&[&BoundConversation]>,
        turns: &Turns,
    ) -> Option<Stood> {
        let bound = there.unwrap_or_default();
        let over = owner.filter(|owner| owner.stage.is_over());
        if let Some(over) = over {
            return Some(by_its_program(over));
        }
        let at_work = bound.iter().filter(|row| row.asking != Asking::Idle);
        if let Some(row) = at_work.max_by_key(|row| row.last_time) {
            return Some(Stood {
                stands: Stands::Working {
                    agent: row.agent,
                    doing: doing(row, turns),
                },
                since: row.last_time,
            });
        }
        let owner = owner?;
        let harness_has_yet_to_say = there.is_none() && owner.stage == Stage::UnderWay;
        if harness_has_yet_to_say {
            return None;
        }
        let held_by_its_program = matches!(owner.stage, Stage::Waiting { .. });
        let waiting = (bound.iter())
            .filter_map(|row| Some((row, row.waiting.as_ref()?)))
            .filter(|_| !held_by_its_program)
            .max_by_key(|(row, _)| row.last_time);
        Some(match waiting {
            Some((row, wait)) => Stood {
                stands: Stands::Held(Hold::of(wait)),
                since: row.last_time,
            },
            None => by_its_program(owner),
        })
    }

    pub fn waits_on(&self, account: u64) -> bool {
        matches!(&self.stands, Stands::Held(hold) if hold.is_on(account))
    }
}

fn by_its_program(standing: &Standing) -> Stood {
    let stands = match &standing.stage {
        Stage::Unstarted { word } => Stands::Said {
            word: word.clone(),
            tone: Tone::Quiet,
        },
        Stage::UnderWay => Stands::Stopped,
        Stage::Waiting { on } => Stands::Held(Hold::by(on)),
        Stage::Over { word, tone } => Stands::Said {
            word: word.clone(),
            tone: *tone,
        },
    };
    Stood {
        stands,
        since: standing.since,
    }
}

/// What the agent of a conversation at work is doing, as a line says it: the tool with no count.
pub fn doing(row: &BoundConversation, turns: &Turns) -> String {
    let turn = turns.of(row.conversation);
    let state = match turn {
        Some(_) => ActivityState::Tools,
        None => ActivityState::Preparing,
    };
    match Doing::of(&state, turn) {
        Doing::Tool { words, .. } => words,
        other => other.words(),
    }
}

/// Words of a standing's line and how they are read.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Span {
    /// What the line is about.
    Strong(String),
    /// What only joins it.
    Quiet(String),
    /// An agent's name and work, in the agent colour.
    Agent(String),
}

impl Span {
    fn text(&self) -> &str {
        match self {
            Span::Strong(text) | Span::Quiet(text) | Span::Agent(text) => text,
        }
    }
}

fn joined(spans: &[Span]) -> String {
    let words: Vec<&str> = spans.iter().map(Span::text).collect();
    words.join(" ")
}

/// What stands before a line's words.
#[derive(Clone, Debug, PartialEq)]
enum Lead {
    /// The face of the agent at work.
    Face(Wearer),
    /// A dot in this tone.
    Dot(design::Tone),
}

/// One standing as a line: its face or dot, its words and how long ago it moved.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    lead: Lead,
    spans: Vec<Span>,
    ago: Option<String>,
}

impl Line {
    /// `face` answers the face of the agent at work, as the view that draws the line knows it.
    pub fn of(
        stood: &Stood,
        names: &mut Names,
        face: impl FnOnce(u64) -> Wearer,
        now: Option<u64>,
    ) -> Line {
        let (lead, spans) = match &stood.stands {
            Stands::Working { agent, doing } => {
                let name = (names.account)(*agent);
                let said = Span::Agent(format!("{name} · {doing}"));
                (Lead::Face(face(*agent)), vec![said])
            }
            Stands::Held(hold) => {
                let mut spans = vec![Span::Strong("Waiting on".into())];
                spans.extend(hold.spans(names));
                (Lead::Dot(design::Tone::Warning), spans)
            }
            Stands::Stopped => {
                let spans = vec![
                    Span::Strong("Stopped".into()),
                    Span::Quiet("Nothing says what this waits on.".into()),
                ];
                (Lead::Dot(design::Tone::Quiet), spans)
            }
            Stands::Said { word, tone } => {
                let spans = vec![Span::Strong(word.clone())];
                (Lead::Dot(dot(*tone)), spans)
            }
        };
        Line {
            lead,
            spans,
            ago: now.map(|now| design::ago(now, stood.since)),
        }
    }

    pub fn words(&self) -> String {
        joined(&self.spans)
    }

    pub fn stands_as(&self, other: &Line) -> bool {
        match (&self.lead, &other.lead) {
            (Lead::Face(_), Lead::Face(_)) => true,
            (Lead::Dot(tone), Lead::Dot(others)) => {
                let same_word = self.spans.first() == other.spans.first();
                tone == others && same_word
            }
            _ => false,
        }
    }

    pub fn tone(&self, theme: &Theme) -> Hsla {
        match self.lead {
            Lead::Face(_) => theme.agent,
            Lead::Dot(tone) => tone.colour(theme),
        }
    }
}

fn dot(tone: Tone) -> design::Tone {
    match tone {
        Tone::Quiet => design::Tone::Quiet,
        Tone::Good => design::Tone::Good,
        Tone::Warning => design::Tone::Warning,
        Tone::Danger => design::Tone::Danger,
    }
}

/// A line drawn over the width it is given: its words, then `title` cut short, then how long ago.
pub fn line(
    id: impl Into<ElementId>,
    line: &Line,
    title: Option<&str>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let at_work = matches!(line.lead, Lead::Face(_));
    drawn(id, line, title, at_work, theme, ladder)
}

pub fn line_at_rest(
    id: impl Into<ElementId>,
    line: &Line,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    drawn(id, line, None, false, theme, ladder)
}

fn drawn(
    id: impl Into<ElementId>,
    line: &Line,
    title: Option<&str>,
    moves: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let lead = match &line.lead {
        Lead::Face(agent) => {
            design::face(agent.clone(), ladder.avatar_inline, theme).into_any_element()
        }
        Lead::Dot(tone) => design::dot(*tone, theme).into_any_element(),
    };
    let words = line.spans.iter().map(|span| {
        let ink = match span {
            Span::Strong(_) => theme.foreground,
            Span::Quiet(_) => theme.muted,
            Span::Agent(_) => theme.agent,
        };
        div()
            .min_w_0()
            .truncate()
            .text_color(ink)
            .child(span.text().to_owned())
    });
    let said = div()
        .min_w_0()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .children(words)
        .children(moves.then(|| design::dots_toned("at-work", "Working", theme.agent)));
    let title = div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_color(theme.muted)
        .children(title.map(str::to_owned));
    let ago = line.ago.clone().map(|ago| {
        div()
            .flex_none()
            .whitespace_nowrap()
            .text_color(theme.muted)
            .child(ago)
    });
    div()
        .id(id)
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .text_type(ladder.secondary)
        .child(lead)
        .child(said)
        .child(title)
        .children(ago)
}
