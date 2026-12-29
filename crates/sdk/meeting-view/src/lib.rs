//! From where an invite leads a device to this network: from anywhere by the servers that introduce one
//! to its computers, as halo names them, and by the vote that names one where it names none (README).

#[macro_use(say)]
extern crate view as _;

use ducklink::NetworkLink;
use futures::future::{join_all, try_join_all};
use halo_contract::{Coordinator, Op as Halo};
use valset_contract::{Contract as Valset, Motion, Op};
use view::methods::Submit;
use view::prelude::*;
use view::{Reread, Task};
use vote_view::{open, reads};

#[cfg(test)]
mod tests;
pub mod ui;

/// From where an invite leads a device here, which halo alone says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// A server introduces a device to this network, or its halo is from before it could say.
    Stands,
    /// Nobody introduces one: a device finds this network only on the networks its computers are on.
    Missing,
}

/// What a network that names no server could name, as its links and its votes say, how many votes that
/// takes, and whether its valset asks the validators' people for one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choices {
    pub each: Vec<Choice>,
    pub needed: u64,
    pub asks: bool,
}

/// Servers this network could name together, the linked networks that name the same, the motion that
/// names them here, and the vote for it once one is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub servers: Vec<Coordinator>,
    pub used_by: Vec<String>,
    pub motion: Motion,
    pub vote: Option<open::Vote>,
}

/// What a view that makes invites keeps of it: the way in, and what could be named where there is none,
/// each as read from who says it; the vote it is asking for, and why the last one was refused.
#[derive(Default)]
pub struct Meeting {
    way: Reread<Way>,
    choices: Reread<Choices>,
    asking: Option<Asking>,
    refused: Option<String>,
}

/// A press that was taken goes on turning until what came of it is read, or the same would stand
/// there to be asked for once more.
struct Asking {
    motion: Motion,
    is_taken: bool,
    _sending: Task<()>,
}

/// A view that keeps a [`Meeting`], where it says what an act came to, and who reads it.
pub trait Meets: View {
    fn meeting(&mut self) -> &mut Meeting;
    fn results(&mut self) -> &mut design::Results;
    fn reader(&self) -> Option<u64>;
    fn way_was_read(&mut self, _cx: &mut Context<Self>) {}
}

impl Meeting {
    pub fn names_no_server(&self) -> bool {
        matches!(self.way.ready(), Some(Way::Missing))
    }

    pub fn is_reading(&self) -> bool {
        self.way.is_loading()
    }
}

/// Whether an `invite` says where a computer of its network is, so that it leads there with no server. An app or a node
/// from before that makes one that doesn't.
pub fn says_where(invite: &str) -> bool {
    let link = NetworkLink::read(invite).ok();
    let brings = link.and_then(|link| link.brings);
    brings.is_some_and(|brings| !brings.computers.is_empty())
}

pub fn read<V: Meets>(view: &mut V, cx: &mut Context<V>) {
    cx.reread_then(
        view,
        |view| &mut view.meeting().way,
        |_, reading| way(reading.host()),
        read,
        reads_what_it_could_name,
    );
}

fn reads_what_it_could_name<V: Meets>(view: &mut V, cx: &mut Context<V>) {
    match view.meeting().names_no_server() {
        true => read_choices(view, cx),
        false => {
            let meeting = view.meeting();
            meeting.choices = Reread::default();
            meeting.asking = meeting.asking.take().filter(|asking| !asking.is_taken);
        }
    }
    if view.meeting().way.ready().is_some() {
        view.way_was_read(cx);
    }
}

fn read_choices<V: Meets>(view: &mut V, cx: &mut Context<V>) {
    cx.reread_then(
        view,
        |view| &mut view.meeting().choices,
        |view, reading| choices(reading.host(), view.reader()),
        read_choices,
        shows_what_came,
    );
}

fn reads_way_anew<V: Meets>(view: &mut V, cx: &mut Context<V>) {
    view.meeting().way.try_anew();
    read(view, cx);
}

fn reads_choices_anew<V: Meets>(view: &mut V, cx: &mut Context<V>) {
    view.meeting().choices.try_anew();
    read_choices(view, cx);
}

fn shows_what_came<V: Meets>(view: &mut V, cx: &mut Context<V>) {
    let meeting = view.meeting();
    let is_taken = meeting.asking.as_ref().is_some_and(|it| it.is_taken);
    if is_taken {
        meeting.asking = None;
        view.results().say(say!(validators_are_asked_for_server));
        cx.notify();
    }
}

fn ask<V: Meets>(view: &mut V, (motion, note): (Motion, String), cx: &mut Context<V>) {
    if view.meeting().asking.is_some() {
        return;
    }
    let host = cx.host();
    let op = Op::Ask {
        motion: motion.clone(),
        note,
    };
    let asked = async move {
        let sent = host.ask::<Submit<Valset>>(op).await;
        host.ended(valset_contract::PROGRAM, sent).await
    };
    let sending = cx.hear(asked, |view: &mut V, ended, cx| {
        let refused = design::ended(&ended);
        let is_taken = refused.is_none();
        let meeting = view.meeting();
        let asking = meeting.asking.take().filter(|_| is_taken);
        meeting.asking = asking.map(|asking| Asking { is_taken, ..asking });
        meeting.refused = refused.filter(|_| !ended.is_declined());
        meeting.choices = meeting.choices.set_aside();
        cx.notify();
        reads_what_it_could_name(view, cx);
    });
    let meeting = view.meeting();
    meeting.refused = None;
    meeting.asking = Some(Asking {
        motion,
        is_taken: false,
        _sending: sending,
    });
    cx.notify();
}

async fn way(host: Host) -> Result<Way, Error> {
    let named = host.query_where_known(halo_contract::ask::Coordinators);
    let named = named.await?;
    let names_none = named.is_some_and(|named| named.list.is_empty());
    Ok(match names_none {
        true => Way::Missing,
        false => Way::Stands,
    })
}

async fn choices(host: Host, reader: Option<u64>) -> Result<Choices, Error> {
    let host = &host;
    let (offers, open) = futures::try_join!(offers(host), open::read(host, reader))?;
    let voted = open.votes.into_iter().filter_map(|vote| {
        let servers = named_by(&vote)?;
        let offered = offers.iter().find(|offer| offer.servers == servers);
        Some(Choice {
            used_by: offered.map_or_else(Vec::new, |offer| offer.used_by.clone()),
            motion: vote.read()?,
            servers,
            vote: Some(vote),
        })
    });
    let mut each: Vec<Choice> = voted.collect();
    let is_voted = |offer: &Offer| each.iter().any(|voted| voted.servers == offer.servers);
    let offers = offers.iter().filter(|offer| !is_voted(offer));
    let offered = join_all(offers.map(|offer| offered(host, offer))).await;
    each.extend(offered);
    Ok(Choices {
        each,
        needed: open.needed,
        asks: open.asks,
    })
}

/// The servers a linked network proved its own devices are introduced by, and every one that did.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Offer {
    servers: Vec<Coordinator>,
    used_by: Vec<String>,
}

async fn offers(host: &Host) -> Result<Vec<Offer>, Error> {
    let links = match links(host).await {
        Err(refused) if refused.code == abi::reason::UNKNOWN_PROGRAM => return Ok(Vec::new()),
        links => links?,
    };
    let up = links.into_iter().filter(|link| !link.closed);
    let met = up.map(|link| async move {
        let met = crosspond_contract::ask::Meets { link: link.link };
        let met = host.query_where_known(met).await?.flatten();
        Ok::<_, Error>((link.name, met.unwrap_or_default().list))
    });
    Ok(gathered(try_join_all(met).await?))
}

fn gathered(met: Vec<(String, Vec<Coordinator>)>) -> Vec<Offer> {
    let mut offers: Vec<Offer> = Vec::new();
    for (network, servers) in met {
        if servers.is_empty() {
            continue;
        }
        match offers.iter_mut().find(|offer| offer.servers == servers) {
            Some(offer) if offer.used_by.contains(&network) => {}
            Some(offer) => offer.used_by.push(network),
            None => offers.push(Offer {
                servers,
                used_by: vec![network],
            }),
        }
    }
    offers
}

async fn links(host: &Host) -> Result<Vec<crosspond_contract::Listed>, Error> {
    let (mut links, mut after) = (Vec::new(), None);
    loop {
        let page = crosspond_contract::ask::Links { after, limit: None };
        let Some((listed, next)) = host.query_where_known(page).await? else {
            return Ok(Vec::new());
        };
        links.extend(listed);
        match next {
            Some(next) => after = Some(next),
            None => return Ok(links),
        }
    }
}

async fn offered(host: &Host, offer: &Offer) -> Choice {
    let servers = offer.servers.clone();
    let adds = Halo::ChangeCoordinators {
        add: servers.clone(),
        remove: Vec::new(),
    };
    let list = servers.clone();
    let op = match reads(host, halo_contract::PROGRAM, abi::encode(&adds)).await {
        true => adds,
        false => Halo::Coordinators { list },
    };
    Choice {
        servers,
        used_by: offer.used_by.clone(),
        motion: Motion::Role {
            role: abi::role::HALO.to_owned(),
            op: abi::encode(&op),
        },
        vote: None,
    }
}

fn named_by(vote: &open::Vote) -> Option<Vec<Coordinator>> {
    vote.motions().into_iter().find_map(|motion| {
        let Motion::Role { role, op } = motion else {
            return None;
        };
        let op = (role == abi::role::HALO).then(|| abi::decode::<Halo>(&op).ok());
        let servers = match op.flatten()? {
            Halo::ChangeCoordinators { add, .. } => add,
            Halo::Coordinators { list } => list,
            _ => return None,
        };
        (!servers.is_empty()).then_some(servers)
    })
}

view::sentences!();
