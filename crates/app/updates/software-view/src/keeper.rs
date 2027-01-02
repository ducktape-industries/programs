//! What the pane of an app this network made says of it beside its state: who holds its name, who put
//! the running code on and when, and where each of its codes was built from (README).
use std::collections::BTreeMap;

use program::source::{self, Source};
use programs_role::Holder;
use schedule_view::Reader;
use view::prelude::*;
use vote_view::who;

use crate::alone::{self, May};
use crate::pack::{Codes, Pack};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    /// None where nobody holds the name.
    pub keeper: Option<Keeper>,
    /// What the app does here lets nobody change it alone, whoever holds it.
    pub is_always_approved: bool,
    pub may: May,
    pub brought: Option<Brought>,
    pub sources: BTreeMap<String, Source>,
}

/// Who holds an app's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Keeper {
    /// Every change of it is for whoever approves changes here.
    Approvers,
    Accounts {
        others: Vec<String>,
        is_the_reader: bool,
    },
    Team {
        name: String,
        is_the_reader: bool,
    },
}

/// The change that put the running code on, `by` none where it was approved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brought {
    pub time: u64,
    pub by: Option<String>,
}

/// None for an app that this network did not make.
pub async fn read(
    host: &Host,
    reader: &Reader,
    pack: &Pack,
    app: &str,
) -> Result<Option<Kept>, Error> {
    if !pack.is_own(app) {
        return Ok(None);
    }
    let names = [app.to_owned()];
    let (under, may, sources) = futures::join!(
        schedule_view::all_of_each(host, &names),
        alone::may(host, reader, pack, app),
        sources(host, pack, app),
    );
    let under = under?.into_iter().flatten().next();
    let brought = under.as_ref().and_then(|under| under.brought.0);
    let brought = match brought {
        Some(brought) => Some(Brought {
            time: brought.time,
            by: match brought.by {
                Some(account) => Some(who::name(host, account).await?),
                None => None,
            },
        }),
        None => None,
    };
    let (holder, makes_names) =
        under.map_or((None, None), |under| (under.holder, under.makes_names));
    let roles = pack.roles.iter().cloned().collect();
    let held = schedule_view::held_by(host, &roles, app, holder).await?;
    let keeper = match held.holder.or(makes_names) {
        Some(holder) => keeper(host, reader, holder).await?,
        None => None,
    };
    Ok(Some(Kept {
        keeper,
        is_always_approved: held.changer == Some(Holder::Vote),
        may: may?,
        brought,
        sources,
    }))
}

async fn keeper(host: &Host, reader: &Reader, holder: Holder) -> Result<Option<Keeper>, Error> {
    let accounts = match holder {
        Holder::Account(account) => vec![account],
        Holder::Accounts(accounts) => accounts,
        Holder::Group(group) => {
            let group = schedule_view::group(host, reader, group).await?;
            return Ok(group.map(|group| Keeper::Team {
                name: group.name,
                is_the_reader: group.has_the_reader,
            }));
        }
        Holder::Key(_) | Holder::Vote => return Ok(Some(Keeper::Approvers)),
    };
    let is_the_reader = |account: &u64| Some(*account) == reader.account;
    let mut others = Vec::new();
    for account in accounts.iter().filter(|account| !is_the_reader(account)) {
        others.push(who::name(host, *account).await?);
    }
    Ok(Some(Keeper::Accounts {
        others,
        is_the_reader: accounts.iter().any(is_the_reader),
    }))
}

/// Where each code the pane names was built from, as it states. Code built from no commit states none.
async fn sources(host: &Host, pack: &Pack, app: &str) -> BTreeMap<String, Source> {
    let runs = pack.runs.get(app);
    let live = runs.map(|runs| &runs.code);
    let before = runs.and_then(|runs| runs.before.as_ref());
    let before = before.map(|before| &before.code);
    let offered = pack.offer(app).map(|offer| &offer.code);
    let mut codes = Codes::of(host);
    let named = [live, before, offered].into_iter().flatten();
    codes.read_at_once(named.clone(), source::SECTION).await;
    let mut sources = BTreeMap::new();
    for code in named {
        let stated = codes.section(code, source::SECTION).await;
        let stated = stated.ok().flatten();
        let stated = stated.and_then(|stated| abi::decode::<Source>(&stated).ok());
        sources.extend(stated.map(|source| (code.clone(), source)));
    }
    sources
}
