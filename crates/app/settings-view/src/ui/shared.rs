//! What both designs draw alike, once: the three answers an agent can take.
//! Each design passes its own ladder; neither design's tree reaches into the
//! other's.
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::Settings;
use crate::queries::Agent;
use crate::state::Choice;
use crate::words;

pub(crate) fn ownership_choices(
    agent: &Agent,
    shown: Choice,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let number = agent.number;
    design::segmented(
        format!("settings/agents/{number}/answers"),
        words::who_answers(&agent.name),
        ladder,
        theme,
        Choice::ALL.iter().position(|choice| *choice == shown),
        Choice::ALL.map(|choice| {
            (
                format!("settings/agents/{number}/answers/{}", choice.slug()).into(),
                choice.label().into(),
            )
        }),
        cx.processor(move |v: &mut Settings, index: usize, _, cx| {
            v.pick_ownership(number, Choice::ALL[index], cx)
        }),
    )
}
