//! What a setting's pane says of voting: the votes open for it, and the presses that start one, as
//! every page tells of them (crates/sdk/vote-view).
use valset_contract::Motion;
use view::Div;
use view::design::Kind;
use view::prelude::*;
use vote_view::ui::Shown;

use super::{On, verbs};
use crate::setting::Setting;
use crate::votes::Vote;
use crate::{Busy, Operations, words};

pub fn shown(on: On<'_>) -> Shown<'_> {
    Shown {
        chain: &on.view.chain,
        reader: on.view.reader.account,
        ladder: on.ladder,
        theme: on.theme,
    }
}

pub fn open_for<'a>(on: On<'a>, setting: Setting) -> impl Iterator<Item = &'a Vote> {
    let votes = on.network.votes.iter();
    votes.filter(move |vote| vote.is_for(setting))
}

/// An open vote, with the way to its own page.
pub fn open(on: On, vote: &Vote) -> Div {
    let title = words::title(&words::lines(on.network, vote));
    let path = ["vote", vote.open.id.as_str()];
    let page = ducklink::mint(&on.view.chain, valset_contract::PROGRAM, &path);
    vote_view::ui::open(title, &vote.open, on.network.needed, page, shown(on))
}

/// A press that has the validators asked for `motion`, with `note` for whoever approves it.
pub fn press(
    on: On,
    (id, label): (String, &'static str),
    kind: Kind,
    (motion, note): (Motion, String),
    cx: &mut Context<Operations>,
) -> AnyElement {
    let is_asking = on.view.busy == Some(Busy::Asking(id.clone()));
    let asks = id.clone();
    let pressed = cx.listener(move |view: &mut Operations, _: &ClickEvent, _, cx| {
        view.ask(asks.clone(), (motion.clone(), note.clone()), cx);
    });
    let id = ElementId::Name(id.into());
    design::button(id, label, on.ladder, on.theme, pressed)
        .kind(kind)
        .enabled(on.view.busy.is_none())
        .busy(is_asking)
        .into_any_element()
}

pub fn starts(on: On, presses: Vec<AnyElement>) -> Div {
    let On { network, .. } = on;
    let presses = verbs().children(presses);
    vote_view::ui::starts(presses, &network.voters, network.needed, shown(on))
}
