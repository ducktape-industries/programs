//! The Accounts tab: the accounts identity lists, as far as its list is scrolled, and how many
//! transactions activity counts for those of the page in sight.
use std::ops::Range;

use activity_contract::Used;
use identity_contract::Account;
use view::Paged;
use view::design::wanted::Wanted;
use view::prelude::*;

use crate::queries;

const PAGE: usize = queries::PAGE as usize;

#[derive(Clone, PartialEq)]
struct Counted {
    of: Vec<u64>,
    used: Vec<Used>,
}

pub(crate) struct AccountList {
    pub(crate) accounts: Paged<Account, AccountList>,
    counted: Reread<Counted>,
    in_sight: Range<usize>,
    sight: Wanted<Range<usize>>,
    _heeding: Task<()>,
}

impl AccountList {
    pub(crate) fn open(cx: &mut Context<Self>) -> Self {
        let accounts = Paged::new(
            |reading, after| queries::listed(reading.host(), after),
            |list: &mut Self| Some(&mut list.accounts),
            cx,
        );
        let sight = Wanted::default();
        Self {
            accounts: accounts.on_moved(Self::count),
            counted: Reread::default(),
            in_sight: 0..0,
            _heeding: cx.heed(&sight, |list: &mut Self, page, cx| {
                list.in_sight = page;
                list.count(cx);
            }),
            sight,
        }
    }

    pub(crate) fn ask(&mut self, cx: &mut Context<Self>) {
        if self.counted.failed().is_some() {
            self.counted = Reread::default();
        }
        self.accounts.reread(cx);
        self.count(cx);
    }

    pub(crate) fn rest(&mut self) {
        self.accounts.rest();
        self.counted.rest();
    }

    pub(crate) fn show(&self, rows: Range<usize>) {
        let page = rows.start / PAGE * PAGE..rows.end.next_multiple_of(PAGE);
        let is_measured_alone = rows.len() == 1 && self.accounts.count() > 1;
        self.accounts.show(rows);
        if !is_measured_alone {
            self.sight.note(|noted| {
                let is_news = page != self.in_sight;
                *noted = page;
                is_news
            });
        }
    }

    pub(crate) fn sent_by(&self, number: u64) -> Option<u64> {
        let counted = self.counted.ready()?;
        let used = counted.used.iter();
        let its = used.filter(|used| used.account == number);
        counted
            .of
            .contains(&number)
            .then(|| its.map(|used| used.frames).sum())
    }

    fn count(&mut self, cx: &mut Context<Self>) {
        let reached = self.accounts.rows().iter().skip(self.in_sight.start);
        let of: Vec<u64> = reached
            .take(self.in_sight.len())
            .map(|account| account.number)
            .collect();
        if of.is_empty() {
            return;
        }
        let accounts = of.clone();
        cx.stand(
            self,
            |list| &mut list.counted,
            activity_contract::ask::UsedBy { accounts },
            move |used| Counted {
                of: of.clone(),
                used,
            },
            |_, _| {},
        );
    }
}
