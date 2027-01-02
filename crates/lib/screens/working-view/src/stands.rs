//! How the thing a duck:// link names stands, composed once for every view that draws it: over in
//! its program's word, else the agent at work there, else what holds it, else that nothing says so.
use agents_trait::Work as There;
use store::standings::{On, Stage, Standing, Tone};
use view::design::Ladder;
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, ElementId, Rems, Stateful, relative};

use crate::{Doing, Turns, Waits};

/// How a thing stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stands {
    /// This agent is at work there, in this conversation of its own, doing this.
    Working {
        agent: u64,
        conversation: u64,
        doing: Doing,
    },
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
    /// What this duck:// link names, said as its program labels it.
    Link(String),
    /// What it is, in its program's words.
    Words(String),
    /// An agent's booked wake in Unix milliseconds.
    Until(u64),
}

/// How a thing stands and the time (ms) it last moved, none while that is still read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stood {
    pub stands: Stands,
    pub since: Option<u64>,
}

/// What a standing is said by: the names of accounts, and what its waits need.
pub struct Names<'a> {
    pub account: &'a mut dyn FnMut(u64) -> String,
    pub waits: &'a Waits,
}

fn booked_time(at: u64, beside: Option<u64>) -> String {
    if !(at / 1_000).is_multiple_of(60) {
        return design::date(at);
    }
    match beside {
        Some(start) => design::moment(at, start),
        None => format!("{} {}", design::day(at), design::clock(at)),
    }
}

impl Hold {
    pub fn of_work(work: &There) -> Option<Hold> {
        let on = work.waits_on.as_ref()?;
        Some(match (on, work.booked_for.0) {
            (On::Words(_), Some(time)) => Hold::Until(time),
            _ => Hold::by(on),
        })
    }

    pub fn by(on: &On) -> Hold {
        match on {
            On::Account(account) => Hold::Account(*account),
            On::Words(words) => Hold::Words(words.clone()),
            On::Accounts(accounts) => Hold::Accounts(accounts.clone()),
            On::Link(link) => Hold::Link(link.clone()),
        }
    }

    pub fn accounts(&self) -> Vec<u64> {
        match self {
            Hold::Account(account) => vec![*account],
            Hold::Accounts(accounts) => accounts.clone(),
            Hold::Link(_) | Hold::Words(_) | Hold::Until(_) => Vec::new(),
        }
    }

    pub fn is_on(&self, account: u64) -> bool {
        self.accounts().contains(&account)
    }

    pub fn waiting_until(&self, beside: Option<u64>) -> Option<String> {
        let Hold::Until(at) = self else {
            return None;
        };
        Some(say!(waiting_until_time, time = booked_time(*at, beside)))
    }

    pub fn said(&self, names: &mut Names) -> String {
        let what = self.called(names);
        match self {
            Hold::Until(_) => say!(until_time, time = what),
            _ => say!(on_what, what),
        }
    }

    fn called(&self, names: &mut Names) -> String {
        match self {
            Hold::Account(account) => (names.account)(*account),
            Hold::Accounts(accounts) => {
                let named = accounts.iter().map(|account| (names.account)(*account));
                named.collect::<Vec<_>>().join(", ")
            }
            Hold::Link(link) => names.waits.called(link),
            Hold::Words(words) => words.clone(),
            Hold::Until(at) => booked_time(*at, None),
        }
    }
}

impl Stood {
    /// `there` is who `agents` says is there, None until it has said it of this thing: a thing under
    /// way then stands as nothing, since that nobody is there is for `agents` to say.
    pub fn of(owner: Option<&Standing>, there: Option<&[&There]>, turns: &Turns) -> Option<Stood> {
        let stood = Self::sessions(owner, there, turns)?;
        let active = matches!(stood.stands, Stands::Working { .. });
        (owner.is_some() || active).then_some(stood)
    }

    /// An agent's own record also knows its explicit waits outside a thing. It never
    /// infers a stop without a program saying the work is under way.
    pub fn sessions(
        owner: Option<&Standing>,
        there: Option<&[&There]>,
        turns: &Turns,
    ) -> Option<Stood> {
        let known = there.unwrap_or_default();
        let over = owner.filter(|owner| owner.stage.is_over());
        if let Some(over) = over {
            return Some(by_its_program(over));
        }
        let at_work = known.iter().filter(|row| row.is_at_work);
        if let Some(row) = at_work.max_by_key(|row| turns.moved(row)) {
            return Some(Stood {
                stands: Stands::Working {
                    agent: row.agent,
                    conversation: row.conversation,
                    doing: doing(row, turns),
                },
                since: turns.moved(row),
            });
        }
        let waiting = known
            .iter()
            .filter(|row| row.waits_on.is_some())
            .max_by_key(|row| turns.moved(row))
            .and_then(|row| Some((Hold::of_work(row)?, (), turns.moved(row))));
        Self::at_rest(owner, there.is_some(), waiting).map(|(stood, _)| stood)
    }

    /// With nobody at work, the program's own wait outranks any of the agents'.
    /// Return which session supplied the wait, if one did. `known` is false while it is not yet
    /// read who is at the thing, and nothing says it stopped until then.
    pub fn at_rest<T>(
        owner: Option<&Standing>,
        known: bool,
        waiting: Option<(Hold, T, Option<u64>)>,
    ) -> Option<(Stood, Option<T>)> {
        match owner.map(|owner| &owner.stage) {
            Some(Stage::Waiting { .. } | Stage::Over { .. }) => {}
            Some(Stage::UnderWay) if !known => return None,
            _ => {
                if let Some((hold, source, since)) = waiting {
                    return Some((
                        Stood {
                            stands: Stands::Held(hold),
                            since,
                        },
                        Some(source),
                    ));
                }
            }
        }
        Some((by_its_program(owner?), None))
    }

    pub fn hold(&self) -> Option<&Hold> {
        match &self.stands {
            Stands::Held(hold) => Some(hold),
            Stands::Working { .. } | Stands::Stopped | Stands::Said { .. } => None,
        }
    }

    pub fn waits_on(&self, account: u64) -> bool {
        self.hold().is_some_and(|hold| hold.is_on(account))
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
        since: Some(standing.since),
    }
}

/// What the agent of a conversation at work is doing, as a line says it: the tool with no count.
pub fn doing(row: &There, turns: &Turns) -> Doing {
    turns.doing_at_work(row.conversation)
}

/// How a line's thing stands, beside who works there or what holds it: the word a line never cuts,
/// and what tells a move from the same standing said anew.
#[derive(Clone, Debug, PartialEq, Eq)]
enum State {
    Working,
    WaitingOn,
    WaitingUntil,
    Stopped,
    /// In its program's word.
    Said(String),
}

impl State {
    fn word(&self) -> Option<&str> {
        Some(match self {
            State::Working => return None,
            State::WaitingOn => say!(waiting_on),
            State::WaitingUntil => say!(waiting_until),
            State::Stopped => say!(stopped),
            State::Said(word) => word,
        })
    }
}

/// Words of a standing's line beside its state, and how they are read.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Span {
    /// What the line is about.
    Strong(String),
    /// What only joins it.
    Quiet(String),
    /// An agent's name and work, in the Highlight.
    Agent(String),
}

impl Span {
    fn text(&self) -> &str {
        match self {
            Span::Strong(text) | Span::Quiet(text) | Span::Agent(text) => text,
        }
    }

    fn ink(&self, theme: &Theme) -> Hsla {
        match self {
            Span::Strong(_) => theme.foreground,
            Span::Quiet(_) => theme.muted,
            Span::Agent(_) => theme.highlight,
        }
    }
}

fn joined<'a>(words: impl Iterator<Item = &'a str>) -> String {
    words.collect::<Vec<_>>().join(" ")
}

/// What stands before a line's words.
#[derive(Clone, Debug, PartialEq)]
enum Lead {
    /// The face of the agent at work.
    Face(Wearer),
    /// A dot in this tone.
    Dot(design::Tone),
}

/// One standing as a line: its face or dot, its state, what it says beside that and how long ago it
/// moved.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    lead: Lead,
    state: State,
    spans: Vec<Span>,
    since: Option<u64>,
}

impl Line {
    /// `face` answers the face of the agent at work, as the view that draws the line knows it;
    /// `since` is when it moved, where the line says how long ago that was.
    pub fn of(
        stood: &Stood,
        names: &mut Names,
        face: impl FnOnce(u64) -> Wearer,
        since: Option<u64>,
    ) -> Line {
        let (lead, state, spans) = match &stood.stands {
            Stands::Working { agent, doing, .. } => {
                let name = (names.account)(*agent);
                let said = Span::Agent(format!("{name} · {}", doing.act()));
                (Lead::Face(face(*agent)), State::Working, vec![said])
            }
            Stands::Held(hold) => {
                let tone = design::Tone::Warning;
                let on = vec![Span::Strong(hold.called(names))];
                let state = match hold {
                    Hold::Until(_) => State::WaitingUntil,
                    _ => State::WaitingOn,
                };
                (Lead::Dot(tone), state, on)
            }
            Stands::Stopped => {
                let why = say!(nothing_says_what_this_waits);
                let spans = vec![Span::Quiet(why.to_owned())];
                (Lead::Dot(design::Tone::Quiet), State::Stopped, spans)
            }
            Stands::Said { word, tone } => {
                (Lead::Dot(dot(*tone)), State::Said(word.clone()), Vec::new())
            }
        };
        Line {
            lead,
            state,
            spans,
            since,
        }
    }

    pub fn words(&self) -> String {
        let beside = self.spans.iter().map(Span::text);
        joined(self.state.word().into_iter().chain(beside))
    }

    pub fn since(&self) -> Option<u64> {
        self.since
    }

    pub fn stands_as(&self, other: &Line) -> bool {
        let waiting = |state: &State| matches!(state, State::WaitingOn | State::WaitingUntil);
        let both_wait = waiting(&self.state) && waiting(&other.state);
        match (&self.lead, &other.lead) {
            (Lead::Face(_), Lead::Face(_)) => true,
            (Lead::Dot(tone), Lead::Dot(others)) => {
                tone == others && (both_wait || self.state == other.state)
            }
            _ => false,
        }
    }

    pub fn tone(&self, theme: &Theme) -> Hsla {
        match self.lead {
            Lead::Face(_) => theme.highlight,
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

const TITLE_KEEPS: f32 = 0.5;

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
    let word = |text: &str, ink: Hsla| {
        design::one_line(div().min_w_0(), ladder)
            .text_color(ink)
            .child(text.to_owned())
    };
    let state = (line.state.word()).map(|state| word(state, theme.foreground));
    let (state, alone) = match line.spans.is_empty() {
        true => (None, state),
        false => {
            let whole = state.map(|state| state.when(!ladder.narrow, Styled::flex_none));
            (whole, None)
        }
    };
    let row = |gap: Rems| design::wraps(div().flex().gap(gap), ladder).items_center();
    let said = row(design::space::XXS)
        .min_w_0()
        .children(alone)
        .children((line.spans.iter()).map(|span| word(span.text(), span.ink(theme))))
        .children(moves.then(|| design::dots_toned("at-work", say!(working), theme.highlight)));
    let title = title.map(|title| {
        div()
            .flex_1()
            .w(relative(TITLE_KEEPS))
            .text_color(theme.muted)
            .child(design::one_line(div(), ladder).child(title.to_owned()))
    });
    let after_the_state = design::beside(row(design::space::SM))
        .child(said)
        .children(title);
    let words = design::beside(row(design::space::XXS))
        .children(state)
        .child(after_the_state);
    let ago = line.since.map(|since| {
        div()
            .flex_none()
            .text_color(theme.muted)
            .child(design::aged("ago", since, design::ago))
    });
    row(design::space::SM)
        .id(id)
        .w_full()
        .min_w_0()
        .text_type(ladder.secondary)
        .child(lead)
        .child(words)
        .children(ago)
}
