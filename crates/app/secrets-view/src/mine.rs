//! What the seated account has: its secrets and those others let it read, each a page at a time. Each
//! is read and refused on its own, and both go with the account.
use view::Paged;
use view::prelude::*;

use crate::read::{self, Listed};

pub(crate) struct Mine {
    pub(crate) listed: Paged<Listed, Mine>,
    pub(crate) shared: Paged<Listed, Mine>,
}

impl Mine {
    pub(crate) fn of(account: u64, cx: &mut Context<Self>) -> Self {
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
        Self { listed, shared }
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
}
