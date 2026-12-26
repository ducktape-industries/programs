//! The open vote for the network's core names another source than this page was given for the same
//! files: whom to ask before voting for it too, and both sources (README).
use valset_contract::protocol::Source;
use view::Div;
use view::prelude::*;

use super::super::{On, group, warning};
use super::turns::copied;
use crate::Software;
use crate::core::Core;
use crate::core::goes::{Apart, ByVote};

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

fn answers(view: &mut Software) -> &mut design::Answers {
    &mut view.answers
}

fn named(whose: &str, source: &Source, on: On, cx: &Context<Software>) -> Div {
    let whole = abi::hex(source.commit.digest());
    let commit = design::short_hex(&whole);
    let heard = format!("commit {}", design::spelled(&commit));
    let id = |part: &str| format!("apps-source-{whose}-{part}");
    let copied = |to_copy: design::ValueToCopy| to_copy.copies(&on.view.answers, answers, cx);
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

pub fn another(on: On, core: &Core, vote: &ByVote, cx: &Context<Software>) -> Option<Div> {
    let leading = vote.leading();
    let is_in = leading.is_some_and(|vote| vote.has_every_vote_of(&core.voices));
    let has_no_vote_to_cast = core.voices.is_empty() || is_in;
    if has_no_vote_to_cast {
        return None;
    }
    let comes_from_a_release = core.arrival.is_some();
    let apart = vote.source_apart()?;
    if comes_from_a_release && matches!(apart, Apart::Unnamed { .. }) {
        return None;
    }
    let ask = vote.another_voter.as_ref().map(|who| {
        let who = who.person();
        format!(" Ask {who}, who voted for it, before you approve.")
    });
    let words = format!("{}{}", says(&apart), ask.unwrap_or_default());
    let fact = |label: &'static str, says: Div| design::fact(label, says, on.ladder, on.theme);
    let (voted, given) = match &apart {
        Apart::Unnamed { given } => (None, Some(given)),
        Apart::Code { voted, given } => (Some(voted), Some(given)),
        Apart::Build => (None, None),
    };
    let voted = voted.map(|source| fact("The vote says", named("voted", source, on, cx)));
    let given = given.map(|source| fact("Your computer", named("given", source, on, cx)));
    let has_a_source_to_check = !matches!(apart, Apart::Unnamed { .. });
    let check = has_a_source_to_check.then(|| {
        let check = copied(on, "apps-core-check", CHECK.to_owned(), cx);
        fact("To compare, run", check)
    });
    Some(
        group()
            .child(warning(words, on))
            .children(voted)
            .children(given)
            .children(check),
    )
}
