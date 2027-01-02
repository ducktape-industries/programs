//! The vote a pane starts and the one open for what it shows, as every page tells of one
//! (crates/lib/screens/vote-view).
use validators_role::OBJECT;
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

/// How the press of a change goes.
#[derive(Default)]
pub struct Way {
    /// The reader makes the change themselves, and nobody is asked.
    pub is_alone: bool,
    /// What else can be pressed beside it.
    pub beside: Option<Div>,
}

/// The press that starts a vote, with what comes of it under it.
pub fn start(
    on: On,
    named: (&'static str, &str),
    kind: Kind,
    busy: Busy,
    pressed: impl Fn(&mut Software, &mut Context<Software>) + 'static,
    cx: &mut Context<Software>,
) -> Div {
    let act = Act { named, kind, busy };
    makes(on, Way::default(), act, pressed, cx)
}

pub struct Act<'a> {
    pub named: (&'static str, &'a str),
    pub kind: Kind,
    pub busy: Busy,
}

/// The press that makes a change, with who has to approve it under it where somebody has to.
pub fn makes(
    on: On,
    way: Way,
    act: Act,
    pressed: impl Fn(&mut Software, &mut Context<Software>) + 'static,
    cx: &mut Context<Software>,
) -> Div {
    let Act {
        named: (id, label),
        kind,
        busy,
    } = act;
    let pressed = cx.listener(move |view: &mut Software, _: &ClickEvent, _, cx| pressed(view, cx));
    let verb = verb(on, (id, label.to_owned()), kind, busy, pressed);
    let verb = verb.flex_wrap().gap(design::space::SM).children(way.beside);
    let pack = &on.shelf.pack;
    let made = match way.is_alone {
        true => group().child(verb),
        false => vote_view::ui::starts(verb, &pack.voters, pack.needed, shown(on)),
    };
    made.children(under_way(on, busy))
}

/// What the vote brings beside what the pane is about, by the names the page has for it.
fn beside(on: On, vote: &Vote) -> Option<Div> {
    let here = on.view.place();
    let is_this = |other: Option<&Vote>| other.is_some_and(|other| other.id == vote.id);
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

/// An open vote for another version of what is `named` than the page offers.
pub fn other(on: On, named: &[&str], vote: &Vote, needed: u64) -> Div {
    let agreed = agreed(vote.voters.len(), needed);
    let words = say!(vote_for_another_version_of, named = joined(named), agreed);
    let page = at_the_validators(on, &[OBJECT, &vote.id]);
    group()
        .child(design::quiet(words, on.theme))
        .children(page.map(|page| vote_view::ui::sees(vote, page, shown(on))))
}

pub fn open(on: On, title: &'static str, vote: &Vote, needed: u64) -> Div {
    let page = at_the_validators(on, &[OBJECT, &vote.id]);
    vote_view::ui::open(title, vote, needed, page, shown(on)).children(beside(on, vote))
}
