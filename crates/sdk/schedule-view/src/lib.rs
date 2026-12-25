//! How a view changes what a network runs: whose a name is to change (its holder's, the
//! validators' vote's where the reader has a voice, or neither), and sending changes that way, one
//! alone or several as one frame (README).
use programs_contract::{Change, Contract as Programs, Holder};
use serde::{Deserialize, Serialize};
use valset_contract::protocol::{Activation, Adoption, Start};
use valset_contract::{Contract as Valset, Motion, Open, PageRequest, Waiting};
use view::methods::catalog::{CatalogAsk, Offered};
use view::methods::{BulkStep, ChainCatalog, OpBulk, Session, Submit};
use view::prelude::*;
use vote_view::RoleVote;
pub use vote_view::{Undone, Waits};

#[cfg(test)]
mod tests;

pub const VOTE_FLOOR: u64 = 1;
pub const PAGE: u32 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way {
    Held,
    Vote,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Whose {
    By(Way),
    NotYours,
    AtFounding,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reader {
    pub account: Option<u64>,
    pub signer: Vec<u8>,
}

impl Reader {
    pub fn of(session: &Session) -> Self {
        Self {
            account: session.account,
            signer: design::unhex(&session.signer).unwrap_or_default(),
        }
    }
}

pub fn code_of(code: &str) -> Option<abi::BlobId> {
    let (hash, digest) = code.split_once(':')?;
    let digest = design::unhex(digest)?;
    match hash {
        "sha256" => digest.try_into().ok().map(abi::BlobId::Sha256),
        "sha1" => digest.try_into().ok().map(abi::BlobId::Sha1),
        _ => None,
    }
}

pub fn code_id(code: &abi::BlobId) -> String {
    match code {
        abi::BlobId::Sha256(digest) => format!("sha256:{}", abi::hex(digest)),
        abi::BlobId::Sha1(digest) => format!("sha1:{}", abi::hex(digest)),
    }
}

pub async fn offered(host: &Host) -> Result<Vec<Offered>, Error> {
    let mut offered = Vec::new();
    let mut after = None;
    loop {
        let page = host
            .ask::<ChainCatalog>(CatalogAsk { after, limit: PAGE })
            .await?;
        offered.extend(page.offered);
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(offered),
        }
    }
}

/// Each role the network has given, with the program that fills it.
pub async fn roles(host: &Host) -> Result<Vec<(String, String)>, Error> {
    let roles = host.query(programs_contract::ask::Roles).await?;
    let filled = roles.iter();
    Ok(filled
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .collect())
}

/// The roles `app` takes as it lands: those it can fill that no program fills. One another program
/// fills is that network's own choice, which neither an update nor an add undoes.
pub fn takes(app: &Offered, roles: &[(String, String)]) -> Vec<String> {
    let unfilled = |role: &&String| !roles.iter().any(|(name, _)| name == *role);
    app.roles.iter().filter(unfilled).cloned().collect()
}

/// Whether an app that needs `need` lacks it. What it needs of an app that fills roles is those roles,
/// whichever programs fill them.
pub fn lacks(need: &Offered, runs: bool, roles: &[(String, String)]) -> bool {
    let filled_by_others = !need.roles.is_empty() && takes(need, roles).is_empty();
    !runs && !filled_by_others
}

pub fn adds(app: &Offered, roles: &[(String, String)]) -> Option<Change> {
    let code = code_of(&app.code)?;
    if app.view {
        let view = programs_contract::View {
            name: app.id.clone(),
            view: code,
        };
        return Some(Change::SetView(view));
    }
    let entry = programs_contract::Entry {
        program: app.id.clone(),
        code,
        params: app.params.clone(),
    };
    let roles = takes(app, roles);
    Some(match roles.is_empty() {
        true => Change::Set(entry),
        false => Change::Publish { entry, roles },
    })
}

pub async fn voices(host: &Host, reader: &Reader) -> Result<Vec<Vec<u8>>, Error> {
    if reader.signer.is_empty() {
        return Ok(Vec::new());
    }
    let asked = valset_contract::ask::Voices {
        key: reader.signer.clone(),
    };
    host.query(asked).await
}

/// The motions open for votes, how many votes pass one, and what a vote is cast beside.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Motions {
    pub needed: u64,
    pub waiting: Vec<Waiting>,
    pub waits: Waits,
}

pub async fn motions(host: &Host) -> Result<Motions, Error> {
    let (mut waiting, mut after) = (Vec::new(), None);
    let mut read_at = u64::MAX;
    loop {
        let page = PageRequest {
            after,
            ..PageRequest::every()
        };
        let asked = valset_contract::ask::Waiting { page };
        let Some((needed, page)) = known(host.query(asked).await)? else {
            return ballots(host).await;
        };
        read_at = read_at.min(page.height);
        waiting.extend(page.items.iter().filter_map(|row| row.read()));
        match page.next {
            Some(next) => after = Some(next),
            None => {
                let motions = waiting.iter().filter_map(|row| row.motion.read()).collect();
                return Ok(Motions {
                    needed,
                    waits: Waits::read(host, read_at, motions).await,
                    waiting,
                });
            }
        }
    }
}

async fn ballots(host: &Host) -> Result<Motions, Error> {
    let (mut waiting, mut after) = (Vec::new(), None);
    loop {
        let page = PageRequest {
            after,
            ..PageRequest::every()
        };
        let (needed, page) = host.query(valset_contract::ask::Ballots { page }).await?;
        waiting.extend(page.items.into_iter().filter_map(|pending| {
            Some(Waiting {
                motion: Open::of(&abi::decode(&abi::encode(&pending.motion)).ok()?),
                voters: pending.voters,
            })
        }));
        match page.next {
            Some(next) => after = Some(next),
            None => {
                return Ok(Motions {
                    needed,
                    waiting,
                    waits: Waits::default(),
                });
            }
        }
    }
}

pub async fn whose(
    host: &Host,
    reader: &Reader,
    voice: bool,
    name: &str,
    publishes: bool,
) -> Result<Whose, Error> {
    let (_, holder) = host
        .query(programs_contract::ask::Owner(name.to_owned()))
        .await?;
    let namespace = name.split_once('/').map(|(namespace, _)| namespace);
    if holder.is_none() && namespace.is_none() {
        return Ok(Whose::AtFounding);
    }
    let vote = match voice {
        true => Whose::By(Way::Vote),
        false => Whose::NotYours,
    };
    if publishes {
        return Ok(vote);
    }
    let holder = match (holder, namespace) {
        (Some(holder), _) => Some(holder),
        (None, Some(namespace)) => {
            let asked = programs_contract::ask::Namespace(namespace.to_owned());
            host.query(asked).await?.1
        }
        (None, None) => None,
    };
    let held = match holder {
        Some(holder) => holds(host, reader, &holder).await?,
        None => reader.account.is_some(),
    };
    let is_the_readers = held && !updates_every_name(host, name).await?;
    Ok(match is_the_readers {
        true => Whose::By(Way::Held),
        false => vote,
    })
}

pub async fn holds_name(host: &Host, reader: &Reader, name: &str) -> Result<bool, Error> {
    let (_, holder) = host
        .query(programs_contract::ask::Owner(name.to_owned()))
        .await?;
    match holder {
        Some(holder) => holds(host, reader, &holder).await,
        None => Ok(false),
    }
}

pub async fn updates_every_name(host: &Host, name: &str) -> Result<bool, Error> {
    let program = name.to_owned();
    let asked = identity_contract::ask::OfProgram { program };
    let Some(account) = host.query(asked).await? else {
        return Ok(false);
    };
    let may = host.query(programs_contract::ask::MayUpdate { account });
    Ok(known(may.await)?.flatten() == Some(true))
}

pub fn known<T>(answer: Result<T, Error>) -> Result<Option<T>, Error> {
    match answer {
        Ok(answer) => Ok(Some(answer)),
        Err(refused) if refused.code == abi::reason::INVALID_INPUT => Ok(None),
        Err(refused) => Err(refused),
    }
}

async fn holds(host: &Host, reader: &Reader, holder: &Holder) -> Result<bool, Error> {
    let Some(account) = reader.account else {
        return Ok(false);
    };
    Ok(match holder {
        Holder::Account(held) => *held == account,
        Holder::Accounts(held) => held.contains(&account),
        Holder::Group(group) => {
            let asked = ownership_contract::ask::InGroup {
                group: *group,
                account,
            };
            host.query(asked).await?
        }
        Holder::Key(_) | Holder::Vote => false,
    })
}

/// The protocol versions a network recorded: its first, and each its validators took since.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Protocol {
    pub start: Option<Start>,
    pub adopted: Vec<Adoption>,
}

pub async fn protocol(host: &Host) -> Result<Protocol, Error> {
    let start = host.query(valset_contract::ask::ProtocolStart).await?;
    let adopted = host
        .query_all(|after| valset_contract::ask::Upgrades {
            page: valset_contract::PageRequest {
                after,
                ..valset_contract::PageRequest::every()
            },
        })
        .await?;
    Ok(Protocol { start, adopted })
}

impl Protocol {
    fn begins(&self) -> impl Iterator<Item = Activation> {
        let first = self.start.as_ref().and_then(Start::first);
        let adopted = self.adopted.iter().map(|adoption| adoption.upgrade.next);
        first.into_iter().chain(adopted)
    }

    /// The newest decision, begun or not.
    pub fn latest(&self) -> Option<Activation> {
        self.begins().max_by_key(|activation| activation.from)
    }

    pub fn in_force(&self, height: u64) -> Option<u64> {
        self.begins()
            .filter(|activation| activation.from <= height)
            .max_by_key(|activation| activation.from)
            .map(|activation| activation.version)
    }

    pub fn bulks(&self, height: u64) -> bool {
        self.in_force(height) >= Some(abi::version::Version::Bulk as u64)
    }
}

pub fn vote(op: &programs_contract::Op) -> Motion {
    Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(op),
    }
}

pub async fn send(
    host: &Host,
    op: programs_contract::Op,
    way: Way,
    waits: &Waits,
) -> Result<RoleVote, String> {
    match way {
        Way::Held => match design::failure(&host.ask::<Submit<Programs>>(op).await) {
            Some(problem) => Err(problem),
            None => Ok(RoleVote::Applied),
        },
        Way::Vote => cast(host, waits.vote(vote(&op))).await,
    }
}

pub async fn cast(host: &Host, vote: valset_contract::Op) -> Result<RoleVote, String> {
    let sent = host.ask::<Submit<Valset>>(vote.clone()).await;
    vote_view::submitted(host, vote, sent).await
}

/// A step of a bulk that has to be taken: the reader's own op, or their vote.
pub enum Step {
    Own(BulkStep),
    Vote(valset_contract::Op),
}

pub fn step(target: &str, body: Vec<u8>) -> BulkStep {
    BulkStep {
        target: target.to_owned(),
        body,
        fills: Vec::new(),
    }
}

pub async fn send_as_one(
    host: &Host,
    changes: &[(programs_contract::Op, Way)],
    votes: Vec<Motion>,
    beside: Vec<BulkStep>,
    waits: &Waits,
) -> Result<(), Undone> {
    let changes = changes.iter().map(|(op, way)| match way {
        Way::Held => Step::Own(step(programs_contract::PROGRAM, abi::encode(op))),
        Way::Vote => Step::Vote(waits.vote(vote(op))),
    });
    let votes = votes.into_iter().map(|motion| waits.vote(motion));
    let steps = changes.chain(votes.map(Step::Vote)).collect();
    send_whole(host, steps, beside).await
}

pub async fn send_whole(
    host: &Host,
    steps: Vec<Step>,
    beside: Vec<BulkStep>,
) -> Result<(), Undone> {
    let votes = steps.iter().map(|each| match each {
        Step::Own(_) => None,
        Step::Vote(vote) => Some(vote.clone()),
    });
    let votes = votes.collect();
    let steps = steps.into_iter().map(|each| match each {
        Step::Own(own) => own,
        Step::Vote(vote) => step(valset_contract::PROGRAM, abi::encode(&vote)),
    });
    let steps: Vec<BulkStep> = steps.chain(beside).collect();
    let Some(first) = steps.first().map(|step| step.target.clone()) else {
        return Ok(());
    };
    let sent = steps.len();
    let answer = host.ask::<OpBulk>(steps).await;
    vote_view::bulked(host, &first, votes, sent, answer).await
}
