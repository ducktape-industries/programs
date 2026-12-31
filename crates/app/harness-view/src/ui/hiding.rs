//! The switch by which whoever manages an agent has what it reads and thinks stay on the computer it runs on,
//! on its Setup tab: the same row in a window and under a finger, and none where whatever does its turns
//! can't do that.
use harness_contract::AgentSetup;
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Agents;
use crate::read::Detail;

pub(super) fn setting(
    view: &Agents,
    setup: &AgentSetup,
    detail: &Detail,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let manages = view.me == Some(setup.manager);
    let hiding = detail.done_whole.hiding.clone().filter(|_| manages)?;
    let (agent, is_on) = (setup.agent, hiding.is_on);
    let flip = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
        view.hide_steps(agent, &hiding.by, !is_on, cx);
    });
    let switch = design::switch(
        "agent-hides-switch",
        say!(hide_what_it_reads),
        is_on,
        view.acting.is_none(),
        ladder,
        theme,
        flip,
    );
    let row = design::setting_row(
        "agent-hides",
        say!(hide_what_it_reads),
        say!(hide_what_it_reads_about),
        switch,
        ladder,
        theme,
    );
    Some(row.when(ladder.touch, |row| row.px(space::BLOCK)))
}
