//! The links that open one thing of a program to somebody with no account: those identity lists for it,
//! what a new one takes on this network, and the sheet a view shows them in (README).

#[macro_use(as_is, say)]
extern crate view as _;

use std::collections::BTreeMap;

use abi::carrier::valset::FOUND_BY_LINK;
use abi::open::Open;
use files_sealed::settings::{self, Field, Shared, Sharing};
use identity_role::{EphemeralKey, ListedKey, Op as Identity, PageRequest, ResourceAddress, ask};
use ownership_role::{WhichGroup, ask::GroupWith, lists_any};
use profile_trait::{LINKS, Value};
use validators_role::{BROWSERS_BY_ADDRESS, Computer, Motion, QueryPolicy, WhichComputers};
use view::accounts::Principal;
use view::block_clock::BlockClock;
use view::prelude::*;
use view::{Reread, Task};
use vote_view::open as votes;
use vote_view::voters::Voters;

mod acts;
mod approval;
#[cfg(test)]
mod tests;
pub mod ui;

const AT_ONCE: u64 = 50;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
const DAYS: [u64; 3] = [1, 7, 30];
const A_WEEK: usize = 1;
const PASSWORDS: &str = "links/";

/// What stands after a thing's own link where a link opens this sheet over it ([`leads_to`]).
pub const SHEET: &str = "public-link";

/// One thing a program shows outside: where it is, and what people here call it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thing {
    pub place: ResourceAddress,
    pub name: String,
}

/// What a view keeps of the links to the thing it shows: those identity lists, and once the sheet is open
/// what a new one takes here and what the reader does with them.
#[derive(Default)]
pub struct OpenLinks {
    thing: Option<Thing>,
    /// Where a link leads to this sheet, until the view shows that thing or goes on to another.
    awaited: Option<ResourceAddress>,
    listed: Reread<Listed>,
    ways: Reread<Ways>,
    is_shown: bool,
    makes_another: bool,
    more: u64,
    days: Option<usize>,
    acting: Option<Acting>,
    ends: Option<Vec<u8>>,
    slid: design::Slid,
    refused: Option<String>,
    answers: design::Answers,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Listed {
    links: Vec<ListedKey>,
    is_cut: bool,
}

/// What making and ending a link takes on this network, for this reader.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Ways {
    is_closed: bool,
    /// The address of the page that opens the network's links, where it names one.
    page: Option<String>,
    operates: bool,
    votes: votes::Open,
    voters: Voters,
    names: BTreeMap<u64, String>,
    now: u64,
    /// Whether whoever opens a link may be led to the computer the network runs on, which shows its address.
    leads_home: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Act {
    Makes,
    Ends(Vec<u8>),
}

struct Acting {
    act: Act,
    has_landed: bool,
    _sending: Task<()>,
}

/// What an open vote would do to the links of the thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asks<'a> {
    Opens { until: u64 },
    Ends(&'a [u8]),
}

/// A view that shows a thing with its links: where it keeps them, who reads it and on which network.
/// The links' passwords stand among its shared settings, so it opens those with [`kept`] among their
/// fields, at the latest as [`Shares::keeps_passwords`] asks for it, once the sheet opens.
pub trait Shares: Sharing {
    fn links(&mut self) -> &mut OpenLinks;
    fn reader(&self) -> Option<u64>;
    fn chain(&self) -> &str;
    fn keeps_passwords(&mut self, _cx: &mut Context<Self>) {}
}

/// The field of a view's shared settings that keeps the passwords.
pub fn kept() -> Field {
    settings::children(PASSWORDS, settings::Kind::Text)
}

fn password_at(key: &[u8]) -> String {
    format!("{PASSWORDS}{}", abi::hex(key))
}

impl OpenLinks {
    /// Whether somebody with no account is let at the thing now.
    pub fn is_open(&self) -> bool {
        self.links().iter().any(|link| link.opens)
    }

    /// Whether what the view shows is a thing that links open, on a network that has such links.
    pub fn has_a_thing(&self) -> bool {
        self.thing.is_some() & !self.are_left_out()
    }

    /// Whether the program at identity's role keeps no links.
    fn are_left_out(&self) -> bool {
        let unread = self.listed.unread();
        unread.is_some_and(|refused| refused.code == error::code::UNSUPPORTED)
    }

    pub fn is_shown(&self) -> bool {
        self.is_shown
    }

    fn page(&self) -> Option<&str> {
        self.ways.ready()?.page.as_deref()
    }

    fn links(&self) -> &[ListedKey] {
        self.listed.ready().map_or(&[], |listed| &listed.links)
    }

    fn days(&self) -> usize {
        self.days.unwrap_or(A_WEEK)
    }

    /// The day a link asked for now opens until, which counts from the ask and not from its approval.
    fn until(&self, now: u64) -> u64 {
        now + DAYS[self.days()] * DAY_MS
    }

    fn does(&self, act: &Act) -> bool {
        self.acting
            .as_ref()
            .is_some_and(|acting| acting.act == *act)
    }

    /// The open votes about the thing's links, with what each would do.
    fn asked<'a>(&'a self, votes: &'a [votes::Vote]) -> Vec<(Asks<'a>, &'a votes::Vote)> {
        let Some(thing) = &self.thing else {
            return Vec::new();
        };
        let asked = votes.iter().filter_map(|vote| {
            let mut motions = vote.motions().into_iter();
            let asks = motions.find_map(|motion| self.asks(&thing.place, &motion))?;
            Some((asks, vote))
        });
        asked.collect()
    }

    fn asks(&self, place: &ResourceAddress, motion: &Motion) -> Option<Asks<'_>> {
        let Motion::Role { role, op } = motion else {
            return None;
        };
        if role != abi::role::IDENTITY {
            return None;
        }
        match abi::decode(op).ok()? {
            Identity::SetEphemeralKey {
                opens: Some(opens), ..
            } => {
                let until = opens.until;
                (opens.place == *place).then_some(Asks::Opens { until })
            }
            Identity::SetEphemeralKey { key, opens: None } => {
                let mut open = self.links().iter().filter(|link| link.opens);
                let link = open.find(|link| link.key.key == key)?;
                Some(Asks::Ends(&link.key.key))
            }
            _ => None,
        }
    }
}

impl Ways {
    /// Whether `reader` ends `link` with an op of her own.
    fn ends(&self, link: &EphemeralKey, reader: Option<u64>) -> bool {
        let is_hers = link.by.is_some() & (link.by == reader);
        is_hers | self.operates
    }

    /// Whether `reader` gets `link` ended: by an op of her own, or by asking the validators for one
    /// that their vote opened.
    fn gets_ended(&self, link: &EphemeralKey, reader: Option<u64>) -> bool {
        let by_the_vote = link.by.is_none();
        reader.is_some() & (by_the_vote | self.ends(link, reader))
    }

    /// Whether what the reader asks the vote for passes with the press, so that nobody is asked.
    fn pass_at_once(&self) -> bool {
        self.voters.pass_at_once(self.votes.needed)
    }
}

/// Has `view` show the links of `thing`, none where what it shows opens to nobody outside. A view
/// calls it as it settles, so the links are those of what stands on its screen.
pub fn settle<V: Shares>(view: &mut V, thing: Option<Thing>, cx: &mut Context<V>) {
    let place = |thing: &Option<Thing>| thing.as_ref().map(|thing| thing.place.clone());
    let shown = place(&thing);
    let links = view.links();
    if place(&links.thing) != shown {
        let is_ahead = |awaited: &ResourceAddress| shown.as_ref().is_none_or(|at| at == awaited);
        *links = OpenLinks {
            awaited: links.awaited.take().filter(is_ahead),
            ..OpenLinks::default()
        };
    }
    links.thing = thing;
    let Some(place) = shown else {
        return;
    };
    if links.awaited.as_ref() == Some(&place) {
        links.awaited = None;
        open(view, cx);
    }
    list(view, place, cx);
}

fn list<V: Shares>(view: &mut V, place: ResourceAddress, cx: &mut Context<V>) {
    let links = view.links();
    let wanted = AT_ONCE.saturating_mul(links.more.saturating_add(1));
    let listed = ask::EphemeralKeys {
        place: Some(place),
        page: PageRequest::first(wanted),
    };
    cx.stand(
        view,
        |view| &mut view.links().listed,
        listed,
        |page| Listed {
            links: page.items.iter().filter_map(Open::read).collect(),
            is_cut: page.next.is_some(),
        },
        |view, cx| {
            let links = view.links();
            let unread = links.listed.unread().filter(|_| !links.are_left_out());
            if let Some(refused) = unread {
                cx.log_refused("the links that open what is shown", refused);
            }
            reads_ways_anew(view, cx);
        },
    );
}

/// Opens the sheet over the thing at `place` as soon as the view shows it: a link that ends in [`SHEET`]
/// was opened.
pub fn leads_to<V: Shares>(view: &mut V, place: ResourceAddress, cx: &mut Context<V>) {
    view.links().awaited = Some(place);
    cx.notify();
}

pub fn open<V: Shares>(view: &mut V, cx: &mut Context<V>) {
    view.keeps_passwords(cx);
    let links = view.links();
    links.listed.ask_anew();
    links.is_shown = true;
    links.refused = None;
    reads_ways_anew(view, cx);
    cx.notify();
}

pub fn close<V: Shares>(view: &mut V, cx: &mut Context<V>) {
    let links = view.links();
    links.is_shown = false;
    links.makes_another = false;
    links.ways = Reread::default();
    links.more = 0;
    links.ends = None;
    links.refused = None;
    cx.notify();
}

fn shows_more<V: Shares>(view: &mut V, cx: &mut Context<V>) {
    view.links().more += 1;
    cx.notify();
}

fn reads_ways_anew<V: Shares>(view: &mut V, cx: &mut Context<V>) {
    let links = view.links();
    if links.is_shown {
        links.ways.ask_anew();
        read_ways(view, cx);
    }
}

fn read_ways<V: Shares>(view: &mut V, cx: &mut Context<V>) {
    cx.reread_then(
        view,
        |view| &mut view.links().ways,
        |view, reading| {
            let openers = view.links().links().iter();
            let openers = openers.filter_map(|link| link.key.by).collect();
            ways(reading.host(), view.reader(), openers)
        },
        read_ways,
        acts::shows_what_came,
    );
}

async fn ways(host: Host, reader: Option<u64>, openers: Vec<u64>) -> Result<Ways, Error> {
    let host = &host;
    let operates = async {
        match reader {
            Some(account) => {
                let owners = GroupWith::listing(WhichGroup::Owners, account);
                host.query(owners).await.map(lists_any)
            }
            None => Ok(false),
        }
    };
    let leads_home = async {
        let of = WhichComputers::Epoch;
        let computers = host.query_all(|page| validators_role::ask::Computers {
            of: of.clone(),
            page,
        });
        let computers = computers.await?;
        let mut computers = computers.iter().filter_map(Open::read);
        let leads_home = |computer: Computer| {
            computer.says(FOUND_BY_LINK) && !computer.says(BROWSERS_BY_ADDRESS)
        };
        Ok::<bool, Error>(computers.any(leads_home))
    };
    let settings = validators_role::ask::Settings { at_height: None };
    let (settings, page, votes, voters, clock, faces, operates, leads_home) = futures::try_join!(
        host.query(settings),
        page(host),
        votes::read(host, reader),
        Voters::read(host, reader),
        BlockClock::read(host),
        view::accounts::named(host, openers.iter().copied()),
        operates,
        leads_home,
    )?;
    let settings = settings.read().ok_or_else(|| {
        Error::new(
            abi::reason::INVALID_INPUT,
            as_is!("this network's settings read in no shape this page knows"),
        )
    })?;
    let named = openers.into_iter().filter_map(|account| {
        let name = faces.name(&Principal::Account(account))?;
        Some((account, name.to_owned()))
    });
    Ok(Ways {
        is_closed: settings.queries == QueryPolicy::Closed,
        page,
        operates,
        votes,
        voters,
        names: named.collect(),
        now: clock.time,
        leads_home,
    })
}

/// The address of the page that opens the network's links, none where nothing here names one.
async fn page(host: &Host) -> Result<Option<String>, Error> {
    let named = profile_trait::ask::Entries {
        names: vec![LINKS.to_owned()],
    };
    let named = match host.query(named).await {
        Err(refused) if refused.code == error::code::UNSUPPORTED => Vec::new(),
        named => named?,
    };
    Ok(named.into_iter().flatten().find_map(|entry| match entry {
        Value::Text(page) => Some(page),
        Value::Blob { .. } => None,
    }))
}

/// The password of a link that this reader's devices keep.
fn password(shared: &Shared, key: &[u8]) -> Option<String> {
    shared.value(&password_at(key))
}

view::sentences!();
