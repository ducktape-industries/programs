//! A computer as anybody may read it: the keys halo lists it by, whose it is, and what stands there for
//! the network, in the words the programs state themselves (README).
use futures::future::try_join_all;
use halo_contract::{Capability, Does, Node, Stands, ask};
use view::prelude::*;

use crate::computer::{Able, able, does_on, lent_to};
use crate::statement;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// The computer's keys as halo lists them, the one asked first; none where it lists neither.
    pub keys: Vec<Node>,
    pub runs: Vec<Runs>,
}

/// A program that stands on a computer, and whom it answers there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Runs {
    pub program: String,
    pub title: String,
    pub says: Option<String>,
    /// The accounts it answers by name, those its owner lends the computer to among them where it is
    /// for its owner, or none where anyone may call.
    pub callers: Option<Vec<u64>>,
    /// The computer's owner may call too, with every agent of theirs.
    pub for_its_owner: bool,
    /// Why it does not run though it stands there.
    pub fails: Option<String>,
}

pub async fn listed(host: &Host, key: &[u8]) -> Result<Vec<Node>, Error> {
    let own = host.query(ask::Node { key: key.to_vec() });
    let (own, other) = futures::try_join!(own, listed_beside(host, key))?;
    Ok(own.into_iter().chain(other).collect())
}

/// The other key of the computer `key` is of, where halo lists that one.
pub async fn listed_beside(host: &Host, key: &[u8]) -> Result<Option<Node>, Error> {
    let beside = ask::Beside { key: key.to_vec() };
    match host.query(beside).await? {
        Some(key) => host.query(ask::Node { key }).await,
        None => Ok(None),
    }
}

pub async fn seen(host: Host, key: Vec<u8>) -> Result<Seen, Error> {
    let keys = listed(&host, &key).await?;
    let runs = keys.iter().map(|node| runs_on(&host, node));
    let runs: Vec<Runs> = try_join_all(runs).await?.into_iter().flatten().collect();
    if runs.is_empty() {
        return Ok(Seen { keys, runs });
    }
    let (_, roster, _) = host.query(programs_contract::ask::Roster).await?;
    let named = runs.into_iter().filter_map(|runs| {
        let entry = roster.iter().find(|entry| entry.program == runs.program)?;
        Some(named(&host, schedule_view::code_id(&entry.code), runs))
    });
    let mut runs = try_join_all(named).await?;
    runs.sort_by_cached_key(|runs: &Runs| runs.title.to_lowercase());
    Ok(Seen { keys, runs })
}

/// What stands there, each by its program's id until its code said its name.
async fn runs_on(host: &Host, node: &Node) -> Result<Vec<Runs>, Error> {
    let can = host.query(ask::Machine {
        key: node.key.clone(),
    });
    let (does, can) = futures::try_join!(does_on(host, &node.key), can)?;
    let can = can.unwrap_or_default();
    let standing = does.into_iter();
    let standing = standing.filter_map(|does| Some((does.stands.clone()?, does)));
    let standing: Vec<(Stands, Does)> = standing.collect();
    let is_lent = standing.iter().any(|(stands, _)| stands.for_its_owner);
    let lent = match node.owner.filter(|_| is_lent) {
        Some(owner) => lent_to(host, owner).await?,
        None => Vec::new(),
    };
    let runs = standing.into_iter().map(|(stands, does)| Runs {
        fails: fails(&does, &can, stands.unrunnable),
        title: does.program.clone(),
        program: does.program,
        says: None,
        callers: stands.callers.map(|named| match stands.for_its_owner {
            true => with(named, &lent),
            false => named,
        }),
        for_its_owner: stands.for_its_owner,
    });
    Ok(runs.collect())
}

fn with(mut named: Vec<u64>, lent: &[u64]) -> Vec<u64> {
    for account in lent {
        if !named.contains(account) {
            named.push(*account);
        }
    }
    named
}

async fn named(host: &Host, code: String, runs: Runs) -> Result<Runs, Error> {
    let stated = statement(host, &code).await?;
    Ok(match stated.and_then(|stated| stated.on_a_computer) {
        Some(words) => Runs {
            title: words.title,
            says: Some(words.says),
            ..runs
        },
        None => runs,
    })
}

fn fails(does: &Does, can: &[Capability], unrunnable: Option<String>) -> Option<String> {
    let unable = match able(&does.lacks, can) {
        Able::Yes | Able::Partly(_) => None,
        Able::No(whys) if whys.is_empty() => Some(say!(it_has_not_said_why).to_owned()),
        Able::No(whys) => Some(whys.join(". ")),
    };
    let is_barred = !does.kept_back.is_empty();
    let barred = is_barred.then(|| say!(its_owner_has_not_allowed).to_owned());
    unrunnable.or(unable).or(barred)
}
