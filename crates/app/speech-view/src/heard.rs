//! What a call tells a person who does not see it: where it stands and what went wrong, each once.
//! That the voice speaks, listens or thinks is not told: a reader's voice goes into the call.
use view::design::{Results, Said, Told, plural};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Voice;
use crate::call::{Call, Stage};
use crate::talk::Step;

pub(crate) const READING_AGENTS: &str = "Reading the agents you can call";
pub(crate) const NO_AGENTS: &str =
    "No agents to call yet: write to an agent first, then call them here.";

pub(crate) const TO_CALL: &str = "the agents you can call";

/// What the view has told so far, and the result of the reader's last act.
#[derive(Default)]
pub(crate) struct Telling {
    pub(crate) results: Results,
    stage: Told,
    problem: Told,
    agents: Told,
    barred: Told,
}

pub(crate) fn told(view: &Voice, call: Option<&Call>, cx: &App) -> [Stateful<Div>; 5] {
    let telling = &view.telling;
    let number = call.map_or(0, Call::number);
    let is_idle = call.is_none_or(|call| !call.ongoing());
    let barred = view.barred_words().filter(|_| is_idle);
    [
        telling.results.told_in("voice-told-results", cx),
        (telling.stage).tells("voice-told-stage", call.and_then(stage), cx),
        (telling.problem).tells(
            format!("voice-told-problem/{number}"),
            call.and_then(problem),
            cx,
        ),
        (telling.agents).tells("voice-told-agents", agents(view).filter(|_| is_idle), cx),
        (telling.barred).tells("voice-told-barred", barred.map(Said::polite), cx),
    ]
}

fn stage(call: &Call) -> Option<Said> {
    let has_no_speaker = !call.speaker_problem.is_empty();
    match &call.stage {
        Stage::Offering | Stage::Connecting => Some(Said::polite("Calling")),
        Stage::Live if call.reconnecting => Some(Said::polite("Reconnecting")),
        Stage::Live if has_no_speaker => Some(Said::alert(call.speaker_problem.clone())),
        Stage::Live => Some(Said::polite("Connected")),
        Stage::Ending => None,
        Stage::Ended(_) if call.with.framed => None,
        Stage::Ended(reason) => Some(Said::polite(format!("Call ended: {reason}"))),
    }
}

fn problem(call: &Call) -> Option<Said> {
    let rows = call.talk.rows.iter().enumerate().rev();
    let mut problems = rows.filter_map(|(at, row)| match &row.step {
        Step::Problem { what, sentence } => Some((at, format!("{what}: {sentence}"))),
        Step::Asked { .. } | Step::Answered { .. } | Step::Ended { .. } => None,
    });
    let (at, said) = problems.next()?;
    Some(Said::alert(said).numbered(at as u64 + 1))
}

fn agents(view: &Voice) -> Option<Said> {
    if let Some(nobody) = view.nobody() {
        return Some(Said::polite(nobody.title()));
    }
    let is_listed = view.rooms().is_some() || !view.picked();
    if !is_listed {
        return None;
    }
    if let Some(unread) = view.unread_words() {
        return Some(Said::alert(unread));
    }
    let Some(rooms) = view.rooms() else {
        return Some(Said::polite(READING_AGENTS));
    };
    Some(Said::polite(
        match (rooms.is_loading(), rooms.rows().len()) {
            (true, _) => READING_AGENTS.to_owned(),
            (false, 0) => NO_AGENTS.to_owned(),
            (false, count) => plural(count as u64, "agent to call", "agents to call"),
        },
    ))
}
