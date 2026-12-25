//! What the seated account has: its secrets a page at a time, the asks waiting for it, and what this
//! device asked for. Each is read and refused on its own, and all of it goes with the account.
use view::Paged;
use view::prelude::*;

use crate::read::{self, AskedHere, Listed, Waiting};

pub(crate) struct Mine {
    owner: u64,
    signer: Vec<u8>,
    pub(crate) listed: Paged<Listed, Mine>,
    pub(crate) waiting: Reread<Vec<Waiting>>,
    pub(crate) here: Reread<Vec<AskedHere>>,
}

impl Mine {
    pub(crate) fn of(owner: u64, signer: Vec<u8>, cx: &mut Context<Self>) -> Self {
        let listed = Paged::new(
            move |reading, after| read::listed(reading.host(), owner, after),
            |mine: &mut Self| Some(&mut mine.listed),
            cx,
        );
        let mut mine = Self {
            owner,
            signer,
            listed,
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
            |mine, reading| read::waiting(reading.host(), mine.owner),
            Self::read_waiting,
        );
    }

    pub(crate) fn read_here(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |mine| &mut mine.here,
            |mine, reading| read::here(reading.host(), mine.owner, mine.signer.clone()),
            Self::read_here,
        );
    }

    pub(crate) fn read_listed(&mut self, cx: &mut Context<Self>) {
        self.listed.reread(cx);
    }

    pub(crate) fn more(&mut self, cx: &mut Context<Self>) {
        self.listed.more(cx);
        cx.notify();
    }

    pub(crate) fn waits_for(&self, name: &str) -> Vec<Waiting> {
        let waiting = self.waiting.ready().into_iter().flatten();
        waiting.filter(|ask| ask.name == name).cloned().collect()
    }
}
