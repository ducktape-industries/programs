//! What a page says of voting where it offers something to vote on: that starting a vote changes
//! nothing yet, and how the open vote for what it shows stands (README).
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::open::Vote;

pub const STARTING: &str = "Starting a vote changes nothing yet. Each validator's person gets a request in Approvals, and it happens by itself once enough of them approve.";
pub const NEEDS_AN_ACCOUNT: &str = "Only someone with an account here can start a vote.";
pub const YOURS: &str = "This waits for your approval.";
const OTHERS: &str = "It happens by itself once enough validators agree.";

/// Whom a page is drawn for, on which network, and how.
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    pub chain: &'a str,
    pub reader: Option<u64>,
    pub ladder: &'a Ladder,
    pub theme: &'a Theme,
}

fn group() -> Div {
    div().flex().flex_col().gap(design::space::SM)
}

fn heading(words: SharedString, vote: &Vote, ladder: &Ladder) -> Stateful<Div> {
    let id = format!("vote-head-{words}-{}", vote.id);
    div()
        .id(ElementId::Name(id.into()))
        .role(Role::Heading)
        .aria_level(3)
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(words)
}

/// What starts a vote, with what comes of it under it, or why this reader starts none.
pub fn starts(press: impl IntoElement, shown: Shown) -> Div {
    match shown.reader {
        Some(_) => group()
            .child(press)
            .child(design::quiet(STARTING, shown.theme)),
        None => div().child(design::quiet(NEEDS_AN_ACCOUNT, shown.theme)),
    }
}

pub fn agreed(votes: usize, needed: u64) -> String {
    let (votes, needed) = (design::grouped(votes as u64), design::grouped(needed));
    format!("{votes} of {needed} agreed")
}

/// Where the reader answers a vote that waits for them.
pub fn approves(vote: &Vote, shown: Shown) -> Option<Div> {
    let Shown {
        chain,
        reader,
        ladder,
        theme,
    } = shown;
    let approvals = ducklink::mint(chain, approvals_contract::PROGRAM, &[]);
    let link = approvals.filter(|_| vote.waits_on(reader))?;
    let id = ElementId::Name(format!("vote-approve-{}", vote.id).into());
    let open = design::open_button(id, "Open Approvals", link, ladder, theme);
    Some(div().child(open.kind(Kind::Primary)))
}

/// An open vote: how many agreed, whose answer it waits on, and the `page` that shows it whole.
pub fn open(
    title: impl Into<SharedString>,
    vote: &Vote,
    needed: u64,
    page: Option<String>,
    shown: Shown,
) -> Div {
    let Shown { ladder, theme, .. } = shown;
    let words = match vote.waits_on(shown.reader) {
        true => YOURS,
        false => OTHERS,
    };
    let sees = page.map(|page| {
        let id = ElementId::Name(format!("vote-see-{}", vote.id).into());
        let open = design::open_button(id, "See the vote", page, ladder, theme);
        div().child(open.kind(Kind::Outline))
    });
    let verbs = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .children(approves(vote, shown))
        .children(sees);
    let agreed = agreed(vote.voters.len(), needed);
    group()
        .child(heading(title.into(), vote, ladder))
        .child(design::fact("Votes", agreed, ladder, theme))
        .child(design::quiet(words, theme))
        .child(verbs)
}
