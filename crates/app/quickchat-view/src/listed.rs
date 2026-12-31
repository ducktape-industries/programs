//! The device opens a quickchat's encrypted name. Where no such name was given it uses the earlier
//! title in the clear, or opens the first line said in the quickchat where it has neither.
use conversations_sealed::talk as agent_talk;
use conversations_sealed::talk::Called as Opened;
use encryption_role::device::Keys;
use futures::future::{join_all, try_join_all};
use messaging_trait::Block;
use quickchat_contract::{QuickchatId, QuickchatRow, ask};
use std::collections::{BTreeMap, BTreeSet};
use view::prelude::*;

use crate::Shown;

/// A sealed title with no text is unread here, not an invitation to use an older public name.
/// `shut` holds the key versions this device still needs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Called {
    pub(crate) title: Option<String>,
    pub(crate) sealed: bool,
    pub(crate) shut: BTreeSet<u32>,
}

/// What each of these is called, by the title it has in the clear where it was given no other name since.
pub(crate) async fn called(
    host: &Host,
    runs_as: &str,
    titled: Vec<(QuickchatId, Option<String>)>,
) -> Result<BTreeMap<QuickchatId, Called>, Error> {
    if titled.is_empty() {
        return Ok(BTreeMap::new());
    }
    let page = quickchat_contract::PageRequest::first(titled.len() as u64);
    let quickchats = titled.iter().map(|(id, _)| *id).collect();
    let names = host.query(ask::Names { quickchats, page }).await?;
    let names: BTreeMap<QuickchatId, Option<String>> = names.items.into_iter().collect();
    let keys = &Keys(host.clone());
    let called = titled.into_iter().map(async |(id, title)| {
        let name = names.get(&id);
        let at = quickchat_contract::resource(runs_as, id);
        let opened = match (name, &title) {
            (None, _) => Ok(Opened::Shut(BTreeSet::new())),
            (Some(None), Some(_)) => Ok(Opened::Nothing),
            (Some(name), _) => {
                agent_talk::called(
                    host,
                    keys,
                    &at,
                    name.as_deref(),
                    quickchat_contract::first_line,
                )
                .await
            }
        };
        let opened = opened.unwrap_or_else(|refused| {
            host.log(format!("Quickchat: a name was not opened: {refused}"));
            Opened::Shut(BTreeSet::new())
        });
        let called = match opened {
            Opened::By(name) => Called {
                title: Some(name),
                sealed: true,
                shut: BTreeSet::new(),
            },
            Opened::Nothing => Called {
                title,
                ..Called::default()
            },
            Opened::Shut(shut) => Called {
                title: None,
                sealed: true,
                shut,
            },
        };
        (id, called)
    });
    Ok(join_all(called).await.into_iter().collect())
}

pub(crate) async fn shown(
    host: &Host,
    runs_as: &str,
    rows: &[QuickchatRow],
) -> Result<Vec<Shown>, Error> {
    let titled = rows.iter().map(|row| (row.id, clear_title(row)));
    let mut called = called(host, runs_as, titled.collect()).await?;
    let shown = rows.iter().map(|row| {
        let Called {
            title,
            shut,
            sealed,
        } = called.remove(&row.id).unwrap_or_default();
        Shown {
            id: row.id,
            agent: row.agent,
            named: title,
            sealed,
            shut,
        }
    });
    Ok(shown.collect())
}

pub(crate) fn clear_title(row: &QuickchatRow) -> Option<String> {
    row.title.as_ref().map(|title| title.text.clone())
}

/// What the reader found on this page and which keys are still to come, even for talks with no hit yet.
pub(crate) async fn found_in(
    host: &Host,
    runs_as: &str,
    rows: Vec<QuickchatRow>,
    holds: &impl Fn(&[Block]) -> bool,
) -> Result<Vec<(QuickchatRow, agent_talk::Found)>, Error> {
    let keys = &Keys(host.clone());
    let found = rows.into_iter().map(async |row| {
        let at = quickchat_contract::resource(runs_as, row.id);
        let found = agent_talk::newest_matching(host, keys, &at, holds).await?;
        Ok((row, found))
    });
    try_join_all(found).await
}
