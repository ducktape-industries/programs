//! What a page says of voting where it offers something to vote on: whom a press asks and that it
//! changes nothing yet, and how the open vote for what it shows stands (README).
use valset_contract::Few;
use valset_contract::candidates::LOSES_TWO_AND_SPARES_ONE;
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::open::Vote;
use crate::voters::{Voters, named};

/// Before a computer's key in hex, the path of its own page in Nodes, which rides the halo program.
pub const COMPUTER: &str = "node";

pub const YOURS: Words = crate::sentences::this_waits_for_your_approval;
/// A press that starts a vote, where what it is for stands beside it.
pub const ASK: Words = crate::sentences::ask_for_approval;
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

/// What comes of a press that starts a vote `needed` votes pass, with whom it asks.
pub fn comes_of_it(voters: &Voters, needed: u64, reader: Option<u64>) -> String {
    if voters.pass_at_once(needed) {
        let names = named(&voters.cast.people, reader);
        return say!(it_happens_at_once_since, names);
    }
    let asked = voters.are_asked(reader);
    let (nothing, then) = (say!(nothing_changes_yet), say!(once_approved_it_happens_by));
    format!("{nothing} {asked} {then}")
}

/// What starts a vote, with what comes of it under it, or why this reader starts none.
pub fn starts(press: impl IntoElement, voters: &Voters, needed: u64, shown: Shown) -> Div {
    match shown.reader {
        Some(_) => {
            let comes = comes_of_it(voters, needed, shown.reader);
            group()
                .child(press)
                .child(design::quiet(comes, shown.theme))
        }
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
    let link = ducklink::on_chain(chain, vote.answered_at.as_ref()?)?;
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

/// Whose answer an open vote waits on, where that is not the reader's.
fn waits_for_others(vote: &Vote, reader: Option<u64>) -> String {
    let then = say!(it_happens_by_itself_once);
    let request = vote.request.as_ref();
    let people = request.map(|request| request.waits_on.as_slice());
    match people.filter(|people| !people.is_empty()) {
        Some(people) => {
            let names = named(people, reader);
            let waits = say!(waiting_for_names_to_approve, names);
            format!("{waits} {then}")
        }
        None => then.to_owned(),
    }
}

pub fn stands(vote: &Vote, needed: u64, page: Option<String>, shown: Shown) -> Div {
    let Shown { ladder, theme, .. } = shown;
    let waits_for_votes = match vote.waits_on(shown.reader) {
        true => YOURS.said().to_owned(),
        false => waits_for_others(vote, shown.reader),
    };
    let words = waits(vote, needed).map_or(waits_for_votes, |waits| waits.said().to_owned());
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
