//! The switch of the web: whether it is on, what that does not reach, and the vote that turns it.
use setting_view::Keeps;
use setting_view::ui::{self, On, group, heading, quiet};
use view::Div;
use view::design::Ladder;
use view::prelude::*;
use vote_view::open::Vote;

use crate::WebAccess;
use crate::web::{State, Web, says};

const NONE: Words = crate::sentences::egress_which_opens_web_pages_for;

fn means(state: State) -> &'static str {
    match state {
        State::On => say!(agents_here_can_open_public),
        State::NeedsNode => say!(web_access_is_on_but),
        State::Off => say!(agents_here_cannot_open_public),
        State::NeedsUpdate => say!(egress_which_opens_web_pages),
        State::PageTooOld => say!(egress_asks_for_something_this),
    }
}

/// The press that turns it, where no vote for the same is open.
fn turns(on: On, web: &Web, cx: &mut Context<WebAccess>) -> Option<Div> {
    let turn = web.turn.as_ref();
    let turn = turn.filter(|turn| !on.is_open(&turn.motion))?;
    let label = match web.is_on() {
        true => say!(start_vote_to_turn_it),
        false => say!(start_vote_to_turn_it_on),
    };
    let allows = turn.allows.iter().map(|allows| quiet(allows.clone(), on));
    let asked = (turn.motion.clone(), turn.allows.join("\n"));
    let press = ui::press(on, ("web-turn", label), asked, say!(web_access), cx);
    Some(group().children(allows).child(ui::starts(on, press)))
}

fn sections(
    view: &WebAccess,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<WebAccess>,
) -> Vec<Div> {
    let on = match ui::on(view, ladder, theme, cx) {
        Ok(on) => on,
        Err(waits) => return vec![waits],
    };
    let web = match ui::read(&view.web, WebAccess::read, ladder, theme, cx) {
        Ok(Some(web)) => web,
        Ok(None) => return vec![quiet(NONE, on)],
        Err(waits) => return vec![waits],
    };
    let through = web
        .is_on()
        .then(|| quiet(say!(they_go_through_every_computer), on));
    let of_egress = Some(egress_contract::PROGRAM);
    let elsewhere = match web.state {
        State::On | State::Off => None,
        State::NeedsNode | State::NeedsUpdate | State::PageTooOld => {
            let opens = ("to-egress", say!(open_egress_in_software));
            ui::opens_software(on, opens, of_egress)
        }
    };
    let top = group()
        .child(quiet(means(web.state), on))
        .children(elsewhere)
        .children(through);
    let open = |vote: &Vote| Some(ui::vote(on, says(web, vote)?, vote));
    let votes = on.open.votes.iter().filter_map(open);
    let beside = group()
        .child(heading(
            "web-head-not-reached",
            say!(what_this_does_not_reach),
            on,
        ))
        .child(quiet(say!(services_someone_registered_still_reach), on))
        .child(quiet(say!(commands_agent_runs_on_computer), on))
        .child(quiet(say!(agents_own_web_search_is), on));
    let turns = turns(on, web, cx);
    let first = std::iter::once(top).chain(votes);
    first.chain(turns).chain([beside]).collect()
}

impl Render for WebAccess {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let sections = sections(self, &ladder, &theme, cx);
        ui::screen(self, say!(web_access), sections, &ladder, &theme, cx)
    }
}
