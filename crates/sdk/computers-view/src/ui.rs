//! How a page words a program's part on computers.
use halo_role::{Capability, Op, asks_to};
use view::Div;
use view::design::Ladder;
use view::prelude::*;

use crate::Row;

impl Row {
    /// Why a page offers nobody that vote, where it would let the program do what this build has no word for.
    pub fn unnamed(&self) -> Option<&'static str> {
        let Some(Op::Permit { add, optional, .. }) = &self.lacks else {
            return None;
        };
        unnamed(&add.grants).or_else(|| unnamed(optional))
    }

    /// What its code could do beside its work, which it does without that too.
    pub fn offers(&self) -> impl Iterator<Item = String> {
        let offered = match &self.lacks {
            Some(Op::Permit { optional, .. }) => optional.as_slice(),
            _ => &[],
        };
        offered.iter().copied().map(if_allowed)
    }

    pub fn asks(&self) -> Vec<String> {
        let Some(Op::Permit { add, .. }) = &self.lacks else {
            return Vec::new();
        };
        let grants = add.grants.iter().map(|grant| asks_to(*grant).to_owned());
        let targets = add.targets.iter().map(|target| writes_to(target));
        let asks: Vec<String> = grants.chain(targets).chain(self.offers()).collect();
        match asks.is_empty() {
            true => vec![say!(run_there).to_owned()],
            false => asks,
        }
    }
}

/// Why nobody is asked to agree to `powers`: this build has no word for one of them.
pub fn unnamed(powers: &[Capability]) -> Option<&'static str> {
    let is_unsaid = |power: &Capability| matches!(power, Capability::Other(_));
    let is_unnamed = powers.iter().any(is_unsaid);
    is_unnamed.then(|| say!(it_asks_for_something_this))
}

pub fn if_allowed(power: Capability) -> String {
    say!(grant_it_runs_without, grant = asks_to(power))
}

pub fn writes_to(target: &str) -> String {
    say!(write_to_target_signed_as, target)
}

/// The reader's own computer by the fingerprint the app's card asks about it by, and anybody else's by its key, as
/// Nodes shows it.
pub fn called(node: &[u8], is_the_readers: bool) -> String {
    match is_the_readers {
        true => design::fingerprint(node),
        false => design::short_hex(&abi::hex(node)),
    }
}

pub fn asked(words: String, ladder: &Ladder) -> Div {
    div()
        .flex()
        .gap(design::space::SM)
        .text_type(ladder.secondary)
        .child("·")
        .child(div().flex_1().min_w_0().child(words))
}
