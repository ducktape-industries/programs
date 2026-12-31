//! Who is writing or thinking in a conversation and beside which message: where the mark of each agent
//! at work there, as `agents` says it, stands in a pane, what its turn is doing, and its face.

#[macro_use(say)]
extern crate view as _;

#[cfg(test)]
mod tests;

pub mod asks;
mod at_work;
pub use at_work::{AtWork, Busy, On, Work};
pub mod day;
mod given;
pub use given::{Given, GivenHere, follow_given};
mod heard;
pub use heard::{Heard, Hears, hear};
mod kinds;
pub use kinds::{Kind, Kinds};
pub mod lists;
mod picture;
mod session;
pub use session::session_line;
mod stands;
pub mod steps;
pub mod story;
pub use stands::{Hold, Line, Names, Stands, Stood, doing, line, line_at_rest};
mod there;
pub use there::{There, there};
mod does;
use does::Does;
pub use does::Unanswered;
mod waits;
pub use waits::{SaysWaits, Waits, follow_owners, follow_waits, session_owners};

/// What a row is called to a screen reader: its title, or, while the row is blank because its title
/// is still read, that it is.
pub fn aloud(title: &str) -> String {
    match title.trim().is_empty() {
        true => say!(still_being_read).to_owned(),
        false => title.to_owned(),
    }
}

use std::collections::{BTreeMap, BTreeSet};

use agents_trait::{ActivityState, Now, ToolKind, Turn, Work as Mark};
use view::design::{Ladder, Moved, Moves};
use view::prelude::*;
use view::{Div, ElementId, Rems, Stateful};

/// What an agent is doing where its mark stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doing {
    /// Asking its model.
    Thinking,
    /// Asking its model, whose provider no AI account takes a call of now.
    Unanswered,
    /// Asked, while the computer of its own it works on has not taken the turn: that one's name, where no
    /// other may take it.
    Reaching { computer: Option<String> },
    /// Running a tool: the one it called last in words, by kind and by the icon it says for itself, and how many tools the turn has called.
    Tool {
        words: String,
        nth: u64,
        kind: Option<ToolKind>,
        icon: Option<String>,
    },
    /// Writing a post.
    Writing,
    /// Waiting for work one of its calls started.
    Waiting,
    /// Asking its model again after a failed ask.
    Retrying,
    /// Stopped on a failure nothing retries.
    Stopped,
    /// Holding a message said here while its turn elsewhere runs.
    Held,
}

impl Doing {
    pub fn of(state: &ActivityState, turn: Option<&Turn>) -> Doing {
        match state {
            ActivityState::Preparing => match turn.filter(|turn| turn.is_on_its_way) {
                Some(turn) => Doing::Reaching {
                    computer: turn.computer.clone(),
                },
                None => Doing::Thinking,
            },
            ActivityState::Other(_) => Doing::Thinking,
            ActivityState::Tools => Doing::Tool {
                words: turn.map_or_else(String::new, |turn| turn.latest.clone()),
                nth: turn.map_or(0, |turn| turn.tools),
                kind: turn.and_then(|turn| turn.kind),
                icon: turn.and_then(|turn| turn.icon.clone()),
            },
            ActivityState::Answering => Doing::Writing,
            ActivityState::Waiting => Doing::Waiting,
            ActivityState::Retrying => Doing::Retrying,
            ActivityState::Stopped => Doing::Stopped,
            ActivityState::Held => Doing::Held,
        }
    }

    /// What a turn at work does where no mark says its state.
    pub fn at_work(turn: Option<&Turn>) -> Doing {
        let state = match turn {
            Some(turn) if !turn.is_on_its_way => ActivityState::Tools,
            Some(_) | None => ActivityState::Preparing,
        };
        Doing::of(&state, turn)
    }

    pub fn words(&self) -> String {
        match self {
            Doing::Thinking => say!(thinking).into(),
            Doing::Unanswered => say!(waiting_for_ai_account).into(),
            Doing::Reaching { computer: None } => say!(reaching_its_computer).into(),
            Doing::Reaching {
                computer: Some(computer),
            } => say!(waiting_for_its_computer, computer),
            Doing::Tool { nth: 0, .. } => self.act(),
            Doing::Tool { nth, .. } => say!(act_tool_nth, act = self.act(), nth),
            Doing::Writing => say!(writing).into(),
            Doing::Waiting => say!(waiting).into(),
            Doing::Retrying => say!(retrying).into(),
            Doing::Stopped => say!(stopped_in_text).into(),
            Doing::Held => say!(received_waiting_its_turn).into(),
        }
    }

    /// Its words with no count beside them.
    pub fn act(&self) -> String {
        match self {
            Doing::Tool { words, .. } if words.is_empty() => say!(running_tool).to_owned(),
            Doing::Tool { words, .. } => words.clone(),
            other => other.words(),
        }
    }

    pub fn under_way(&self) -> bool {
        !matches!(self, Doing::Stopped | Doing::Unanswered)
    }

    pub fn kind(&self) -> Option<ToolKind> {
        match self {
            Doing::Tool { kind, .. } => *kind,
            Doing::Writing => Some(ToolKind::Writes),
            _ => None,
        }
    }

    /// The icon its tool says for itself.
    pub fn icon(&self) -> Option<&str> {
        match self {
            Doing::Tool { icon, .. } => icon.as_deref(),
            _ => None,
        }
    }

    pub fn drawn_as(&self) -> &str {
        let by_kind = match self {
            Doing::Thinking | Doing::Unanswered | Doing::Reaching { .. } => "brain",
            _ => kind_drawn_as(self.kind()),
        };
        self.icon().unwrap_or(by_kind)
    }
}

pub fn kind_drawn_as(kind: Option<ToolKind>) -> &'static str {
    match kind {
        Some(ToolKind::Looks) => "search",
        Some(ToolKind::Writes) => "pencil",
        Some(ToolKind::Runs | ToolKind::Other(_)) | None => "square-terminal",
    }
}

/// What each conversation a pane has a mark of does now, and why no AI account answers it where none
/// does: one question for them all, kept current.
#[derive(Default)]
pub struct Turns {
    asked: Vec<u64>,
    does: Reread<Vec<Does>>,
    heard: BTreeMap<u64, Doing>,
    said: Moves<String, String>,
}

impl Turns {
    fn does(&self, conversation: u64) -> Option<&Does> {
        let mut does = self.does.ready()?.iter();
        does.find(|one| one.now.conversation == conversation)
    }

    pub fn of(&self, conversation: u64) -> Option<&Now> {
        Some(&self.does(conversation)?.now)
    }

    /// The conversations whose reply is being said (`Heard::being_said`), or was and stands as words that
    /// are no message yet: an account answers those, and the chain learns that and what their agents write
    /// only as a reply lands.
    pub fn hears(&mut self, heard: BTreeMap<u64, Doing>) {
        self.heard = heard;
    }

    /// Why no AI account answers what this conversation asks, where none does.
    pub fn unanswered(&self, conversation: u64) -> Option<&Unanswered> {
        if self.heard.contains_key(&conversation) {
            return None;
        }
        self.does(conversation)?.unanswered.as_ref()
    }

    /// When this conversation last moved, in ms: at work by its turn, else as it came to rest.
    pub fn moved(&self, work: &Mark) -> Option<u64> {
        match work.is_at_work {
            true => self.of(work.conversation)?.moved,
            false => work.rests_since,
        }
    }

    /// Whether the post its agent writes goes where this mark stands.
    pub fn writes(&self, mark: &Mark) -> bool {
        let now = self.of(mark.conversation);
        let writes_at = now.and_then(|now| now.writes_at.as_ref());
        writes_at.is_some() && writes_at == mark.at.as_ref()
    }

    /// What the agent of this mark is doing where the mark stands.
    pub fn doing(&self, mark: &Mark) -> Doing {
        if mark.is_held {
            return Doing::Held;
        }
        if self.writes(mark) {
            return Doing::Writing;
        }
        let now = self.of(mark.conversation);
        let does = now.and_then(|now| now.does);
        let does = does.unwrap_or(ActivityState::Preparing);
        let turn = now.and_then(|now| now.turn.as_ref());
        let asks_its_model = matches!(does, ActivityState::Preparing | ActivityState::Retrying);
        if !asks_its_model {
            return Doing::of(&does, turn);
        }
        if let Some(heard) = self.heard.get(&mark.conversation) {
            return heard.clone();
        }
        match self.unanswered(mark.conversation) {
            Some(_) => Doing::Unanswered,
            None => Doing::of(&does, turn),
        }
    }

    /// What an agent known only to be at work is doing: the tool its turn called last, else asking
    /// its model.
    pub fn doing_at_work(&self, conversation: u64) -> Doing {
        if self.unanswered(conversation).is_some() {
            return Doing::Unanswered;
        }
        let now = self.of(conversation);
        Doing::at_work(now.and_then(|now| now.turn.as_ref()))
    }
}

impl std::fmt::Debug for Turns {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Turns")
            .field("asked", &self.asked)
            .field("does", &self.does)
            .finish()
    }
}

/// Ask for the turns of exactly `working`, the conversations the view has marks of. `shows` is what the view draws from them: a turn that moves it notifies, any other is only kept.
pub fn follow<V: 'static, S: PartialEq + 'static>(
    view: &mut V,
    at: fn(&mut V) -> &mut Turns,
    shows: fn(&V) -> S,
    working: impl IntoIterator<Item = u64>,
    cx: &mut Context<V>,
) {
    let asked: Vec<u64> = (working.into_iter().collect::<BTreeSet<u64>>())
        .into_iter()
        .collect();
    let turns = at(view);
    if turns.asked == asked {
        return;
    }
    if asked.is_empty() {
        *turns = Turns::default();
        return;
    }
    turns.asked = asked;
    read(view, at, shows, cx);
}

fn read<V: 'static, S: PartialEq + 'static>(
    view: &mut V,
    at: fn(&mut V) -> &mut Turns,
    shows: fn(&V) -> S,
    cx: &mut Context<V>,
) {
    cx.reread_showing(
        view,
        move |view| &mut at(view).does,
        shows,
        move |view, reading| does::does(reading.host(), at(view).asked.clone()),
        move |view, cx| read(view, at, shows, cx),
    );
}

/// The link of one agent's conversation by its number under `agents`, the program that runs it, which
/// that program's screen opens.
pub fn work_link(chain: &str, agents: &str, agent: u64, conversation: u64) -> Option<String> {
    let [agent, number] = agents_trait::link::path(agent, conversation);
    ducklink::mint(chain, agents, &[agent.as_str(), number.as_str()])
}

/// Where a mark stands in one pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// Beside the message at this seq.
    Beside(u64),
    /// After the pane's last message.
    End,
}

/// Where `work` stands in a pane: the conversation's own list (`thread_pane` None), where a mark
/// stands beside the message it answers when `drawn` holds it and at the end otherwise, or one
/// thread open in a pane of its own, which shows only the marks answering that thread, at its end.
pub fn spot(work: &Mark, thread_pane: Option<u64>, drawn: impl Fn(u64) -> bool) -> Option<Spot> {
    match (thread_pane, work.thread()) {
        (Some(open), Some(root)) if open == root => Some(Spot::End),
        (Some(_), _) => None,
        (None, Some(root)) if drawn(root) => Some(Spot::Beside(root)),
        (None, _) => Some(Spot::End),
    }
}

pub fn mark_key(work: &Mark) -> String {
    let at = work.at.as_ref();
    let at = at.map(|at| format!("{} {}", at.resource.key(), at.anchor_key()));
    format!("{}-{}", work.conversation, at.unwrap_or_default())
}

/// One mark as a pane draws it: which it is, whose, what it is doing and the
/// words that stood there before, with how often they have changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub key: String,
    pub conversation: u64,
    pub agent: u64,
    pub name: String,
    pub doing: Doing,
    before: Option<Moved<String>>,
}

impl Shown {
    pub fn of(work: &Mark, turns: &Turns, name: String, cx: &App) -> Shown {
        let doing = turns.doing(work);
        Self::saying(work, doing, name, &turns.said, cx)
    }

    /// One whose turn was asked for beside it, `said` what every mark of the pane said last.
    pub fn saying(
        work: &Mark,
        doing: Doing,
        name: String,
        said: &Moves<String, String>,
        cx: &App,
    ) -> Shown {
        let key = mark_key(work);
        let before = said.row(key.clone(), doing.words(), cx);
        Shown {
            key,
            conversation: work.conversation,
            agent: work.agent,
            name,
            doing,
            before,
        }
    }

    pub fn said(&self) -> String {
        format!("{} · {}", self.name, self.doing.words())
    }

    pub fn reads(&self) -> bool {
        self.doing.kind() == Some(ToolKind::Looks)
    }
}

fn line_of(shown: &Shown, said: Stateful<Div>) -> Div {
    let before = (shown.before.clone()).map(|moved| (moved.from.into(), moved.times));
    design::rolled_line(said, before, 0)
}

const OVER_A_MARKS_WORDS: Rems = design::space::HAIR;

/// How tall a [`mark`] is, for a line that keeps its room once it is gone.
pub fn height_of_a_mark(ladder: &Ladder) -> Rems {
    OVER_A_MARKS_WORDS + ladder.secondary.line_h() + OVER_A_MARKS_WORDS
}

/// It goes at once, since what takes its place stands there already. One that stopped is red, for it
/// goes on only once somebody acts.
pub fn mark(
    id: impl Into<ElementId>,
    shown: &Shown,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let said = div()
        .id(SharedString::from(format!("{}-said", shown.key)))
        .min_w_0()
        .child(shown.doing.words());
    let said = match shown.doing.under_way() {
        true => design::gleams(said, theme.highlight, theme),
        false => said,
    };
    let (ink, ground) = match shown.doing {
        Doing::Stopped => (theme.danger, theme.danger_soft),
        _ => (theme.highlight, theme.highlight_soft),
    };
    div()
        .id(id)
        .motion(design::arrives())
        .flex()
        .max_w_full()
        .items_center()
        .gap(design::space::XXS)
        .px(design::space::SM)
        .py(OVER_A_MARKS_WORDS)
        .rounded(design::space::MD)
        .bg(ground)
        .text_color(ink)
        .text_type(ladder.secondary)
        .aria_label(shown.said())
        .child(div().flex_none().child(format!("{} ·", shown.name)))
        .children(
            shown
                .doing
                .kind()
                .and_then(|kind| picture::of(kind, ladder.secondary.size, theme)),
        )
        .child(line_of(shown, said))
}

pub fn under(
    id: impl Into<ElementId>,
    faces: impl IntoIterator<Item = impl IntoElement>,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_wrap()
        .gap(design::space::XXS)
        .children(faces)
}

view::sentences!();
