//! What the seated account has: its secrets and those others shared with it, each a page at a time,
//! the asks waiting for it, and what this device asked for. Each is read and refused on its own, and all of it goes with the account.
use view::Paged;
use view::prelude::*;

use crate::read::{self, AskedHere, Listed, Waiting};

pub(crate) struct Mine {
    account: u64,
    signer: Vec<u8>,
    pub(crate) listed: Paged<Listed, Mine>,
    pub(crate) shared: Paged<Listed, Mine>,
    pub(crate) waiting: Reread<Vec<Waiting>>,
    pub(crate) here: Reread<Vec<AskedHere>>,
}

impl Mine {
    pub(crate) fn of(account: u64, signer: Vec<u8>, cx: &mut Context<Self>) -> Self {
        let listed = Paged::new(
            move |reading, after| read::listed(reading.host(), account, after),
            |mine: &mut Self| Some(&mut mine.listed),
            cx,
        );
        let shared = Paged::new(
            move |reading, after| read::shared(reading.host(), account, after),
            |mine: &mut Self| Some(&mut mine.shared),
            cx,
        );
        let mut mine = Self {
            account,
            signer,
            listed,
            shared,
            waiting: Reread::default(),
            here: Reread::default(),
        };
        mine.read_waiting(cx);
        mine.read_here(cx);
        mine
    }

    pub(crate) fn read_waiting(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |mine| &mut mine.waiting,
            |mine, reading| read::waiting(reading.host(), mine.account),
            Self::read_waiting,
        );
    }

    pub(crate) fn read_here(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |mine| &mut mine.here,
            |mine, reading| read::here(reading.host(), mine.account, mine.signer.clone()),
            Self::read_here,
        );
    }

    pub(crate) fn read_listed(&mut self, cx: &mut Context<Self>) {
        self.listed.reread(cx);
    }

    pub(crate) fn read_shared(&mut self, cx: &mut Context<Self>) {
        self.shared.reread(cx);
    }

    pub(crate) fn more_listed(&mut self, cx: &mut Context<Self>) {
        self.listed.more(cx);
        cx.notify();
    }

    pub(crate) fn more_shared(&mut self, cx: &mut Context<Self>) {
        self.shared.more(cx);
        cx.notify();
    }

    /// That it has no secret of its own and none is shared with it: said once both were read.
    pub(crate) fn has_none(&self) -> bool {
        [&self.listed, &self.shared].into_iter().all(|secrets| {
            let is_read = !secrets.is_loading() & secrets.failed().is_none();
            is_read & secrets.rows().is_empty()
        })
    }

    pub(crate) fn waits_for(&self, name: &str) -> Vec<Waiting> {
        let waiting = self.waiting.ready().into_iter().flatten();
        waiting.filter(|ask| ask.name == name).cloned().collect()
    }
}
