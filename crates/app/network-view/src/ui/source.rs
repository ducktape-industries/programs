//! The open vote for the network's core names another source than this page was given for the same
//! files: whom to ask before voting for it too, and both sources (README).
use valset_contract::protocol::Source;
use view::Div;
use view::prelude::*;

use super::{On, code, fact, group, warning};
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

fn named(id: &'static str, source: &Source, on: On) -> Div {
    let commit = design::short_hex(&abi::hex(source.commit.digest()));
    let heard = format!("commit {}", design::spelled(&commit));
    let commit = design::quiet(format!("commit {commit}"), on.theme).id(id);
    div()
        .flex()
        .flex_col()
        .child(code(&source.repository))
        .child(design::read_as(commit, heard))
}

pub fn another(on: On, software: &Software, vote: &ByVote) -> Option<Div> {
    let has_no_vote_to_cast = software.is_in(vote);
    if has_no_vote_to_cast {
        return None;
    }
    let apart = vote.source_apart()?;
    let ask = vote.asked.as_ref().map(|who| {
        let who = who.person();
        format!(" Ask {who}, who voted for it, before you vote.")
    });
    let words = format!("{}{}", says(&apart), ask.unwrap_or_default());
    let (voted, given) = match &apart {
        Apart::Unnamed { given } => (None, Some(given)),
        Apart::Code { voted, given } => (Some(voted), Some(given)),
        Apart::Build => (None, None),
    };
    let voted = voted.map(|source| {
        fact(
            "The vote says",
            named("network-source-voted", source, on),
            on,
        )
    });
    let given = given.map(|source| {
        fact(
            "Your computer",
            named("network-source-given", source, on),
            on,
        )
    });
    let has_a_source_to_check = !matches!(apart, Apart::Unnamed { .. });
    let check = has_a_source_to_check.then(|| fact("To compare, run", code(CHECK), on));
    Some(
        group()
            .child(warning(words, on))
            .children(voted)
            .children(given)
            .children(check),
    )
}
