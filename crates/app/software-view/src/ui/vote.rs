//! The vote a pane starts and the one open for what it shows, as every page tells of one
//! (crates/sdk/vote-view).
use view::Div;
use view::design::Kind;
use view::prelude::*;
use vote_view::open::Vote;
use vote_view::ui::Shown;

use super::words::{CORE_AND_HALO, joined};
use super::{On, at_the_validators, verb};
use crate::core::Core;
use crate::{Busy, Place, Software};

fn shown(on: On<'_>) -> Shown<'_> {
    Shown {
        chain: &on.view.chain,
        reader: on.view.reader.account,
        ladder: on.ladder,
        theme: on.theme,
    }
}

/// The press that starts a vote, with what comes of it under it.
pub fn start(
    on: On,
    (id, label): (&'static str, &str),
    kind: Kind,
    busy: Busy,
    pressed: impl Fn(&mut Software, &mut Context<Software>) + 'static,
    cx: &mut Context<Software>,
) -> Div {
    let pressed = cx.listener(move |view: &mut Software, _: &ClickEvent, _, cx| pressed(view, cx));
    let verb = verb(on, (id, label.to_owned()), kind, busy, pressed);
    vote_view::ui::starts(verb, shown(on))
}

/// What the vote brings beside what the pane is about, by the names the page has for it.
fn beside(on: On, vote: &Vote) -> Option<Div> {
    let here = on.view.place();
    let is_this = |other: Option<&Vote>| other.is_some_and(|other| other.id == vote.id);
    let brings_the_core = is_this(on.view.core.ready().and_then(Core::vote));
    let is_the_cores = matches!(here, Place::Core | Place::Halo);
    let core = (brings_the_core && !is_the_cores).then_some(CORE_AND_HALO);
    let apps = on.shelf.rows().into_iter();
    let apps = apps.filter(|id| here.app() != Some(*id) && is_this(on.shelf.pack.vote_for(id)));
    let named: Vec<&str> = core
        .into_iter()
        .chain(apps.map(|id| on.shelf.title(id)))
        .collect();
    let label = match here {
        Place::All => "What changes",
        _ => "Together with",
    };
    (!named.is_empty()).then(|| design::fact(label, joined(&named), on.ladder, on.theme))
}

pub fn open(on: On, title: &'static str, vote: &Vote, needed: u64) -> Div {
    let page = at_the_validators(on, &["vote", &vote.id]);
    vote_view::ui::open(title, vote, needed, page, shown(on)).children(beside(on, vote))
}
