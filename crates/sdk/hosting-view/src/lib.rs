//! The part of an app that runs on a node, as a view shows it: what it asks for there, the nodes it
//! runs on, and running it on a node of the reader's or stopping it (README).
use halo_contract::{Capability, Contract as Halo, Grants, PlacementId};
use program::requires::{self, StatedHalo};
use schedule_view::Reader;
use valset_contract::{Contract as Valset, Motion, PageRequest};
use view::methods::{BlobSection, ChainStatus, SectionAsk, Submit};
use view::prelude::*;
use vote_view::RoleVote;

#[cfg(test)]
mod tests;
mod ui;

pub use ui::{Shown, asks_to, section, short};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hosted {
    pub asks: Vec<Capability>,
    pub optional: Vec<Capability>,
    pub allowed: bool,
    pub lacks: Vec<halo_contract::Op>,
    pub votes: bool,
    pub runs_on: Vec<Vec<u8>>,
    pub more: bool,
    pub mine: Vec<Mine>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mine {
    pub key: Vec<u8>,
    pub connected: bool,
    pub slot: Option<PlacementId>,
    pub only_you: bool,
    pub by_vote: bool,
    pub refuses: Vec<Capability>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
    Allow(Vec<halo_contract::Op>),
    Run(Mine),
    Stop(PlacementId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub kept: Option<Grants>,
    pub optional: Vec<Capability>,
    pub lacks: Vec<halo_contract::Op>,
}

impl Row {
    pub fn holds(&self, grant: Capability) -> bool {
        let kept = self.kept.iter().flat_map(|row| &row.grants);
        kept.chain(&self.optional).any(|held| *held == grant)
    }

    pub fn completed(&self) -> Row {
        let mut whole = Row {
            lacks: Vec::new(),
            ..self.clone()
        };
        for op in &self.lacks {
            match op {
                halo_contract::Op::Grants { grants, .. } => whole.kept = grants.clone(),
                halo_contract::Op::Optional { grants, .. } => whole.optional = grants.clone(),
                _ => {}
            }
        }
        whole
    }
}

pub async fn read(
    host: Host,
    reader: Reader,
    program: String,
    code: String,
) -> Result<Option<Hosted>, Error> {
    let row = row(&host, &program, &code).await?;
    let whole = row.completed();
    let Some(asks) = whole.kept.map(|kept| kept.grants) else {
        return Ok(None);
    };
    let slots = halo_contract::ask::SlotsOf {
        program: program.clone(),
        after: None,
        limit: None,
    };
    let (_, slots, next) = host.query(slots).await?;
    let voices = schedule_view::voices(&host, &reader).await?.len() as u64;
    let mine = match reader.account {
        Some(account) => mine(&host, voices, account, &program, &asks).await?,
        None => Vec::new(),
    };
    Ok(Some(Hosted {
        asks,
        optional: whole.optional,
        allowed: row.kept.is_some(),
        lacks: row.lacks,
        votes: voices > 0,
        runs_on: slots.into_iter().map(|slot| slot.node).collect(),
        more: next.is_some(),
        mine,
    }))
}

async fn mine(
    host: &Host,
    voices: u64,
    account: u64,
    program: &str,
    asks: &[Capability],
) -> Result<Vec<Mine>, Error> {
    let owned = halo_contract::ask::NodesOf {
        owner: account,
        after: None,
        limit: None,
    };
    let (_, nodes, _) = host.query(owned).await?;
    if nodes.is_empty() {
        return Ok(Vec::new());
    }
    let connected = host.ask::<ChainStatus>(()).await?.identity;
    let passes = passes_alone(host, voices).await?;
    let mut mine = Vec::with_capacity(nodes.len());
    for node in nodes {
        let hosting = halo_contract::ask::Hosting {
            key: node.key.clone(),
        };
        let Some(hosting) = host.query(hosting).await? else {
            continue;
        };
        let slot = halo_contract::ask::SlotOf {
            program: program.to_owned(),
            node: node.key.clone(),
        };
        let slot = host.query(slot).await?.map(|slot| slot.id);
        let terms = match slot {
            Some(id) => host.query(halo_contract::ask::Terms { id }).await?,
            None => None,
        };
        let callers = terms.and_then(|terms| terms.callers);
        let lacks = |grant: &&Capability| !hosting.takes.contains(grant);
        mine.push(Mine {
            connected: node.key == connected,
            slot,
            only_you: callers.is_some_and(|callers| callers == [account]),
            by_vote: passes && hosting.chain_places,
            refuses: asks.iter().filter(lacks).copied().collect(),
            key: node.key,
        });
    }
    Ok(mine)
}

async fn passes_alone(host: &Host, voices: u64) -> Result<bool, Error> {
    if voices == 0 {
        return Ok(false);
    }
    let motions = valset_contract::ask::Motions {
        page: PageRequest {
            after: None,
            limit: Some(1),
        },
    };
    let (needed, _) = host.query(motions).await?;
    Ok(voices >= needed)
}

async fn stated(host: &Host, code: &str) -> Result<Option<StatedHalo>, Error> {
    let asked = SectionAsk {
        id: code.to_owned(),
        name: requires::SECTION.to_owned(),
    };
    let held = host.ask::<BlobSection>(asked).await?;
    let Some(section) = held.and_then(|held| held.section) else {
        return Ok(None);
    };
    Ok(requires::read(&section)?.halo)
}

pub async fn rows(host: &Host, program: &str, code: &str) -> Result<Vec<halo_contract::Op>, Error> {
    Ok(row(host, program, code).await?.lacks)
}

pub async fn row(host: &Host, program: &str, code: &str) -> Result<Row, Error> {
    let kept = halo_contract::ask::Grants {
        program: program.to_owned(),
    };
    let kept = host.query(kept).await?;
    let optional = halo_contract::ask::Optional {
        program: program.to_owned(),
    };
    let optional = host.query(optional).await?;
    let lacks = match stated(host, code).await? {
        Some(stated) => lacking(program, stated, kept.clone(), optional.clone()),
        None => Vec::new(),
    };
    Ok(Row {
        kept,
        optional,
        lacks,
    })
}

fn lacking(
    program: &str,
    stated: StatedHalo,
    row: Option<Grants>,
    mut optional: Vec<Capability>,
) -> Vec<halo_contract::Op> {
    let unlisted = row.is_none();
    let mut row = row.unwrap_or_default();
    let more_grants = joined(&mut row.grants, stated.grants);
    let more_targets = joined(&mut row.targets, stated.targets);
    let offered = (stated.optional.into_iter())
        .filter(|grant| !row.grants.contains(grant))
        .collect();
    let optional = joined(&mut optional, offered).then(|| halo_contract::Op::Optional {
        program: program.to_owned(),
        grants: optional,
    });
    let changed = [unlisted, more_grants, more_targets].contains(&true);
    let grants = changed.then(|| halo_contract::Op::Grants {
        program: program.to_owned(),
        grants: Some(row),
    });
    grants.into_iter().chain(optional).collect()
}

fn joined<T: PartialEq>(held: &mut Vec<T>, stated: Vec<T>) -> bool {
    let before = held.len();
    for each in stated {
        if !held.contains(&each) {
            held.push(each);
        }
    }
    held.len() > before
}

pub fn motion(op: &halo_contract::Op) -> Motion {
    Motion::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(op),
    }
}

pub async fn vote(host: &Host, op: &halo_contract::Op) -> Result<RoleVote, String> {
    let voted = valset_contract::Op::Vote(motion(op));
    let sent = host.ask::<Submit<Valset>>(voted).await;
    vote_view::submitted(host, sent).await
}

pub async fn allow(host: &Host, rows: &[halo_contract::Op]) -> Option<String> {
    let mut waiting = None;
    for row in rows {
        match vote(host, row).await {
            Ok(RoleVote::Applied) => {}
            Ok(counted) => waiting = Some(counted.message()),
            Err(problem) => return Some(problem),
        }
    }
    waiting
}

pub async fn send(host: Host, program: String, press: Press) -> Result<Option<String>, Error> {
    Ok(match press {
        Press::Allow(rows) => allow(&host, &rows).await,
        Press::Stop(id) => design::failure(
            &host
                .ask::<Submit<Halo>>(halo_contract::Op::Unplace { id })
                .await,
        ),
        Press::Run(node) => {
            let place = halo_contract::Op::PlaceOn {
                node: node.key,
                program,
                folder: None,
            };
            match node.by_vote {
                true => stopped(vote(&host, &place).await),
                false => design::failure(&host.ask::<Submit<Halo>>(place).await),
            }
        }
    })
}

pub fn stopped(voted: Result<RoleVote, String>) -> Option<String> {
    match voted {
        Ok(RoleVote::Applied) => None,
        Ok(waiting) => Some(waiting.message()),
        Err(problem) => Some(problem),
    }
}
