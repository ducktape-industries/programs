//! A session under its agent or among the sessions of a thing: its topic, activity and age.
use agents_trait::{ActivityState, Work};
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, ElementId, FontWeight, Stateful};

use crate::{Doing, Names, Stands, Turns};

impl Turns {
    pub fn in_session(&self, row: &Work) -> Doing {
        match self.doing(row) {
            Doing::Waiting if row.is_at_work => self.doing_at_work(row.conversation),
            doing => doing,
        }
    }

    /// Since when the session does what `in_session` says of it, or rests, in ms. None where it waits for
    /// work that a call of its started: when that began is told by the frame of the call alone.
    pub fn since(&self, row: &Work) -> Option<u64> {
        let does = self.of(row.conversation).and_then(|now| now.does);
        let waits = row.is_at_work && does == Some(ActivityState::Waiting);
        self.moved(row).filter(|_| !waits)
    }
}

fn activity(row: &Work, turns: &Turns, names: &mut Names) -> Option<(String, bool)> {
    let stood = names.waits.session(row, turns);
    match stood.map(|stood| stood.stands) {
        Some(Stands::Said { .. }) => None,
        _ if turns.doing(row) == Doing::Stopped => {
            Some((design::capital(&Doing::Stopped.act()), false))
        }
        Some(Stands::Working { .. }) => {
            let doing = turns.in_session(row);
            Some((design::capital(&doing.act()), doing.under_way()))
        }
        Some(Stands::Held(hold)) => {
            let said = hold.waiting_until(None).unwrap_or_else(|| {
                let held = hold.said(names);
                design::capital(&say!(waiting_held, held))
            });
            Some((said, false))
        }
        Some(Stands::Stopped) => Some((say!(stopped).into(), false)),
        None => None,
    }
}

pub fn session_line(
    id: impl Into<ElementId>,
    row: &Work,
    turns: &Turns,
    names: &mut Names,
    with_agent: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let session = say!(session_conversation, conversation = row.conversation);
    let name = (names.account)(row.agent);
    let topic = row
        .topic
        .as_deref()
        .map(str::trim)
        .filter(|topic| !topic.is_empty());
    let title = topic.unwrap_or(&session).to_owned();
    let activity = activity(row, turns, names);
    let active = activity.as_ref().is_some_and(|(_, active)| *active);
    let said = activity.map(|(said, _)| said);
    let moved = turns.moved(row);
    let facts = [
        Some(name.clone()),
        Some(title.clone()),
        said.clone(),
        topic.map(|_| session),
        row.model.clone(),
        moved.map(|last| say!(last_active_last, last = design::date(last))),
    ];
    let heard = design::heard(facts.into_iter().flatten());
    let since = turns.since(row);
    let age = since.map(|then| design::aged("age", then, crate::steps::elapsed));
    let agent = with_agent.then(|| {
        design::one_line(div(), ladder)
            .font_weight(FontWeight::MEDIUM)
            .child(name)
    });
    let title = design::one_line(div().min_w_0(), ladder).child(title);
    let heading = div()
        .flex()
        .items_center()
        .min_w_0()
        .gap(space::SM)
        .text_type(ladder.body)
        .text_color(theme.foreground)
        .children(agent)
        .child(title);
    let tint = if active { theme.highlight } else { theme.muted };
    let activity = said.map(|said| {
        design::one_line(div().min_w_0(), ladder)
            .text_color(tint)
            .child(said)
    });
    let state = div()
        .flex()
        .items_center()
        .min_w_0()
        .gap(space::SM)
        .children(activity)
        .children(age);
    let stacked = ladder.touch || ladder.narrow;
    let line = div()
        .id(id)
        .flex()
        .min_h(ladder.hit)
        .min_w_0()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .when(stacked, |line| line.flex_col().justify_center())
        .when(!stacked, |line| line.items_center().gap(space::MD))
        .child(heading)
        .child(state);
    design::pressed_row(line, ladder)
        .role(Role::Link)
        .aria_label(heard)
        .focusable()
}
