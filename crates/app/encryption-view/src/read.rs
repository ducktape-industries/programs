//! What the page reads, as plain rows it draws: a page of the things the account opens, each by the
//! name its program gives it, and a page of who opens one.
use conversations_contract::Address;
use encryption_contract::{CopyState, Held, Opener, PageRequest, Resource, ask};
use futures::future::join_all;
use view::host::Page;
use view::prelude::*;

const PAGE: u64 = 50;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Thing {
    pub(crate) of: Resource,
    pub(crate) name: String,
    pub(crate) state: CopyState,
}

fn unnamed(of: &Resource) -> String {
    format!("{} {}", of.kind, of.id)
}

async fn thing(host: &Host, held: Held) -> Thing {
    let at = Address::of(held.thing.clone());
    let label = host.query(conversations_contract::ask::PlaceLabel { at });
    let label = label.await.ok().flatten();
    Thing {
        name: label.map_or_else(|| unnamed(&held.thing), |label| label.title),
        of: held.thing,
        state: held.state,
    }
}

pub(crate) async fn things(host: Host, after: Option<Vec<u8>>) -> Result<Page<Thing>, Error> {
    let page = PageRequest::resume(after, PAGE);
    let held = host.query(ask::Things { page }).await?;
    let named = held.items.into_iter().map(|held| thing(&host, held));
    Ok((join_all(named).await, held.next))
}

pub(crate) async fn openers(
    host: Host,
    of: Resource,
    after: Option<Vec<u8>>,
) -> Result<Page<Opener>, Error> {
    let page = PageRequest::resume(after, PAGE);
    let openers = host.query(ask::Openers { thing: of, page }).await?;
    Ok(openers.map_or_else(Default::default, |page| (page.items, page.next)))
}
