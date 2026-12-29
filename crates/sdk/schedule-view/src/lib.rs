//! What a view asks before it changes what a network runs: whose a name is to change (its holder's,
//! the validators' vote's where the reader has a voice, or neither), what the node offers to add, and
//! the votes that wait (README).

#[macro_use(say)]
extern crate view as _;

use node_wire::{CatalogAsk, tells};
use programs_contract::{Change, Holder, Why};
use serde::{Deserialize, Serialize};
use valset_contract::protocol::{Activation, Adoption, Founding, Start};
use valset_contract::{Contract as Valset, Waiting};
use view::block_clock::BlockClock;
use view::methods::{Session, Submit, Tells};
use view::prelude::*;
use vote_view::RoleVote;
use vote_view::open::{self, Counted};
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

/// Why a change that was scheduled, or voted for, never landed.
pub fn why_unlanded(why: &Why) -> String {
    match why {
        Why::Refused(refusal) => design::capital(&refusal.sentence),
        Why::Cancelled { .. } => say!(it_was_taken_back_before).to_owned(),
        Why::Overruled => say!(later_vote_changed_same_program).to_owned(),
    }
}

/// An app a page lists, whether the node's catalog offers it or the page found it elsewhere; `code` is
/// its blob as `blob.get` names one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offered {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub roles: Vec<String>,
    pub view: bool,
    pub founded: bool,
    pub required: bool,
    pub needs: Vec<String>,
    pub needed_by: Vec<String>,
    pub code: String,
    pub code_len: u64,
    pub params: Vec<u8>,
}

impl From<node_wire::Offered> for Offered {
    fn from(app: node_wire::Offered) -> Self {
        Self {
            id: app.id,
            title: app.title,
            summary: app.summary,
            roles: app.roles,
            view: app.view,
            founded: app.founded,
            required: app.required,
            needs: app.needs,
            needed_by: app.needed_by,
            code: code_id(&app.code),
            code_len: app.code_len,
            params: app.params,
        }
    }
}

pub async fn offered(host: &Host) -> Result<Vec<Offered>, Error> {
    let mut offered = Vec::new();
    let mut after = None;
    loop {
        let page = host
            .ask::<Tells<tells::Catalog>>(CatalogAsk { after, limit: PAGE })
            .await?;
        offered.extend(page.offered.into_iter().map(Offered::from));
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(offered),
        }
    }
}

/// Each role the network has given, with the program that fills it. The Software page is where a network
/// takes a newer `programs` too, so it reads one from before `Filled`, whose `Roles` is every role.
pub async fn roles(host: &Host) -> Result<Vec<(String, String)>, Error> {
    let filled = host.query_where_known(programs_contract::ask::Filled);
    let roles = match filled.await? {
        Some(filled) => programs_contract::every_role(filled),
        None => host.query(programs_contract::ask::Roles).await?,
    };
    let roles = roles.iter();
    Ok(roles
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

/// How programs judges what an account sends about a name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// whose the name is, and who takes back a change to it that an account made; none for a free name
    pub holder: Option<Holder>,
    /// whose word changes what runs under it: the validators' vote's alone where the program there
    /// sends as other accounts or may itself put new code under every name, else its holder's; none
    /// where nobody's word is needed to claim it
    pub changer: Option<Holder>,
}

pub async fn held(host: &Host, roles: &abi::Roles, name: &str) -> Result<Held, Error> {
    let (_, holder) = host
        .query(programs_contract::ask::Owner(name.to_owned()))
        .await?;
    let is_the_votes = match &holder {
        _ if programs_contract::the_votes_alone(roles, name) => true,
        Some(Holder::Vote | Holder::Key(_)) => true,
        _ => updates_every_name(host, name).await?,
    };
    let changer = match is_the_votes {
        true => Some(Holder::Vote),
        false => holder.clone(),
    };
    Ok(Held { holder, changer })
}

pub async fn whose(
    host: &Host,
    reader: &Reader,
    roles: &abi::Roles,
    voice: bool,
    name: &str,
    publishes: bool,
) -> Result<Whose, Error> {
    let Held { changer, .. } = held(host, roles, name).await?;
    let namespace = name.split_once('/').map(|(namespace, _)| namespace);
    if changer.is_none() && namespace.is_none() {
        return Ok(Whose::AtFounding);
    }
    let vote = match voice {
        true => Whose::By(Way::Vote),
        false => Whose::NotYours,
    };
    if publishes {
        return Ok(vote);
    }
    let changer = match (changer, namespace) {
        (Some(changer), _) => Some(changer),
        (None, Some(namespace)) => {
            let asked = programs_contract::ask::Namespace(namespace.to_owned());
            host.query(asked).await?.1
        }
        (None, None) => None,
    };
    let is_the_readers = match changer {
        Some(changer) => holds(host, reader, &changer).await?,
        None => reader.account.is_some(),
    };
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
    let may = host.query_where_known(programs_contract::ask::MayUpdate { account });
    Ok(may.await?.flatten() == Some(true))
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

/// The protocol versions a network recorded, its first and each its validators took since, as they
/// stand at the tip its node gave right before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    clock: BlockClock,
    start: Option<Start>,
    adopted: Vec<Adoption>,
}

/// The protocol version a network runs, which only [`Rules::in_force`] says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InForce(u64);

/// The protocol version a network runs by a block to come, which only [`Rules::by`] says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByThen(u64);

pub async fn rules(host: &Host) -> Result<Rules, Error> {
    let clock = BlockClock::read(host).await?;
    let start = host.query(valset_contract::ask::ProtocolStart);
    let adopted = host.query_all(|page| valset_contract::ask::Upgrades { page });
    let (start, adopted) = futures::try_join!(start, adopted)?;
    Ok(Rules {
        clock,
        start,
        adopted,
    })
}

impl InForce {
    pub fn reaches(self, version: u64) -> bool {
        self.0 >= version
    }
}

impl ByThen {
    pub fn reaches(self, version: u64) -> bool {
        self.0 >= version
    }
}

impl Rules {
    fn begins(&self) -> impl Iterator<Item = Activation> {
        let first = self.start.as_ref().and_then(Start::first);
        let adopted = self.adopted.iter().map(|adoption| adoption.upgrade.next);
        first.into_iter().chain(adopted)
    }

    fn at(&self, block: u64) -> u64 {
        self.begins()
            .filter(|activation| activation.from <= block)
            .max_by_key(|activation| activation.from)
            .map_or(abi::began::FIRST, |activation| activation.version)
    }

    pub fn clock(&self) -> BlockClock {
        self.clock
    }

    pub fn founding(&self) -> Option<&Founding> {
        self.start.as_ref().map(Start::founding)
    }

    pub fn in_force(&self) -> InForce {
        InForce(self.at(self.clock.height))
    }

    pub fn by(&self, block: u64) -> ByThen {
        ByThen(self.at(block))
    }

    pub fn decided(&self) -> Option<Activation> {
        self.begins().max_by_key(|activation| activation.from)
    }

    pub fn next_begin(&self) -> Option<u64> {
        let decided = self.decided()?;
        (decided.from > self.clock.height).then_some(decided.from)
    }
}

pub async fn cast(host: &Host, vote: valset_contract::Op) -> Result<RoleVote, Undone> {
    let sent = host.ask::<Submit<Valset>>(vote.clone()).await;
    vote_view::submitted(host, vote, sent).await
}

view::sentences!();
