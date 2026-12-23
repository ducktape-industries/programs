//! The part of an app that runs on a node, as a view shows it: what it asks for there, the nodes it
//! runs on, and running it on a node of the reader's or stopping it (README).
use halo_contract::{Capability, Contract as Halo, Grants, PlacementId, asks_to};
use program::requires::{self, StatedHalo};
use schedule_view::Reader;
use valset_contract::{Contract as Valset, Motion, PageRequest};
use view::methods::{BlobSection, SectionAsk, Submit};
use view::prelude::*;
use vote_view::RoleVote;

mod door;
mod standing;
#[cfg(test)]
mod tests;
mod ui;

pub use door::{Door, door};
pub use standing::Standing;
pub use ui::{ON_A_NODE, Shown, asked, section, short};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hosted {
    pub asks: Vec<Capability>,
    pub optional: Vec<Capability>,
    pub allowed: bool,
    pub runs_on: Vec<Vec<u8>>,
    pub more: bool,
    pub mine: Vec<Mine>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mine {
    pub key: Vec<u8>,
    pub slot: Option<PlacementId>,
    pub only_you: bool,
    pub by_vote: bool,
    pub refuses: Vec<Capability>,
    pub owner_allows: Vec<Capability>,
    pub computer_lacks: Vec<Capability>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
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

    pub fn votes(&self) -> Vec<halo_contract::Op> {
        match self.unnamed() {
            Some(_) => Vec::new(),
            None => self.lacks.clone(),
        }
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
    let mine = match reader.account {
        Some(account) => mine(&host, &reader, account, &program, &asks).await?,
        None => Vec::new(),
    };
    Ok(Some(Hosted {
        asks,
        optional: whole.optional,
        allowed: row.kept.is_some(),
        runs_on: slots.into_iter().map(|slot| slot.node).collect(),
        more: next.is_some(),
        mine,
    }))
}

async fn mine(
    host: &Host,
    reader: &Reader,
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
    let voices = schedule_view::voices(host, reader).await?.len() as u64;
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
            slot,
            only_you: callers.is_some_and(|callers| callers == [account]),
            by_vote: passes && hosting.chain_places,
            refuses: asks.iter().filter(lacks).copied().collect(),
            computer_lacks: (asks.iter().filter(lacks).copied())
                .filter(|grant| hosting.allowed.contains(grant))
                .collect(),
            owner_allows: hosting.allowed.clone(),
            key: node.key,
        });
    }
    Ok(mine)
}

async fn passes_alone(host: &Host, voices: u64) -> Result<bool, Error> {
    if voices == 0 {
        return Ok(false);
    }
    let waiting = valset_contract::ask::Waiting {
        page: PageRequest {
            after: None,
            limit: Some(1),
        },
    };
    let (needed, _) = host.query(waiting).await?;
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

pub async fn lacks(host: &Host, program: &str, code: &str) -> Result<Option<Row>, Error> {
    let Some(stated) = stated(host, code).await? else {
        return Ok(None);
    };
    let row = beside(host, program, Some(stated)).await?;
    Ok((!row.lacks.is_empty()).then_some(row))
}

pub async fn row(host: &Host, program: &str, code: &str) -> Result<Row, Error> {
    let stated = stated(host, code).await?;
    beside(host, program, stated).await
}

async fn beside(host: &Host, program: &str, stated: Option<StatedHalo>) -> Result<Row, Error> {
    let kept = halo_contract::ask::Grants {
        program: program.to_owned(),
    };
    let kept = host.query(kept).await?;
    let optional = optional(host, program).await?;
    let lacks = stated.map(|stated| lacking(program, stated, kept.clone(), optional.clone()));
    Ok(Row {
        kept,
        optional: optional.unwrap_or_default(),
        lacks: lacks.unwrap_or_default(),
    })
}

async fn optional(host: &Host, program: &str) -> Result<Option<Vec<Capability>>, Error> {
    let asked = halo_contract::ask::Optional {
        program: program.to_owned(),
    };
    match host.query(asked).await {
        Ok(optional) => Ok(Some(optional)),
        Err(refused) if refused.code == abi::reason::INVALID_INPUT => Ok(None),
        Err(refused) => Err(refused),
    }
}

fn lacking(
    program: &str,
    stated: StatedHalo,
    row: Option<Grants>,
    optional: Option<Vec<Capability>>,
) -> Vec<halo_contract::Op> {
    let unlisted = row.is_none();
    let mut row = row.unwrap_or_default();
    let more_grants = joined(&mut row.grants, stated.grants);
    let more_targets = joined(&mut row.targets, stated.targets);
    let offered = (stated.optional.into_iter())
        .filter(|grant| !row.grants.contains(grant))
        .collect();
    let optional = optional.and_then(|mut optional| {
        joined(&mut optional, offered).then(|| halo_contract::Op::Optional {
            program: program.to_owned(),
            grants: optional,
        })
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

// What a vote for one of a row's ops lets the program do.
pub fn allows(op: &halo_contract::Op) -> Option<String> {
    let does = |grants: &[Capability]| {
        let each = grants.iter().map(|grant| asks_to(*grant).to_lowercase());
        each.collect::<Vec<_>>().join(", ")
    };
    match op {
        halo_contract::Op::Optional { program, grants } => Some(format!(
            "Let {program}, on a node whose owner also allows it, {}",
            does(grants)
        )),
        halo_contract::Op::Grants {
            program,
            grants: Some(row),
        } => {
            let targets = match row.targets.is_empty() {
                true => String::new(),
                false => format!("; it writes to {} beside itself", row.targets.join(", ")),
            };
            let does = does(&row.grants);
            Some(format!(
                "Let {program} run on nodes and there {does}{targets}"
            ))
        }
        _ => None,
    }
}

pub fn motion(op: &halo_contract::Op) -> Motion {
    Motion::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(op),
    }
}

pub async fn vote(host: &Host, op: &halo_contract::Op) -> Result<RoleVote, String> {
    let motion = motion(op);
    let voted = valset_contract::Op::Vote(motion.clone());
    let sent = host.ask::<Submit<Valset>>(voted).await;
    vote_view::submitted(host, motion, sent).await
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
        Press::Stop(id) => design::failure(
            &host
                .ask::<Submit<Halo>>(halo_contract::Op::Unplace { id })
                .await,
        ),
        Press::Run(node) => {
            if let Some(problem) = reopened(&host, &node).await {
                return Ok(Some(problem));
            }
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

async fn reopened(host: &Host, node: &Mine) -> Option<String> {
    if node.refuses.is_empty() {
        return None;
    }
    let grants = node.owner_allows.iter().chain(&node.refuses);
    let allow = halo_contract::Op::Allow {
        node: node.key.clone(),
        grants: grants.copied().collect(),
    };
    design::failure(&host.ask::<Submit<Halo>>(allow).await)
}

pub fn stopped(voted: Result<RoleVote, String>) -> Option<String> {
    match voted {
        Ok(RoleVote::Applied) => None,
        Ok(waiting) => Some(waiting.message()),
        Err(problem) => Some(problem),
    }
}
