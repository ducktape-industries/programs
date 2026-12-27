//! What a view asks before it changes what a network runs: whose a name is to change (its holder's,
//! the validators' vote's where the reader has a voice, or neither), what the node offers to add, and
//! the votes that wait (README).
use programs_contract::{Change, Holder, Why};
use serde::{Deserialize, Serialize};
use valset_contract::protocol::{Activation, Adoption, Start};
use valset_contract::{Contract as Valset, Waiting};
use view::methods::catalog::{CatalogAsk, Offered};
use view::methods::{ChainCatalog, Session, Submit};
use view::prelude::*;
use vote_view::RoleVote;
use vote_view::open::{self, Counted};
pub use vote_view::{Undone, Waits, known};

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

/// Why a change that was scheduled, or voted for, never landed.
pub fn why_unlanded(why: &Why) -> String {
    match why {
        Why::Refused(refusal) => design::capital(&refusal.sentence),
        Why::Cancelled { .. } => "It was taken back before it went in".to_owned(),
        Why::Overruled => "A later vote changed the same program".to_owned(),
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
    let Counted {
        needed,
        waiting,
        read_at,
    } = open::counted(host).await?;
    let waits = match read_at {
        Some(read_at) => {
            let motions = waiting.iter().filter_map(|row| row.motion.read());
            Waits::read(host, read_at, motions.collect()).await
        }
        None => Waits::default(),
    };
    Ok(Motions {
        needed,
        waiting,
        waits,
    })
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
        .query_all(|page| valset_contract::ask::Upgrades { page })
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

    /// The block the newest decision begins at, while it is still to come at `height`. No row moves as
    /// that block passes, so whoever reads by the rules in force reads again then.
    pub fn begins_at(&self, height: u64) -> Option<u64> {
        let latest = self.latest()?;
        (latest.from > height).then_some(latest.from)
    }

    pub fn bulks(&self, height: u64) -> bool {
        self.in_force(height) >= Some(abi::version::Version::Bulk as u64)
    }
}

pub async fn cast(host: &Host, vote: valset_contract::Op) -> Result<RoleVote, Undone> {
    let sent = host.ask::<Submit<Valset>>(vote.clone()).await;
    vote_view::submitted(host, vote, sent).await
}
