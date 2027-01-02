//! Which accounts answer calls right now and for whom, as model's UnderWay tells it. It stands apart from the
//! accounts because it moves with every call: a tank and a row ask it each for a part of their own, so a call
//! that begins or ends draws those of its account and nothing around them, and nothing is asked while the page
//! is not drawn.
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Open;
use view::prelude::*;

/// The calls one account answers now.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Working {
    pub calls: u64,
    /// Whom they are asked for, the lowest number first, so a face keeps its place while calls come and go.
    pub askers: BTreeSet<u64>,
}

type Accounts = BTreeMap<(String, String), Working>;

#[derive(Default)]
pub(crate) struct AtWork {
    accounts: Reread<Accounts>,
}

impl AtWork {
    pub(crate) fn drawn(&mut self, is_drawn: bool, cx: &mut Context<Self>) {
        match is_drawn {
            true => self.read(cx),
            false => self.accounts.rest(),
        }
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |at_work| &mut at_work.accounts,
            |_, reading| working(reading.host()),
            Self::read,
        );
    }

    pub(crate) fn of(&self, provider: &str, name: &str) -> Working {
        let accounts = self.accounts.ready();
        let named = (provider.to_owned(), name.to_owned());
        let working = accounts.and_then(|accounts| accounts.get(&named));
        working.cloned().unwrap_or_default()
    }
}

async fn working(host: Host) -> Result<Accounts, Error> {
    let calls = host
        .query_all(|page| model_contract::ask::UnderWay { page })
        .await?;
    let mut accounts = Accounts::new();
    for call in calls.iter().filter_map(Open::read) {
        let named = (call.account.provider, call.account.name);
        let working = accounts.entry(named).or_default();
        working.calls += 1;
        working.askers.extend(call.asker);
    }
    Ok(accounts)
}
