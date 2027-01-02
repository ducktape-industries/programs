//! Which accounts the page shows and in which order: those that stand one way, those one account added,
//! and each provider's as calls use them, by how much is left or by which fills up next. It is this
//! reader's look at the accounts and nothing of model's, kept with the view: only Move up and Move down
//! write the order calls use.
use std::cmp::Reverse;

use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::words::{Stand, Told};
use crate::{Models, registered};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Sort {
    #[default]
    Use,
    Left,
    Reset,
}

impl Sort {
    pub(crate) const ALL: [Sort; 3] = [Sort::Use, Sort::Left, Sort::Reset];

    pub(crate) fn word(self) -> &'static str {
        match self {
            Sort::Use => say!(order_of_use),
            Sort::Left => say!(most_left_first),
            Sort::Reset => say!(next_reset_first),
        }
    }

    pub(crate) fn slug(self) -> &'static str {
        match self {
            Sort::Use => "use",
            Sort::Left => "left",
            Sort::Reset => "reset",
        }
    }

    /// Where an account stands among its provider's, the least first; alike ones stay in order of use. What
    /// nobody read comes after what is known, and an account out of use last.
    fn place(self, told: &Told) -> (Rank, Reverse<Option<u32>>, u64) {
        let left = &told.left;
        let fills = left.fills.as_ref().map(|fills| fills.at);
        let (rank, part, at) = match self {
            Sort::Use => (Rank::Known, None, 0),
            Sort::Left => match told.standing.stand {
                Stand::Ready => (Rank::Known, left.part, 0),
                Stand::NotReached => (Rank::NotReached, left.part, 0),
                Stand::Limited => {
                    let back = left.back.as_ref().map_or(u64::MAX, |back| back.at);
                    (Rank::Limited, None, back)
                }
                Stand::Waiting => (Rank::Waiting, None, 0),
                Stand::SignedOut | Stand::KeyRefused | Stand::Refused | Stand::NotRunning => {
                    (Rank::OutOfUse, None, 0)
                }
            },
            Sort::Reset => match (told.standing.stand.is_out_of_use(), fills) {
                (true, _) => (Rank::OutOfUse, None, 0),
                (false, Some(at)) => (Rank::Known, None, at),
                (false, None) => (Rank::Unknown, None, 0),
            },
        };
        (rank, Reverse(part), at)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Known,
    Unknown,
    NotReached,
    Limited,
    Waiting,
    OutOfUse,
}

/// What the reader picked. None of the first two shows every account.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Sifted {
    pub stand: Option<Stand>,
    pub adder: Option<u64>,
    pub sort: Sort,
}

impl Sifted {
    fn is_of_the_adder(&self, told: &Told) -> bool {
        self.adder.is_none_or(|adder| adder == told.account.owner)
    }

    pub(crate) fn holds(&self, told: &Told) -> bool {
        let stands = self.stand.is_none_or(|stand| stand == told.standing.stand);
        stands && self.is_of_the_adder(told)
    }

    pub(crate) fn show_all(&mut self) {
        self.stand = None;
        self.adder = None;
    }
}

pub(crate) fn same_provider(one: &Told, next: &Told) -> bool {
    one.account.provider == next.account.provider
}

impl Models {
    /// The accounts of one provider that are shown, in the order they are shown. One a press is answered on
    /// stays in sight until that has ended, whatever became of it.
    pub(crate) fn shown<'a>(&self, same: &'a [Told]) -> Vec<&'a Told> {
        let is_shown =
            |told: &&Told| self.sifted.holds(told) || self.on_row(&registered(told)).is_some();
        let mut shown: Vec<&Told> = same.iter().filter(is_shown).collect();
        shown.sort_by_key(|told| self.sifted.sort.place(told));
        shown
    }

    /// Each standing there is one of, with how many: what a press on it then shows. The one picked stays
    /// though none stands so any more.
    pub(crate) fn standings(&self) -> Vec<(Option<Stand>, usize)> {
        let accounts = self.served.accounts().iter();
        let of_the_adder: Vec<Stand> = accounts
            .filter(|told| self.sifted.is_of_the_adder(told))
            .map(|told| told.standing.stand)
            .collect();
        let counted = |stand: Stand| {
            let count = of_the_adder.iter().filter(|one| **one == stand).count();
            (Some(stand), count)
        };
        let is_there = |(stand, count): &(Option<Stand>, usize)| {
            *count > 0 || (stand.is_some() && *stand == self.sifted.stand)
        };
        let each = Stand::ALL.into_iter().map(counted).filter(is_there);
        std::iter::once((None, of_the_adder.len()))
            .chain(each)
            .collect()
    }

    /// Who added the accounts there are, the reader first.
    pub(crate) fn adders(&self) -> Vec<u64> {
        let accounts = self.served.accounts().iter();
        let mut adders: Vec<u64> = accounts.map(|told| told.account.owner).collect();
        adders.sort_by_key(|adder| (self.me != Some(*adder), *adder));
        adders.dedup();
        adders
    }

    pub(crate) fn show_standing(&mut self, stand: Option<Stand>, cx: &mut Context<Self>) {
        self.sifted.stand = stand;
        cx.notify();
    }

    pub(crate) fn show_all(&mut self, cx: &mut Context<Self>) {
        self.sifted.show_all();
        cx.notify();
    }
}
