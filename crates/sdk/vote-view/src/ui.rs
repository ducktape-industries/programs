//! What a page says of voting where it offers something to vote on: that starting a vote changes
//! nothing yet, and how the open vote for what it shows stands (README).
use valset_contract::Few;
use valset_contract::candidates::LOSES_TWO_AND_SPARES_ONE;
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::open::Vote;

/// Before a computer's key in hex, the path of its own page in Nodes, which rides the halo program.
pub const COMPUTER: &str = "node";

pub const YOURS: Words = crate::sentences::this_waits_for_your_approval;
pub const STARTING: Words = crate::sentences::starting_vote_changes_nothing_yet;
pub const NEEDS_AN_ACCOUNT: Words = crate::sentences::only_someone_with_account_here;
/// Where a computer has the votes for a validator's seat and its own word is waited for.
pub const WAITS_FOR_ITS_COMPUTER: Words = crate::sentences::vote_passed_this_computer_becomes;
/// Where a change of validators has its votes and waits for the one before it to take effect.
pub const WAITS_FOR_AN_EPOCH: Words = crate::sentences::vote_passed_this_change_follows;

/// What an open vote that has its votes waits for: none for one that waits for more of them.
pub fn waits(vote: &Vote, needed: u64) -> Option<Words> {
    match vote.waits_for_its_computer(needed) {
        true => Some(WAITS_FOR_ITS_COMPUTER),
        false => vote.from.map(|_| WAITS_FOR_AN_EPOCH),
    }
}

pub fn stops_with(few: Few) -> String {
    let enough = LOSES_TWO_AND_SPARES_ONE;
    let Few { validators, spare } = few;
    let left = few.left();
    match spare {
        0 => say!(with_validators_network_stops, validators, enough),
        _ => say!(
            with_validators_network_goes_on,
            validators,
            spare,
            left,
            enough
        ),
    }
}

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
    let id = format!("vote-head-{}", vote.id);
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
    say!(votes_of_needed_agreed, votes, needed)
}

/// Where the reader answers a vote that waits for them.
pub fn approves(vote: &Vote, shown: Shown) -> Option<Div> {
    let Shown {
        chain,
        reader,
        ladder,
        theme,
    } = shown;
    if !vote.waits_on(reader) {
        return None;
    }
    let request = vote.approval.map(|n| n.to_string());
    let path: Vec<&str> = request.iter().map(String::as_str).collect();
    let link = ducklink::mint(chain, approvals_contract::PROGRAM, &path)?;
    let id = ElementId::Name(format!("vote-approve-{}", vote.id).into());
    let open = design::open_button(id, say!(open_approvals), link, ladder, theme);
    Some(div().child(open.kind(Kind::Primary)))
}

fn whom_nobody_asks(unasked: &[Vec<u8>]) -> Option<String> {
    let named = unasked.iter();
    let named = named.map(|key| design::short_hex(&abi::hex(key)));
    let named: Vec<String> = named.collect();
    Some(match named.as_slice() {
        [] => return None,
        [one] => say!(nobody_is_asked_for_vote, one),
        several => say!(nobody_is_asked_for_votes, several = several.join(", ")),
    })
}

/// The validators nobody is asked for, and the way to where a person takes their votes on.
pub fn unasked(vote: &Vote, shown: Shown) -> Option<Div> {
    let Shown {
        chain,
        ladder,
        theme,
        ..
    } = shown;
    let words = whom_nobody_asks(&vote.unasked)?;
    let link = match vote.unasked.as_slice() {
        [one] => ducklink::mint(chain, halo_contract::PROGRAM, &[COMPUTER, &abi::hex(one)]),
        _ => ducklink::mint(chain, halo_contract::PROGRAM, &[]),
    };
    let opens = link.map(|link| {
        let id = ElementId::Name(format!("vote-unasked-{}", vote.id).into());
        let open = design::open_button(id, say!(open_nodes), link, ladder, theme);
        div().flex().child(open.kind(Kind::Outline))
    });
    Some(group().child(design::quiet(words, theme)).children(opens))
}

/// The way to the `page` that shows `vote` whole.
pub fn sees(vote: &Vote, page: String, shown: Shown) -> Div {
    let id = ElementId::Name(format!("vote-see-{}", vote.id).into());
    let open = design::open_button(id, say!(see_vote), page, shown.ladder, shown.theme);
    div().flex().child(open.kind(Kind::Outline))
}

/// An open vote: how many agreed, whose answer it waits on, and the `page` that shows it whole.
pub fn open(
    title: impl Into<SharedString>,
    vote: &Vote,
    needed: u64,
    page: Option<String>,
    shown: Shown,
) -> Div {
    group()
        .child(heading(title.into(), vote, shown.ladder))
        .child(stands(vote, needed, page, shown))
}

pub fn stands(vote: &Vote, needed: u64, page: Option<String>, shown: Shown) -> Div {
    let Shown { ladder, theme, .. } = shown;
    let waits_for_votes = match vote.waits_on(shown.reader) {
        true => YOURS,
        false => crate::sentences::it_happens_by_itself_once,
    };
    let words = waits(vote, needed).unwrap_or(waits_for_votes);
    let sees = page.map(|page| sees(vote, page, shown));
    let verbs = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .children(approves(vote, shown))
        .children(sees);
    let agreed = agreed(vote.voters.len(), needed);
    group()
        .child(design::fact(say!(votes), agreed, ladder, theme))
        .child(design::quiet(words, theme))
        .child(verbs)
        .children(unasked(vote, shown))
}
