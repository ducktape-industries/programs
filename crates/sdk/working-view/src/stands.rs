//! How the thing a duck:// link names stands, composed once for every view that draws it: over in
//! its program's word, else the agent at work there, else what holds it, else that nothing says so.
use harness_contract::{ActivityState, Asking, BoundConversation, WaitFor};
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
    /// A message in a channel or place, as harness names it, from this account if one is named.
    Message {
        channel: String,
        from: Option<u64>,
    },
    /// This block, said as the time it comes.
    Block(u64),
    /// What this duck:// link names, said as its program labels it.
    Link(String),
    Pod(String),
    Push {
        repo: String,
        branch: String,
    },
    File(String),
    Checks {
        repo: String,
        check: Option<String>,
    },
    /// What it is, in its program's words.
    Words(String),
}

/// How a thing stands and the time (ms) it last moved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stood {
    pub stands: Stands,
    pub since: u64,
}

/// What a standing is said by: the names of accounts and channels, and what its waits need.
pub struct Names<'a> {
    pub account: &'a mut dyn FnMut(u64) -> String,
    pub place: &'a dyn Fn(&str) -> Option<String>,
    pub waits: &'a Waits,
}

impl Hold {
    pub fn of(wait: &WaitFor, chain: &str) -> Hold {
        match wait {
            WaitFor::Message { channel, from, .. } => Hold::Message {
                channel: channel.clone(),
                from: *from,
            },
            WaitFor::Height { height } => Hold::Block(*height),
            WaitFor::Pod { name } => Hold::Pod(name.clone()),
            WaitFor::Change { repo, n } | WaitFor::Settled { repo, n, .. } => {
                let path = forge_contract::change_path(repo, *n);
                let tail: Vec<&str> = path.iter().map(String::as_str).collect();
                match ducklink::mint(chain, forge_contract::PROGRAM, &tail) {
                    Some(link) => Hold::Link(link),
                    None => Hold::Words(format!("{repo} #{n}")),
                }
            }
            WaitFor::Ref { repo, reference } => {
                let branch = reference.strip_prefix("refs/heads/").unwrap_or(reference);
                Hold::Push {
                    repo: repo.clone(),
                    branch: branch.to_owned(),
                }
            }
            WaitFor::File { path } => {
                let name = path.rsplit('/').find(|segment| !segment.is_empty());
                Hold::File(name.unwrap_or(path).to_owned())
            }
            WaitFor::Status { repo, context, .. } => Hold::Checks {
                repo: repo.clone(),
                check: context.clone(),
            },
            WaitFor::Work { program, about } => Hold::of_work(program, about.as_deref()),
        }
    }

    pub fn of_work(program: &str, about: Option<&str>) -> Hold {
        match about {
            Some(link) => Hold::Link(link.to_owned()),
            None => Hold::Words(program.rsplit('/').next().unwrap_or(program).to_owned()),
        }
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
            Hold::Message { from, .. } => from.iter().copied().collect(),
            Hold::Block(_)
            | Hold::Link(_)
            | Hold::Pod(_)
            | Hold::Push { .. }
            | Hold::File(_)
            | Hold::Checks { .. }
            | Hold::Words(_) => Vec::new(),
        }
    }

    pub fn is_on(&self, account: u64) -> bool {
        self.accounts().contains(&account)
    }

    pub fn said(&self, names: &mut Names) -> String {
        let spans = joined(self.spans(names).iter().map(Span::text));
        says!(format!("{} {spans}", self.joins()), spans)
    }

    fn joins(&self) -> &'static str {
        match self {
            Hold::Block(_) => "until",
            _ => "on",
        }
    }

    fn worded(&self) -> Option<String> {
        Some(match self {
            Hold::Pod(name) => says!(format!("the pod {name}"), format!("{name} 파드")),
            Hold::Push { repo, branch } => says!(
                format!("a push to {branch} in {repo}"),
                format!("{repo}의 {branch}에 푸시")
            ),
            Hold::File(name) => says!(format!("a change to {name}"), format!("{name} 변경")),
            Hold::Checks {
                repo,
                check: Some(check),
            } => says!(
                format!("the check {check} in {repo}"),
                format!("{repo}의 {check} 검사")
            ),
            Hold::Checks { repo, check: None } => {
                says!(format!("the checks in {repo}"), format!("{repo}의 검사"))
            }
            Hold::Words(words) => words.clone(),
            _ => return None,
        })
    }

    fn spans(&self, names: &mut Names) -> Vec<Span> {
        if let Some(words) = self.worded() {
            return vec![Span::Strong(words)];
        }
        let (channel, from) = match self {
            Hold::Account(account) => return vec![Span::Strong((names.account)(*account))],
            Hold::Accounts(accounts) => {
                let named = accounts.iter().map(|account| (names.account)(*account));
                let named: Vec<String> = named.collect();
                return vec![Span::Strong(named.join(", "))];
            }
            Hold::Block(block) => return vec![Span::Strong(names.waits.time_of(*block))],
            Hold::Link(link) => return vec![Span::Strong(names.waits.called(link))],
            Hold::Message { channel, from } => (channel, from),
            _ => return Vec::new(),
        };
        let message = match from {
            Some(from) => says!(
                format!("{}’s answer", (names.account)(*from)),
                format!("{}의 답", (names.account)(*from))
            ),
            None => says!("a message", "메시지").to_owned(),
        };
        match (names.place)(channel) {
            Some(place) => vec![
                Span::Quiet(says!(format!("{message} in"), format!("{message} ·"))),
                Span::Strong(place),
            ],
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
        chain: &str,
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
                    conversation: row.conversation,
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
                stands: Stands::Held(Hold::of(wait, chain)),
                since: row.last_time,
            },
            None => by_its_program(owner),
        })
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
        since: standing.since,
    }
}

/// What the agent of a conversation at work is doing, as a line says it: the tool with no count.
pub fn doing(row: &BoundConversation, turns: &Turns) -> Doing {
    let turn = turns.of(row.conversation);
    let state = match turn {
        Some(_) => ActivityState::Tools,
        None => ActivityState::Preparing,
    };
    Doing::of(&state, turn)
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
    fn held(hold: &Hold) -> State {
        match hold {
            Hold::Block(_) => State::WaitingUntil,
            _ => State::WaitingOn,
        }
    }

    fn word(&self) -> Option<&str> {
        Some(match self {
            State::Working => return None,
            State::WaitingOn => says!("Waiting on", "기다리는 중:"),
            State::WaitingUntil => says!("Waiting until", "기다리는 중:"),
            State::Stopped => says!("Stopped", "멈춤"),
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
    /// An agent's name and work, in the agent colour.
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
            Span::Agent(_) => theme.agent,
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
                (Lead::Dot(tone), State::held(hold), hold.spans(names))
            }
            Stands::Stopped => {
                let why = says!(
                    "Nothing says what this waits on.",
                    "무엇을 기다리는지 알 수 없습니다."
                );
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
        match (&self.lead, &other.lead) {
            (Lead::Face(_), Lead::Face(_)) => true,
            (Lead::Dot(tone), Lead::Dot(others)) => tone == others && self.state == other.state,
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
        .children(
            moves.then(|| design::dots_toned("at-work", says!("Working", "작업 중"), theme.agent)),
        );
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
