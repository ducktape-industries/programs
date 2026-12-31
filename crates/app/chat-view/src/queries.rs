//! Typed reads of the chat program. Every list takes a `PageRequest` and answers a
//! `PageResponse`; `next` is the cursor of the page after it.
use crate::ChannelInfo;
use crate::delivered::Outcome;
use abi::open::Open;
use chat_contract::{LinkId, PageRequest, Principal, ask};
use identity_role::ask::Find;
use identity_role::{Known, Nature, Standing, Which};
use messaging_trait::{Head, Message, PageResponse, Within};
use std::collections::{BTreeMap, BTreeSet};
use view::accounts::Names;
use view::prelude::*;

fn page(after: Option<Vec<u8>>, limit: usize) -> PageRequest {
    PageRequest {
        after,
        limit: Some(limit as u64),
    }
}

pub(crate) async fn channels(
    host: Host,
    reader: Option<Principal>,
) -> Result<Vec<ChannelInfo>, Error> {
    let listed = host.query_all(|page| ask::Rooms {
        reader: reader.clone(),
        page,
        heads: false,
    });
    Ok(crate::listed::rooms(listed.await?))
}

pub(crate) async fn link_names(
    host: Host,
    links: BTreeSet<LinkId>,
) -> Result<BTreeMap<LinkId, String>, Error> {
    let asked = links.into_iter().map(|link| {
        let asked = crosspond_trait::ask::Link { link, role: None };
        (link, host.query(asked))
    });
    let asked: Vec<_> = asked.collect();
    let mut named = BTreeMap::new();
    for (link, linked) in asked {
        let linked = linked.await?;
        named.extend(linked.and_then(|linked| Some((link, linked.called?))));
    }
    Ok(named)
}

/// Whom direct rooms are with: accounts here, and users of linked networks.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Peers {
    here: BTreeSet<u64>,
    afar: BTreeSet<(LinkId, u64)>,
}

impl Peers {
    pub(crate) fn of<'a>(mine: u64, rooms: impl IntoIterator<Item = &'a str>) -> Peers {
        let mut peers = Peers::default();
        for room in rooms {
            peers.here.extend(crate::names::dm_peer_of(mine, room));
            let afar = chat_contract::foreign_dm_peers(room);
            let afar = afar.filter(|(account, _, _)| *account == mine);
            peers
                .afar
                .extend(afar.map(|(_, link, theirs)| (link, theirs)));
        }
        peers
    }

    pub(crate) fn covers(&self, others: &Peers) -> bool {
        self.here.is_superset(&others.here) && self.afar.is_superset(&others.afar)
    }

    pub(crate) async fn names(self, host: Host) -> Result<Names, Error> {
        let asked = self.afar.into_iter().map(|(link, account)| {
            let asked = identity_role::ask::OfForeign { link, account };
            ((link, account), host.query(asked))
        });
        let asked: Vec<_> = asked.collect();
        let mut peers = self.here;
        let mut issued = Vec::new();
        for (afar, here) in asked {
            let here = here.await?;
            peers.extend(here);
            issued.push((afar, here));
        }
        let mut names = view::accounts::named(&host, peers).await?;
        for (afar, here) in issued {
            names.learn_issued(afar, here);
        }
        Ok(names)
    }
}

pub(crate) async fn managed(host: Host, by: u64) -> Result<Vec<u64>, Error> {
    let managed = host.query_all(|page| Find {
        which: Which::ManagedBy(by),
        page,
    });
    let acts = |account: &Known| {
        let standing = Standing::Active;
        account.nature() == Some(Nature::Agent { standing })
    };
    let managed = managed.await?.into_iter().filter_map(|known| known.read());
    let agents = managed.filter(acts).map(|account| account.number);
    Ok(agents.collect())
}

pub(crate) fn spoken_by_room(spoken: PageResponse<Open<Head>>) -> BTreeMap<String, u64> {
    let heads = spoken.items.iter().filter_map(Open::read);
    heads
        .filter_map(|head| Some((room_of(&head)?, head.said_at?)))
        .collect()
}

pub(crate) fn room_of(head: &Head) -> Option<String> {
    chat_contract::room_of(&head.at.resource.key())
}

pub(crate) async fn deliveries(
    host: Host,
    channel_id: String,
    message_ids: Vec<String>,
) -> Result<BTreeMap<String, Outcome>, Error> {
    let asked = ask::Deliveries {
        channel_id: channel_id.clone(),
        message_ids,
    };
    let told = host.query(asked).await?;
    if told.is_empty() {
        return Ok(BTreeMap::new());
    }
    let asked = ask::DeliveredOver {
        channel_id,
        message_ids: told.iter().map(|(message, _)| message.clone()).collect(),
    };
    let over: BTreeMap<String, LinkId> = host.query(asked).await?.into_iter().collect();
    let named = link_names(host, over.values().copied().collect()).await?;
    let outcomes = told.into_iter().map(|(message, delivery)| {
        let over = over.get(&message).and_then(|link| named.get(link)).cloned();
        (message, Outcome { delivery, over })
    });
    Ok(outcomes.collect())
}

pub(crate) async fn search_hits(
    host: Host,
    text: String,
    mut after: Option<Vec<u8>>,
    screenful: usize,
) -> Result<(Vec<Message>, Option<Vec<u8>>), Error> {
    loop {
        let asked = messaging_trait::ask::Find {
            text: text.clone(),
            within: Within::Everywhere,
            page: page(after, screenful),
        };
        let found = host.query(asked).await?;
        let is_shown = !found.items.is_empty() || found.next.is_none();
        if is_shown {
            return Ok((found.items, found.next));
        }
        after = found.next;
    }
}
