//! The moments of one conversation, as harness tells them, newest first.
use abi::open::Open;
use harness_contract::{GistTold, Moment, MomentKind, PageRequest, WhenNoted};
use view::Paged;
use view::Reading;
use view::host::Page;
use view::prelude::*;

pub(crate) const SAID: &[MomentKind] = &[MomentKind::Asked, MomentKind::Posted, MomentKind::Ended];
pub(crate) const ASKED: &[MomentKind] = &[MomentKind::Asked];
pub(crate) const MADE: &[MomentKind] = &[MomentKind::Made];
pub(crate) const REFUSED: &[MomentKind] = &[MomentKind::Refused];

/// A row of a listing: a moment, or that harness has yet to note the conversation. That answer is a row
/// as well, so the listing stands on it and reads the moments by itself once they are noted.
pub(crate) type Told = WhenNoted<Moment>;

pub(crate) fn noted(rows: &[Told]) -> impl DoubleEndedIterator<Item = &Moment> {
    rows.iter().filter_map(|row| match row {
        WhenNoted::Noted(moment) => Some(moment),
        WhenNoted::NotYet => None,
    })
}

pub(crate) fn is_to_come(rows: &[Told]) -> bool {
    rows.last() == Some(&WhenNoted::NotYet)
}

async fn page(
    host: Host,
    conversation: u64,
    kinds: &'static [MomentKind],
    limit: u64,
    mut after: Option<Vec<u8>>,
) -> Result<Page<Told>, Error> {
    loop {
        let asked = harness_contract::ask::Moments {
            thread: conversation,
            kinds: kinds.to_vec(),
            page: PageRequest {
                after: after.take(),
                limit: Some(limit),
            },
        };
        let WhenNoted::Noted(read) = host.query(asked).await? else {
            return Ok((vec![WhenNoted::NotYet], None));
        };
        let moments = read.items.iter().filter_map(Open::read);
        let moments: Vec<Told> = moments.map(WhenNoted::Noted).collect();
        let tells_some = !moments.is_empty() || read.next.is_none();
        if tells_some {
            return Ok((moments, read.next));
        }
        after = read.next;
    }
}

pub(crate) fn paged<V: 'static>(
    conversation: u64,
    kinds: &'static [MomentKind],
    limit: u64,
    at: impl Fn(&mut V) -> Option<&mut Paged<Told, V>> + 'static,
    cx: &mut Context<V>,
) -> Paged<Told, V> {
    let ask =
        move |reading: &Reading, after| page(reading.host(), conversation, kinds, limit, after);
    Paged::new(ask, at, cx)
}

pub(crate) fn links(moment: &Moment) -> Vec<String> {
    let told = moment.told.iter().filter_map(Open::read);
    let links = told.flat_map(|told| match told {
        GistTold::CameBack { links, .. } => links,
        _ => Vec::new(),
    });
    links.collect()
}
