//! What both designs draw alike, once: the three answers an agent can take, and how tall a sheet
//! stands that holds such choices.
//! Each design passes its own ladder; neither design's tree reaches into the
//! other's.
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::Settings;
use crate::queries::Agent;
use crate::state::Choice;
use crate::words;

pub(crate) const WORDS: view::Rems = design::rem(120.);

/// The one height of a sheet whose choices bring what they ask for with them. Docked, one as tall as
/// what it holds hangs from the foot of the screen and takes the choices from under the finger.
pub(crate) const CHOICES_REST_AT: [f32; 1] = [0.85];

pub(crate) fn side(most: f32, cx: &App) -> f32 {
    let margins = f32::from(design::space::BLOCK.to_pixels(cx.rem_size())) * 2.;
    cx.measure(move |pane| (f32::from(pane.width) - margins).min(most).max(0.))
}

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
