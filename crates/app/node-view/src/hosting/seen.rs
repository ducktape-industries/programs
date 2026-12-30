//! A computer as anybody may read it: the keys halo lists it by, whose it is, and what stands there for
//! the network, in the words the programs state themselves (README).
use computers_view::statement;
use futures::future::try_join_all;
use halo_contract::{Capability, Does, Node, ask};
use program::requires::WorksFor;
use view::prelude::*;

use super::computer::{Able, Answers, able, does_on};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Seen {
    /// The computer's keys as halo lists them, the one asked first; none where it lists neither.
    pub(crate) keys: Vec<Node>,
    pub(crate) runs: Vec<Runs>,
}

/// A program that stands on a computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Runs {
    pub(crate) program: String,
    pub(crate) title: String,
    pub(crate) says: Option<String>,
    /// None for one that nobody calls there, or whose code does not say.
    pub(crate) answers: Option<Answers>,
    /// Why it does not run though it stands there.
    pub(crate) fails: Option<String>,
}

pub(crate) async fn listed(host: &Host, key: &[u8]) -> Result<Vec<Node>, Error> {
    let own = host.query(ask::Node { key: key.to_vec() });
    let (own, other) = futures::try_join!(own, listed_beside(host, key))?;
    Ok(own.into_iter().chain(other).collect())
}

/// The other key of the computer `key` is of, where halo lists that one.
pub(crate) async fn listed_beside(host: &Host, key: &[u8]) -> Result<Option<Node>, Error> {
    let beside = ask::Beside { key: key.to_vec() };
    match host.query(beside).await? {
        Some(key) => host.query(ask::Node { key }).await,
        None => Ok(None),
    }
}

pub(crate) async fn seen(host: Host, key: Vec<u8>) -> Result<Seen, Error> {
    let keys = listed(&host, &key).await?;
    let runs = keys.iter().map(|node| runs_on(&host, node));
    let runs: Vec<Runs> = try_join_all(runs).await?.into_iter().flatten().collect();
    if runs.is_empty() {
        return Ok(Seen { keys, runs });
    }
    let (_, roster, _) = host.query(programs_role::ask::Roster).await?;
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
    let runs = does.into_iter().filter_map(|does| {
        let stands = does.stands.clone()?;
        Some(Runs {
            answers: Some(Answers::of(
                stands.callers.as_deref(),
                node.owner,
                stands.for_its_owner,
            )),
            fails: fails(&does, &can, stands.unrunnable),
            title: does.program.clone(),
            program: does.program,
            says: None,
        })
    });
    Ok(runs.collect())
}

async fn named(host: &Host, code: String, runs: Runs) -> Result<Runs, Error> {
    let stated = statement(host, &code).await?;
    Ok(match stated.and_then(|stated| stated.on_a_computer) {
        Some(words) => Runs {
            title: words.title,
            says: Some(words.says),
            answers: runs
                .answers
                .filter(|_| words.works_for != WorksFor::Unasked),
            ..runs
        },
        None => Runs {
            answers: None,
            ..runs
        },
    })
}

fn fails(does: &Does, can: &[Capability], unrunnable: Option<String>) -> Option<String> {
    let unable = match able(&does.lacks, can) {
        Able::Yes | Able::Partly(_) => None,
        Able::No { whys, .. } if whys.is_empty() => Some(say!(it_has_not_said_why).to_owned()),
        Able::No { whys, .. } => Some(whys.join(". ")),
    };
    let is_barred = !does.kept_back.is_empty();
    let barred = is_barred.then(|| say!(its_owner_has_not_allowed).to_owned());
    unrunnable.or(unable).or(barred)
}
