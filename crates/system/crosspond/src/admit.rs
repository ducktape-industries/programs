//! What another network proves of itself, and whether it is let in: every check a join meets before
//! anything is written, over the rows the caller reads of this network, so the op and the placed relay
//! that lands it decide it alike. The rows that answer at no cost are looked at first, and a signature
//! only for a network they let through.
use ::program::{Error, QueryCtx, already_exists, code, invalid, stale, unauthorized, wrong_state};

use crate::connect::answers;
use crate::light::{self, Checked};
use crate::rules::unlapsed;
use crate::state::{Knock, LinkRow, Trusted};
use crate::{
    Allows, Asks, Beginning, Header, LONGEST_WHY, LinkId, MOST_ASKED, NetworkId, Op, Opened,
    Position, Relay, StateProof, asks_key,
};

/// The most networks nobody here has named that wait for an answer at a time.
pub(crate) const MOST_WAITING: usize = 64;

pub(crate) type Pairing = (NetworkId, LinkId, [u8; 32]);

/// What a network says of itself, with the proof of it.
pub(crate) struct Proves {
    pub(crate) network: NetworkId,
    pub(crate) name: String,
    pub(crate) genesis: u64,
    pub(crate) beginning: Beginning,
    pub(crate) links: Vec<Header>,
    pub(crate) header: Header,
    pub(crate) halos: Vec<Relay>,
    pub(crate) halos_proof: StateProof,
}

pub(crate) struct Joining {
    pub(crate) proves: Proves,
    pub(crate) peer: LinkId,
    pub(crate) opened: StateProof,
    pub(crate) asks: Option<(Asks, StateProof)>,
}

impl Joining {
    pub(crate) fn of(op: Op) -> Result<Joining, Error> {
        match op {
            Op::Join {
                network,
                name,
                genesis,
                epoch_length,
                header,
                peer,
                opened,
                halos,
                halos_proof,
            } => Ok(Joining {
                proves: Proves {
                    network,
                    name,
                    genesis,
                    beginning: Beginning {
                        version: 0,
                        epoch_length,
                        validators: Vec::new(),
                    },
                    links: Vec::new(),
                    header,
                    halos,
                    halos_proof,
                },
                peer,
                opened,
                asks: None,
            }),
            Op::JoinFounded {
                network,
                name,
                genesis,
                beginning,
                links,
                header,
                peer,
                opened,
                halos,
                halos_proof,
            } => Ok(Joining {
                proves: Proves {
                    network,
                    name,
                    genesis,
                    beginning,
                    links,
                    header,
                    halos,
                    halos_proof,
                },
                peer,
                opened,
                asks: None,
            }),
            Op::AskToJoin {
                network,
                name,
                genesis,
                beginning,
                links,
                header,
                peer,
                opened,
                halos,
                halos_proof,
                asks,
                asks_proof,
            } => Ok(Joining {
                proves: Proves {
                    network,
                    name,
                    genesis,
                    beginning,
                    links,
                    header,
                    halos,
                    halos_proof,
                },
                peer,
                opened,
                asks: Some((asks, asks_proof)),
            }),
            _ => Err(invalid("crosspond admits a join and no other op")),
        }
    }
}

/// An open link to the network that joins, and since when and for how long its trust counts.
pub(crate) struct Stands {
    pub(crate) id: LinkId,
    pub(crate) row: LinkRow,
    pub(crate) since: Option<u64>,
    pub(crate) period: Option<u64>,
}

/// The rows of this network a join is judged by.
pub(crate) struct Held {
    pub(crate) position: Position,
    pub(crate) home: NetworkId,
    pub(crate) ours: [u8; 32],
    pub(crate) kept_out: bool,
    pub(crate) allows: Allows,
    pub(crate) links: Vec<Stands>,
    pub(crate) knock: Option<Knock>,
    /// How many networks nobody here has named wait already.
    pub(crate) waiting: usize,
}

/// What lets a join in, or has it wait.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum By {
    /// The link stands here already, and this is its other end: a half one that waits for it, or one
    /// the other network joins again under the validators it has now.
    Link(LinkId),
    /// Somebody here named the network.
    Name,
    Door,
    /// Nobody here has: it asks.
    Asking,
}

pub(crate) struct Admitted {
    pub(crate) by: By,
    pub(crate) row: LinkRow,
    pub(crate) relays: Vec<Relay>,
    pub(crate) pairing: Pairing,
    pub(crate) since: u64,
    pub(crate) asks: Option<Asks>,
}

impl Held {
    fn admits(&self, joining: &Joining) -> Result<By, Error> {
        if self.kept_out {
            return Err(Error::new(
                answers::REFUSED,
                "its people said no, and it keeps your network out",
            ));
        }
        let peer = joining.peer;
        let its_end = |link: &&Stands| link.row.peer == Some(peer);
        let open_end = |link: &&Stands| link.row.peer.is_none();
        let stands = (self.links.iter().find(its_end)).or(self.links.iter().find(open_end));
        if let Some(link) = stands {
            return Ok(By::Link(link.id));
        }
        if self.allows.names_any() {
            return Ok(By::Name);
        }
        match (&self.position, &joining.asks) {
            (Position::Open { .. }, _) => Ok(By::Door),
            (Position::Shut, _) => Err(Error::new(answers::SHUT, answers::IS_SHUT)),
            (Position::Ask, _) if self.waits(joining) => {
                Err(Error::new(answers::WAITS, answers::IS_ASKED))
            }
            (Position::Ask, None) => Err(Error::new(
                answers::ASK,
                "its people are asked before a network connects: connect with it by its address, which its Crosspond screen shows, and they are",
            )),
            (Position::Ask, Some(_)) if self.knock.is_none() & (self.waiting >= MOST_WAITING) => {
                Err(::program::capacity(format!(
                    "{MOST_WAITING} networks wait for its people to answer already: ask again once some are"
                )))
            }
            (Position::Ask, Some(_)) => Ok(By::Asking),
        }
    }

    /// The link whose trust says who speaks for the network that joins; none where no link here leads to it.
    fn trusts(&self, by: &By) -> Option<&Stands> {
        match by {
            By::Link(id) => self.links.iter().find(|link| link.id == *id),
            By::Name | By::Door | By::Asking => followed_furthest(&self.links),
        }
    }

    /// Whether what this one says is kept already, so that its asking again costs no block. The keys its
    /// header names are nobody's word yet, and decide no more than that.
    fn waits(&self, joining: &Joining) -> bool {
        self.knock.as_ref().is_some_and(|knock| {
            let mut named = joining.proves.header.validators.clone();
            named.sort();
            let asks_no_more = (joining.asks.as_ref()).is_none_or(|(asks, _)| *asks == knock.asks);
            asks_no_more
                & (knock.pairing.1 == joining.peer)
                & (knock.row.trusted.validators == named)
        })
    }
}

/// Of the open links to a network the one that followed its validators furthest: a new link to it trusts whom
/// that one does.
pub(crate) fn followed_furthest(links: &[Stands]) -> Option<&Stands> {
    links.iter().max_by_key(|link| link.row.trusted.epoch)
}

pub(crate) fn hex(id: &NetworkId) -> String {
    id.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn pinned(ctx: &QueryCtx, validators: &[Vec<u8>]) -> [u8; 32] {
    ctx.sha256(abi::encode(&validators.to_vec()))
}

pub(crate) fn named(mut relays: Vec<Relay>) -> Result<Vec<Relay>, Error> {
    let unkeyed = relays.iter().any(|relay| relay.key.len() != 32);
    if unkeyed {
        return Err(invalid("a relay's key is a 32-byte ed25519 node key"));
    }
    relays.sort_by(|one, other| one.key.cmp(&other.key));
    relays.dedup_by(|one, other| one.key == other.key);
    Ok(relays)
}

/// This network's halos dial every halo another network proves, so of a longer list they keep the
/// first page.
pub(crate) fn dialed(halos: Vec<Relay>) -> Result<Vec<Relay>, Error> {
    let mut halos = named(halos)?;
    halos.truncate(crate::MAX_PAGE as usize);
    Ok(halos)
}

pub(crate) fn paired_already(pairing: &Pairing) -> Error {
    let (network, peer, _) = pairing;
    already_exists(format!(
        "network {} has paired its link {peer} under these keys with a link here already",
        hex(network)
    ))
}

/// Whom a network is known by before it proves anything more.
pub(crate) enum KnownBy<'a> {
    /// Its id alone, which names the validators it was founded with.
    Id,
    /// What the validators go by that its address was made under.
    Address(&'a [u8; 16]),
    /// An open link here, whose trust owns who speaks for the network from the day it stands: whoever kept
    /// the keys it was founded with, or once had, is nobody to it.
    Link(&'a Stands),
}

pub(crate) struct Proven {
    pub(crate) row: LinkRow,
    pub(crate) relays: Vec<Relay>,
    pub(crate) since: u64,
    pub(crate) root: [u8; 32],
}

impl Proves {
    /// The link row of the network that proves this, trusting the validators it has now.
    pub(crate) fn checked(self, ctx: &QueryCtx, known: KnownBy) -> Result<Proven, Error> {
        if self.beginning.epoch_length == 0 {
            return Err(invalid("an epoch is at least one block long"));
        }
        if self.halos.is_empty() {
            return Err(invalid(
                "a network connects naming the halos that relay it, its own Halos row",
            ));
        }
        let (mut row, links) = self.trusted_from(ctx, known)?;
        for link in links {
            match light::check(ctx, &row, link) {
                Ok(leads) => row.trusted = leads.trusted,
                Err(refused) if refused.code == code::STALE => {}
                Err(refused) => return Err(refused),
            }
        }
        let Checked {
            trusted,
            header,
            time,
        } = light::check(ctx, &row, &self.header)?;
        light::named_halos(&header.root, &self.halos, &self.halos_proof)?;
        let root = header.root;
        row.trusted = trusted;
        row.header = Some(header);
        Ok(Proven {
            row,
            relays: dialed(self.halos)?,
            since: time,
            root,
        })
    }

    /// The validators its proof starts at, and the headers that lead on from them.
    fn trusted_from(&self, ctx: &QueryCtx, known: KnownBy) -> Result<(LinkRow, &[Header]), Error> {
        match known {
            KnownBy::Link(held) => {
                let now = ctx.env().time;
                unlapsed(&held.row, held.period, held.since, now).map_err(|_| {
                    wrong_state(
                        "the other workspace has an outdated list of your servers and can no longer update it automatically: its people must repin that link first",
                    )
                })?;
                let row = beside(&held.row);
                let follows = light::check(ctx, &row, &self.header).is_ok();
                return Ok(match follows {
                    true => (row, &[]),
                    false => (row, &self.links),
                });
            }
            KnownBy::Address(set) => {
                let now = self.row(light::seated(&self.header.validators)?);
                if light::goes_by(ctx, &now) == *set {
                    return Ok((now, &[]));
                }
            }
            KnownBy::Id => {}
        }
        let Proves {
            network,
            name,
            genesis,
            beginning,
            ..
        } = self;
        if !beginning.names_validators() {
            return Err(unauthorized(format!(
                "network {} was founded before an id named the validators it is founded with, so its id is no proof of who speaks for it: connect with it by its address, copied anew, and have its people do so with yours",
                hex(network)
            )));
        }
        if light::genesis(ctx, name, *genesis, Some(beginning)) != *network {
            return Err(invalid(format!(
                "network {} is not the genesis of {name} at time {genesis}",
                hex(network)
            )));
        }
        let founders = light::seated(&beginning.validators)?;
        Ok((self.row(founders), &self.links))
    }

    fn row(&self, validators: Vec<Vec<u8>>) -> LinkRow {
        LinkRow {
            network: self.network,
            peer: None,
            name: self.name.clone(),
            epoch_length: self.beginning.epoch_length,
            kind: self.header.kind,
            trusted: Trusted {
                epoch: 0,
                validators,
            },
            header: None,
            next_in: 1,
            next_out: 1,
            refused: None,
            closed: false,
            asked: None,
        }
    }
}

/// A new link to the network one leads to already, trusting whom that one does.
fn beside(link: &LinkRow) -> LinkRow {
    LinkRow {
        peer: None,
        header: None,
        next_in: 1,
        next_out: 1,
        refused: None,
        asked: None,
        ..link.clone()
    }
}

fn asked_well(asks: &Asks) -> Result<(), Error> {
    let roles = asks.roles.len();
    if roles == 0 || roles > MOST_ASKED {
        return Err(invalid(format!(
            "a network asks for one to {MOST_ASKED} roles, not {roles}"
        )));
    }
    let why = asks.why.len();
    if why > LONGEST_WHY {
        return Err(invalid(format!(
            "why a network asks is at most {LONGEST_WHY} bytes, not {why}"
        )));
    }
    Ok(())
}

pub(crate) fn admitted(
    ctx: &QueryCtx,
    joining: Joining,
    held: Held,
    paired: impl FnOnce(&Pairing) -> Result<bool, Error>,
) -> Result<Admitted, Error> {
    let by = held.admits(&joining)?;
    let Joining {
        proves,
        peer,
        opened,
        asks,
    } = joining;
    let stands = held.trusts(&by);
    let known = stands.map_or(KnownBy::Id, KnownBy::Link);
    let Proven {
        mut row,
        relays,
        since,
        root,
    } = proves.checked(ctx, known)?;
    let expected = Opened {
        network: held.home,
        peer: None,
        validators: held.ours,
    };
    light::opened(&root, peer, &expected, &opened)?;
    let asks = match asks {
        Some((asks, proof)) => {
            asked_well(&asks)?;
            let key = asks_key(&held.home);
            light::held(&root, &key, &abi::encode(&asks), &proof, "what it asks for")?;
            Some(asks)
        }
        None => None,
    };
    row.peer = Some(peer);
    let pairing = (row.network, peer, pinned(ctx, &row.trusted.validators));
    if paired(&pairing)? {
        return Err(paired_already(&pairing));
    }
    let paired_here = stands.filter(|link| link.row.peer == Some(peer));
    let height = |row: &LinkRow| row.header.as_ref().map(|header| header.height);
    if paired_here.is_some_and(|link| height(&row) <= height(&link.row)) {
        return Err(stale(format!(
            "its link with your network's link {peer} knows a later block than this join proves: join by the newest"
        )));
    }
    Ok(Admitted {
        by,
        row,
        relays,
        pairing,
        since,
        asks,
    })
}
