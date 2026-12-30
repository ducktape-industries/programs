//! The vote a pane starts and the one open for what it shows, as every page tells of one
//! (crates/sdk/vote-view).
use view::Div;
use view::design::Kind;
use view::prelude::*;
use vote_view::open::Vote;
use vote_view::ui::{Shown, agreed};

use super::words::joined;
use super::{On, at_the_validators, group, under_way, verb};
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
    let waits = under_way(on, busy);
    let here = on.shelf.pack.voting.casts(busy);
    let Some(here) = here.filter(|_| on.view.reader.account.is_some()) else {
        let pack = &on.shelf.pack;
        return vote_view::ui::starts(verb, &pack.voters, pack.needed, shown(on)).children(waits);
    };
    match here.voices.is_empty() {
        true => div().child(design::quiet(say!(this_network_cannot_send_its), on.theme)),
        false => group()
            .child(verb)
            .child(design::quiet(say!(this_also_casts_your_vote), on.theme))
            .children(waits),
    }
}

/// What the vote brings beside what the pane is about, by the names the page has for it. Those cast
/// apart here pass together, so each brings what the others do.
fn beside(on: On, vote: &Vote) -> Option<Div> {
    let here = on.view.place();
    let voting = &on.shelf.pack.voting;
    let is_cast_here = voting.is_cast_here(vote);
    let is_this = |other: Option<&Vote>| {
        other.is_some_and(|other| {
            other.id == vote.id || (is_cast_here && voting.is_cast_here(other))
        })
    };
    let brings_the_core = is_this(on.view.core.ready().and_then(Core::vote));
    let is_the_cores = matches!(here, Place::Core | Place::Halo);
    let core = (brings_the_core && !is_the_cores).then_some(say!(core_and_halo));
    let apps = on.shelf.rows().into_iter();
    let apps = apps.filter(|id| here.app() != Some(*id) && is_this(on.shelf.pack.vote_for(id)));
    let named: Vec<&str> = core
        .into_iter()
        .chain(apps.map(|id| on.shelf.title(id)))
        .collect();
    let label = match here {
        Place::All => say!(what_changes),
        _ => say!(together_with),
    };
    (!named.is_empty()).then(|| design::fact(label, joined(&named), on.ladder, on.theme))
}

/// An open vote for another version of what is `named` than the page offers. A network where votes are
/// cast by a press here has no page that shows one whole.
pub fn other(on: On, named: &[&str], vote: &Vote, needed: u64) -> Div {
    let agreed = agreed(vote.voters.len(), needed);
    let words = say!(vote_for_another_version_of, named = joined(named), agreed);
    let page = match on.shelf.pack.voting.is_cast_here(vote) {
        true => None,
        false => at_the_validators(on, &["vote", &vote.id]),
    };
    group()
        .child(design::quiet(words, on.theme))
        .children(page.map(|page| vote_view::ui::sees(vote, page, shown(on))))
}

pub fn open(on: On, title: &'static str, vote: &Vote, needed: u64) -> Div {
    let (page, others) = match on.shelf.pack.voting.is_cast_here(vote) {
        true => (
            None,
            Some(design::quiet(say!(each_of_others_votes_for), on.theme)),
        ),
        false => (at_the_validators(on, &["vote", &vote.id]), None),
    };
    vote_view::ui::open(title, vote, needed, page, shown(on))
        .children(others)
        .children(beside(on, vote))
}
