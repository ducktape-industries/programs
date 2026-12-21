//! Who is writing or thinking in a conversation and beside which message: where each agent's
//! mark from harness's Marks stands in a pane, what its turn is doing, and its face.
#[cfg(test)]
mod tests;

mod stands;
pub use stands::{Hold, Line, Names, Stands, Stood, line};

use std::collections::BTreeSet;

use harness::{ActivityState, Mark, WorkingTurn};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, ElementId, Live, Stateful};

/// What an agent is doing where its mark stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doing {
    /// Asking its model.
    Thinking,
    /// Running a tool: the one it called last in words, and how many tools the turn has called.
    Tool { words: String, nth: u64 },
    /// Writing a post.
    Writing,
    /// Waiting for an event it set a wait for.
    Waiting,
    /// Asking its model again after a failed ask.
    Retrying,
    /// Stopped on a failure nothing retries.
    Stopped,
    /// Holding a message said here while its turn elsewhere runs.
    Held,
}

impl Doing {
    pub fn of(state: &ActivityState, turn: Option<&WorkingTurn>) -> Doing {
        match state {
            ActivityState::Preparing => Doing::Thinking,
            ActivityState::Tools => Doing::Tool {
                words: turn.map_or_else(|| "running a tool".into(), |turn| words_of(&turn.latest)),
                nth: turn.map_or(0, |turn| turn.tools),
            },
            ActivityState::Answering => Doing::Writing,
            ActivityState::Waiting => Doing::Waiting,
            ActivityState::Retrying => Doing::Retrying,
            ActivityState::Stopped => Doing::Stopped,
            ActivityState::Held => Doing::Held,
        }
    }

    pub fn words(&self) -> String {
        match self {
            Doing::Thinking => "thinking".into(),
            Doing::Tool { words, nth: 0 } => words.clone(),
            Doing::Tool { words, nth } => format!("{words} · tool {nth}"),
            Doing::Writing => "writing".into(),
            Doing::Waiting => "waiting".into(),
            Doing::Retrying => "retrying".into(),
            Doing::Stopped => "stopped".into(),
            Doing::Held => "received, waiting its turn".into(),
        }
    }

    pub fn under_way(&self) -> bool {
        !matches!(self, Doing::Stopped)
    }
}

fn words_of(tool: &str) -> String {
    tool_words(tool).map_or_else(|| tool.to_owned(), str::to_owned)
}

/// The words a person reads for the tools agents use most; any other tool reads as its name.
pub fn tool_words(name: &str) -> Option<&'static str> {
    let words = match name {
        "forge_grep" => "searching code",
        "forge_read" => "reading code",
        "forge_tree" | "forge_find" => "browsing code",
        "forge_log" => "reading code history",
        "forge_commit" => "committing code",
        "forge_change" | "forge_changes" => "reading a change",
        "forge_change_open" => "opening a change",
        "forge_change_comment" => "commenting on a change",
        "forge_merge" => "merging a change",
        "files_read" => "reading a file",
        "files_grep" => "searching files",
        "files_list" | "files_find" => "browsing files",
        "files_write" | "files_edit" => "writing a file",
        "chat_messages" | "chat_thread" | "chat_search" | "chat_channels" => "reading chat",
        "post" => "posting",
        "network_query" => "reading the network",
        "network_call" => "sending an op",
        "network_schema" => "reading a program's shape",
        "web_search" => "searching the web",
        "web_fetch" => "reading a web page",
        "wait_for" => "setting a wait",
        "gather" => "running tools together",
        "find_related_tasks" => "finding related tasks",
        build if build.starts_with("compute_run") => "running a build",
        _ => return None,
    };
    Some(words)
}

/// How far the turn of each conversation a pane's Marks hold has got: one question for them
/// all, which harness answers again on every block that moves it.
#[derive(Default)]
pub struct Turns {
    asked: Vec<u64>,
    answered: Live<Vec<WorkingTurn>>,
}

impl Turns {
    pub fn of(&self, conversation: u64) -> Option<&WorkingTurn> {
        let answered = self.answered.ready()?;
        answered
            .iter()
            .find(|turn| turn.conversation == conversation)
    }

    pub fn stands(&self) -> bool {
        self.answered.stands()
    }
}

impl std::fmt::Debug for Turns {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Turns")
            .field("asked", &self.asked)
            .field("answered", &self.answered)
            .finish()
    }
}

/// Ask for the turns of exactly `working`, the conversations the view's Marks page holds.
pub fn follow<V: 'static>(
    view: &mut V,
    at: fn(&mut V) -> &mut Turns,
    working: impl IntoIterator<Item = u64>,
    cx: &mut Context<V>,
) {
    let asked: Vec<u64> = (working.into_iter().collect::<BTreeSet<u64>>())
        .into_iter()
        .collect();
    let turns = at(view);
    if asked.is_empty() {
        *turns = Turns::default();
        return;
    }
    turns.asked = asked.clone();
    cx.live(
        view,
        move |view| &mut at(view).answered,
        harness::ask::WorkingTurns {
            conversations: asked,
        },
        Some,
        move |view, cx| read(view, at, cx),
    );
}

/// Read the turns again: what a view does on a harness change it hears while nothing stands.
pub fn read<V: 'static>(view: &mut V, at: fn(&mut V) -> &mut Turns, cx: &mut Context<V>) {
    let asked = at(view).asked.clone();
    if asked.is_empty() {
        return;
    }
    cx.reread(
        view,
        move |view| &mut *at(view).answered,
        move |_, cx| {
            cx.host().query(harness::ask::WorkingTurns {
                conversations: asked,
            })
        },
        move |view, cx| read(view, at, cx),
    );
}

/// The link of one agent's conversation by its number, which the agents view opens.
pub fn work_link(chain: &str, agent: u64, conversation: u64) -> Option<String> {
    let [agent, number] = harness::conversation_path(agent, conversation);
    ducklink::mint(chain, harness::PROGRAM, &[agent.as_str(), number.as_str()])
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
    match (thread_pane, work.place.root()) {
        (Some(open), Some(root)) if open == root => Some(Spot::End),
        (Some(_), _) => None,
        (None, Some(root)) if drawn(root) => Some(Spot::Beside(root)),
        (None, _) => Some(Spot::End),
    }
}

pub fn mark_key(work: &Mark) -> String {
    format!("{}-{}", work.conversation, work.place.key())
}

/// One mark as a pane draws it: which row of harness's Marks, whose, and what it is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub key: String,
    pub conversation: u64,
    pub agent: u64,
    pub name: String,
    pub doing: Doing,
}

impl Shown {
    pub fn of(work: &Mark, turn: Option<&WorkingTurn>, name: String) -> Shown {
        Shown {
            key: mark_key(work),
            conversation: work.conversation,
            agent: work.agent,
            name,
            doing: Doing::of(&work.state, turn),
        }
    }

    pub fn said(&self) -> String {
        format!("{} · {}", self.name, self.doing.words())
    }
}

/// The mark's face: the agent's name and what it does, on the agent tint. The caller gives it its
/// role and what pressing it does.
pub fn mark(
    id: impl Into<ElementId>,
    shown: &Shown,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let said = div()
        .id(SharedString::from(format!("{}-said", shown.key)))
        .child(shown.doing.words());
    let said = match shown.doing.under_way() {
        true => design::breathing(said, theme.agent, theme),
        false => said,
    };
    div()
        .id(id)
        .motion(design::appears())
        .flex()
        .flex_none()
        .items_center()
        .gap(design::space::XXS)
        .px(design::space::SM)
        .py(design::space::HAIR)
        .rounded(design::space::MD)
        .bg(theme.agent_soft)
        .text_color(theme.agent)
        .text_type(ladder.caption)
        .whitespace_nowrap()
        .cursor_pointer()
        .aria_live(view::accesskit::Live::Polite)
        .aria_label(shown.said())
        .child(format!("{} ·", shown.name))
        .child(said)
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
