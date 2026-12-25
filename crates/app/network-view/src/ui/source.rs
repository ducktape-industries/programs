//! The open vote for the network's core names another source than this page was given for the same
//! files: whom to ask before voting for it too, and both sources (README).
use valset_contract::protocol::Source;
use view::Div;
use view::prelude::*;

use super::{On, command, fact, group, warning};
use crate::NetworkSettings;
use crate::by_vote::{Apart, ByVote};
use crate::software::Software;

const CHECK: &str = "ducktape core check";

fn says(apart: &Apart) -> &'static str {
    match apart {
        Apart::Unnamed { .. } => {
            "This vote gives no source for these files that this page can read."
        }
        Apart::Code { .. } => {
            "This vote names another source for these files than your computer was given."
        }
        Apart::Build => {
            "This vote says these files were built another way than your computer was told."
        }
    }
}

fn named(whose: &str, source: &Source, on: On, cx: &Context<NetworkSettings>) -> Div {
    let whole = abi::hex(source.commit.digest());
    let commit = design::short_hex(&whole);
    let heard = format!("commit {}", design::spelled(&commit));
    let id = |part: &str| format!("network-source-{whose}-{part}");
    let copied = |to_copy: design::ValueToCopy| {
        to_copy.copies(
            &on.view.answers,
            |view: &mut NetworkSettings| &mut view.answers,
            cx,
        )
    };
    let (repository, address) = (id("repository"), source.repository.clone());
    let repository =
        design::value_to_copy(repository, "this repository", address, on.ladder, on.theme).mono();
    let commit = design::value_to_copy(id("commit"), "this commit", whole, on.ladder, on.theme)
        .shown(format!("commit {commit}"))
        .heard(heard);
    div().flex().flex_col().child(copied(repository)).child(
        div()
            .text_type(on.ladder.secondary)
            .text_color(on.theme.muted)
            .child(copied(commit)),
    )
}

pub fn another(
    on: On,
    software: &Software,
    vote: &ByVote,
    cx: &Context<NetworkSettings>,
) -> Option<Div> {
    let has_no_vote_to_cast = software.voices.is_empty() || software.is_in(vote);
    if has_no_vote_to_cast {
        return None;
    }
    let comes_from_a_release = software.arrival.is_some();
    let apart = vote.source_apart()?;
    if comes_from_a_release && matches!(apart, Apart::Unnamed { .. }) {
        return None;
    }
    let ask = vote.another_voter.as_ref().map(|who| {
        let who = who.person();
        format!(" Ask {who}, who voted for it, before you approve.")
    });
    let words = format!("{}{}", says(&apart), ask.unwrap_or_default());
    let (voted, given) = match &apart {
        Apart::Unnamed { given } => (None, Some(given)),
        Apart::Code { voted, given } => (Some(voted), Some(given)),
        Apart::Build => (None, None),
    };
    let voted = voted.map(|source| fact("The vote says", named("voted", source, on, cx), on));
    let given = given.map(|source| fact("Your computer", named("given", source, on, cx), on));
    let has_a_source_to_check = !matches!(apart, Apart::Unnamed { .. });
    let check = has_a_source_to_check.then(|| {
        let check = command(on, "network-core-check", CHECK, cx);
        fact("To compare, run", check, on)
    });
    Some(
        group()
            .child(warning(words, on))
            .children(voted)
            .children(given)
            .children(check),
    )
}
