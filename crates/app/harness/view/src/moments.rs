//! The moments of one conversation, as harness tells them, newest first.
use abi::open::Open;
use harness_contract::{GistTold, Moment, MomentKind, PageRequest, WhenNoted};
use view::Paged;
use view::Reading;
use view::host::Page;
use view::prelude::*;

pub(crate) const SAID: &[MomentKind] = &[MomentKind::Asked, MomentKind::Posted, MomentKind::Ended];
/// What stands in a record with the work between folded away.
pub(crate) const EVERY: &[MomentKind] = &[
    MomentKind::Asked,
    MomentKind::Posted,
    MomentKind::Ended,
    MomentKind::News,
];
pub(crate) const ASKED: &[MomentKind] = &[MomentKind::Asked];
pub(crate) const MADE: &[MomentKind] = &[MomentKind::Made];
pub(crate) const REFUSED: &[MomentKind] = &[MomentKind::Refused];

/// A row of a listing: a moment, or that harness has yet to note the conversation. That answer is a row
/// as well, so the listing stands on it and reads the moments by itself once they are noted.
pub(crate) type Told<T = Moment> = WhenNoted<T>;

pub(crate) fn noted<T>(rows: &[Told<T>]) -> impl DoubleEndedIterator<Item = &T> {
    rows.iter().filter_map(|row| match row {
        WhenNoted::Noted(moment) => Some(moment),
        WhenNoted::NotYet => None,
    })
}

pub(crate) fn is_to_come<T>(rows: &[Told<T>]) -> bool {
    matches!(rows.last(), Some(WhenNoted::NotYet))
}

async fn page<T>(
    read_as: fn(Moment) -> T,
    host: Host,
    conversation: u64,
    kinds: &'static [MomentKind],
    limit: u64,
    mut after: Option<Vec<u8>>,
) -> Result<Page<Told<T>>, Error> {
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
        let moments: Vec<_> = moments.map(read_as).map(WhenNoted::Noted).collect();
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
    paged_as(conversation, kinds, limit, std::convert::identity, at, cx)
}

pub(crate) fn paged_as<T: Clone + PartialEq + 'static, V: 'static>(
    conversation: u64,
    kinds: &'static [MomentKind],
    limit: u64,
    read_as: fn(Moment) -> T,
    at: impl Fn(&mut V) -> Option<&mut Paged<Told<T>, V>> + 'static,
    cx: &mut Context<V>,
) -> Paged<Told<T>, V> {
    let ask = move |reading: &Reading, after| {
        page(read_as, reading.host(), conversation, kinds, limit, after)
    };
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
