//! What a view asks before it changes what a network runs: whose a name is to change (its holder's,
//! the validators' vote's where the reader has a voice, or neither), what the node offers to add, and
//! the votes that wait (README).

#[macro_use(as_is, say)]
extern crate view as _;

use identity_role::Reference;
use node_wire::{CatalogAsk, tells};
use ownership_role::{WhichGroup, WhichMembers};
use programs_role::{Change, Holder, UnderName, Why};
use serde::{Deserialize, Serialize};
use validators_role::protocol::{Activation, Founding, Start};
use validators_role::{Settings, Voter, Waiting};
use view::block_clock::BlockClock;
use view::methods::{Session, Tells};
use view::prelude::*;
use vote_view::RoleVote;
use vote_view::open::{self, Counted};
use vote_view::voters;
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

/// Each role the network has given, with the program that fills it.
pub async fn roles(host: &Host) -> Result<Vec<(String, String)>, Error> {
    let filled = host.query(programs_role::ask::Filled).await?;
    let roles = programs_role::every_role(filled);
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
        let view = programs_role::View {
            name: app.id.clone(),
            view: code,
        };
        return Some(Change::SetView(view));
    }
    let entry = programs_role::Entry {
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

/// The validators the reader votes for: those whose person their account is, and the one whose own key
/// they sign with.
pub async fn voices(host: &Host, reader: &Reader) -> Result<Vec<Vec<u8>>, Error> {
    let voters = voters::each(host).await?.unwrap_or_default();
    Ok(voices_of(reader, voters))
}

pub fn voices_of(reader: &Reader, voters: Vec<Voter>) -> Vec<Vec<u8>> {
    let is_the_readers = |voter: &Voter| {
        let is_their_person = voter.votes.is_some() && voter.votes == reader.account;
        is_their_person || voter.key == reader.signer
    };
    let voices = voters.into_iter().filter(is_the_readers);
    voices.map(|voter| voter.key).collect()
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
    let motions = waiting.iter().filter_map(|row| row.motion.read());
    let waits = Waits::new(read_at, motions);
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

async fn all_of(host: &Host, name: &str) -> Result<Option<UnderName>, Error> {
    let found = all_of_each(host, &[name.to_owned()]).await?;
    Ok(found.into_iter().flatten().next())
}

/// All there is of each of `names`, in their order.
pub async fn all_of_each(host: &Host, names: &[String]) -> Result<Vec<Option<UnderName>>, Error> {
    let asked = names.chunks(PAGE as usize).map(|names| {
        host.query(programs_role::ask::Names {
            names: names.to_vec(),
            at_height: None,
        })
    });
    let asked: Vec<_> = asked.collect();
    let mut found = Vec::with_capacity(names.len());
    for told in asked {
        found.extend(told.await?.iter().map(|name| name.read()));
    }
    Ok(found)
}

pub async fn held(host: &Host, roles: &abi::Roles, name: &str) -> Result<Held, Error> {
    let holder = all_of(host, name).await?.and_then(|name| name.holder);
    held_by(host, roles, name, holder).await
}

/// The same of a name whose holder was read.
pub async fn held_by(
    host: &Host,
    roles: &abi::Roles,
    name: &str,
    holder: Option<Holder>,
) -> Result<Held, Error> {
    let is_the_votes = match &holder {
        _ if programs_role::the_votes_alone(roles, name) => true,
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
    let all = all_of(host, name).await?;
    let (holder, makes_names) = all.map_or((None, None), |name| (name.holder, name.makes_names));
    let Held { changer, .. } = held_by(host, roles, name, holder).await?;
    if changer.is_none() && !name.contains('/') {
        return Ok(Whose::AtFounding);
    }
    let vote = match voice {
        true => Whose::By(Way::Vote),
        false => Whose::NotYours,
    };
    if publishes {
        return Ok(vote);
    }
    let is_the_readers = match changer.or(makes_names) {
        Some(changer) => holds(host, reader, &changer).await?,
        None => reader.account.is_some(),
    };
    Ok(match is_the_readers {
        true => Whose::By(Way::Held),
        false => vote,
    })
}

pub async fn holds_name(host: &Host, reader: &Reader, name: &str) -> Result<bool, Error> {
    match all_of(host, name).await?.and_then(|name| name.holder) {
        Some(holder) => holds(host, reader, &holder).await,
        None => Ok(false),
    }
}

/// The account `program` acts as, none for one that has none.
pub async fn account_of(host: &Host, program: &str) -> Result<Option<u64>, Error> {
    let are = vec![Reference::Program(program.to_owned())];
    let known = host.query(identity_role::ask::Who { are }).await?;
    let known = known.into_iter().flatten().next();
    let known = known.and_then(|known| known.read());
    Ok(known.map(|known| known.number))
}

pub async fn updates_every_name(host: &Host, name: &str) -> Result<bool, Error> {
    let Some(account) = account_of(host, name).await? else {
        return Ok(false);
    };
    let may = host.query_where_offered(programs_role::ask::MayUpdate { account });
    Ok(may.await?.flatten() == Some(true))
}

async fn holds(host: &Host, reader: &Reader, holder: &Holder) -> Result<bool, Error> {
    let Some(account) = reader.account else {
        return Ok(false);
    };
    Ok(match holder {
        Holder::Account(held) => *held == account,
        Holder::Accounts(held) => held.contains(&account),
        Holder::Group(number) => {
            let group = group(host, reader, *number).await?;
            group.is_some_and(|group| group.has_the_reader)
        }
        Holder::Key(_) | Holder::Vote => false,
    })
}

/// A group that holds a name, as the reader sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub has_the_reader: bool,
}

pub async fn group(host: &Host, reader: &Reader, number: u64) -> Result<Option<Group>, Error> {
    let asked = ownership_role::ask::GroupWith {
        of: WhichGroup::Number(number),
        members: WhichMembers::These(reader.account.into_iter().collect()),
    };
    let grouped = host.query(asked).await?;
    let grouped = grouped.and_then(|grouped| grouped.read());
    Ok(grouped.map(|grouped| Group {
        name: grouped.name,
        has_the_reader: !grouped.members.items.is_empty(),
    }))
}

/// The protocol version a network runs at the tip its node gave right before, and each it is to run
/// after that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    clock: BlockClock,
    settings: Settings,
    /// The last one first.
    begins: Vec<Activation>,
}

/// The protocol version a network runs, which only [`Rules::in_force`] says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InForce(u64);

/// The protocol version a network runs by a block to come, which only [`Rules::by`] says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByThen(u64);

pub async fn rules(host: &Host) -> Result<Rules, Error> {
    let clock = BlockClock::read(host).await?;
    let as_of = async |at_height: u64| {
        let asked = validators_role::ask::Settings {
            at_height: Some(at_height),
        };
        let settings = host.query(asked).await?;
        settings.read().ok_or_else(|| {
            Error::new(
                abi::reason::INVALID_INPUT,
                as_is!("this network's settings read in no shape this page knows"),
            )
        })
    };
    let settings = as_of(u64::MAX).await?;
    let mut begins = Vec::from_iter(settings.protocol);
    while let Some(to_come) = begins.last().filter(|begins| begins.from > clock.height) {
        let before = as_of(to_come.from - 1).await?.protocol;
        match before {
            Some(before) => begins.push(before),
            None => break,
        }
    }
    Ok(Rules {
        clock,
        settings,
        begins,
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
    fn at(&self, block: u64) -> u64 {
        let mut begins = self.begins.iter();
        let begun = begins.find(|activation| activation.from <= block);
        begun.map_or(abi::began::FIRST, |activation| activation.version)
    }

    pub fn clock(&self) -> BlockClock {
        self.clock
    }

    /// The network's settings, as the last version decided leaves them.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn founding(&self) -> Option<&Founding> {
        self.settings.start.as_ref().map(Start::founding)
    }

    pub fn in_force(&self) -> InForce {
        InForce(self.at(self.clock.height))
    }

    pub fn by(&self, block: u64) -> ByThen {
        ByThen(self.at(block))
    }

    pub fn decided(&self) -> Option<Activation> {
        self.begins.first().copied()
    }

    pub fn next_begin(&self) -> Option<u64> {
        let decided = self.decided()?;
        (decided.from > self.clock.height).then_some(decided.from)
    }
}

pub async fn cast(host: &Host, vote: validators_role::Op) -> Result<RoleVote, Undone> {
    let sent = host.send(vote.clone()).await;
    vote_view::submitted(host, vote, sent).await
}

view::sentences!();
