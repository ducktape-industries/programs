//! The part of an app that runs on a node, as a view shows it: what it asks for there, the nodes it
//! runs on, and running it on a node of the reader's or stopping it (README).
use futures::future::{join_all, try_join_all};
use halo_contract::{Capability, Contract as Halo, Grants, PlacementId, asks_to};
use program::requires::{self, StatedHalo};
use schedule_view::{Reader, Waits};
use valset_contract::Motion;
use view::methods::{BlobSection, ProgramDescribe, SectionAsk, Submit};
use view::prelude::*;
use vote_view::{RoleVote, Undone};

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
    pub allowed: Vec<Capability>,
    pub refuses: Vec<Capability>,
    pub computer_lacks: Vec<Capability>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
    Run(Mine),
    Stop(PlacementId),
}

impl Press {
    pub fn is_on(&self, node: &Mine) -> bool {
        match self {
            Press::Run(pressed) => pressed.key == node.key,
            Press::Stop(slot) => node.slot == Some(*slot),
        }
    }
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
                halo_contract::Op::ChangeGrants { add, .. } => {
                    let kept = whole.kept.get_or_insert_default();
                    kept.grants.extend(add.grants.iter().copied());
                    kept.targets.extend(add.targets.iter().cloned());
                }
                halo_contract::Op::ChangeOptional { add, .. } => {
                    whole.optional.extend(add.iter().copied());
                }
                halo_contract::Op::Grants { grants, .. } => whole.kept = grants.clone(),
                halo_contract::Op::Optional { grants, .. } => whole.optional = grants.clone(),
                _ => {}
            }
        }
        whole
    }

    async fn read_by_halo(mut self, host: &Host) -> Row {
        let ends = self.completed();
        let read = self.lacks.into_iter().map(|change| {
            let whole = match &change {
                halo_contract::Op::ChangeGrants { program, .. } => halo_contract::Op::Grants {
                    program: program.clone(),
                    grants: ends.kept.clone(),
                },
                halo_contract::Op::ChangeOptional { program, .. } => halo_contract::Op::Optional {
                    program: program.clone(),
                    grants: ends.optional.clone(),
                },
                other => other.clone(),
            };
            change_or_whole(host, change, whole)
        });
        self.lacks = join_all(read).await;
        self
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
    let mine = async {
        match reader.account {
            Some(account) => mine(&host, &reader, account, &program, &asks).await,
            None => Ok(Vec::new()),
        }
    };
    let ((_, slots, next), mine) = futures::try_join!(host.query(slots), mine)?;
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
    let mine = nodes.into_iter().map(|node| async move {
        let hosting = host.query(halo_contract::ask::Hosting {
            key: node.key.clone(),
        });
        let slot = host.query(halo_contract::ask::SlotOf {
            program: program.to_owned(),
            node: node.key.clone(),
        });
        let Some(hosting) = hosting.await? else {
            return Ok(None);
        };
        let slot = slot.await?.map(|slot| slot.id);
        let terms = match slot {
            Some(id) => host.query(halo_contract::ask::Terms { id }).await?,
            None => None,
        };
        let callers = terms.and_then(|terms| terms.callers);
        let lacks = |grant: &&Capability| !hosting.takes.contains(grant);
        Ok::<_, Error>(Some(Mine {
            slot,
            only_you: callers.is_some_and(|callers| callers == [account]),
            by_vote: passes && hosting.chain_places,
            refuses: asks.iter().filter(lacks).copied().collect(),
            computer_lacks: (asks.iter().filter(lacks).copied())
                .filter(|grant| hosting.allowed.contains(grant))
                .collect(),
            allowed: hosting.allowed,
            key: node.key,
        }))
    });
    Ok(try_join_all(mine).await?.into_iter().flatten().collect())
}

async fn passes_alone(host: &Host, voices: u64) -> Result<bool, Error> {
    if voices == 0 {
        return Ok(false);
    }
    let open = schedule_view::motions(host).await?;
    Ok(voices >= open.needed)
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
    let row = Row {
        kept,
        optional: optional.unwrap_or_default(),
        lacks: lacks.unwrap_or_default(),
    };
    Ok(row.read_by_halo(host).await)
}

async fn change_or_whole(
    host: &Host,
    change: halo_contract::Op,
    whole: halo_contract::Op,
) -> halo_contract::Op {
    let asked = (halo_contract::PROGRAM.to_owned(), abi::encode(&change));
    match host.ask::<ProgramDescribe>(asked).await {
        Ok(Some(_)) => change,
        _ => whole,
    }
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
    let row = row.unwrap_or_default();
    let held_or_offered = optional.map(|optional| {
        let kept = row.grants.iter().chain(&stated.grants);
        kept.copied().chain(optional).collect::<Vec<_>>()
    });
    let optional = held_or_offered
        .map(|known| unheld(&known, stated.optional))
        .filter(|add| !add.is_empty())
        .map(|add| halo_contract::Op::ChangeOptional {
            program: program.to_owned(),
            add,
            remove: Vec::new(),
        });
    let add = Grants {
        grants: unheld(&row.grants, stated.grants),
        targets: unheld(&row.targets, stated.targets),
    };
    let lacks_some = unlisted || add != Grants::default();
    let grants = lacks_some.then(|| halo_contract::Op::ChangeGrants {
        program: program.to_owned(),
        add,
        remove: Grants::default(),
    });
    grants.into_iter().chain(optional).collect()
}

fn unheld<T: PartialEq>(held: &[T], stated: Vec<T>) -> Vec<T> {
    let mut lacking = Vec::new();
    for each in stated {
        let known = held.contains(&each) || lacking.contains(&each);
        if !known {
            lacking.push(each);
        }
    }
    lacking
}

// What a vote for one of a row's ops lets the program do.
pub fn allows(op: &halo_contract::Op) -> Option<String> {
    let does = |grants: &[Capability]| {
        let each = grants.iter().map(|grant| asks_to(*grant).to_lowercase());
        each.collect::<Vec<_>>().join(", ")
    };
    match op {
        halo_contract::Op::ChangeOptional { program, add, .. }
        | halo_contract::Op::Optional {
            program,
            grants: add,
        } => Some(format!(
            "Let {program}, on a node whose owner also allows it, {}",
            does(add)
        )),
        halo_contract::Op::ChangeGrants { program, add, .. }
        | halo_contract::Op::Grants {
            program,
            grants: Some(add),
        } => {
            let there = match add.grants.is_empty() {
                true => String::new(),
                false => format!(" and there {}", does(&add.grants)),
            };
            let targets = match add.targets.is_empty() {
                true => String::new(),
                false => format!("; it writes to {} beside itself", add.targets.join(", ")),
            };
            Some(format!("Let {program} run on nodes{there}{targets}"))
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

/// The reader's vote for `op`, joined where it waits among the motions the reader was shown.
pub async fn vote(host: &Host, op: &halo_contract::Op, waits: &Waits) -> Result<RoleVote, Undone> {
    schedule_view::cast(host, waits.vote(motion(op))).await
}

pub async fn allow(
    host: &Host,
    rows: &[halo_contract::Op],
    bulks: bool,
    waits: &Waits,
) -> Result<Vec<RoleVote>, Undone> {
    let goes_as_one = bulks && rows.len() > 1;
    if goes_as_one {
        let votes = rows.iter().map(motion).collect();
        return schedule_view::send_as_one(host, &[], votes, Vec::new(), waits).await;
    }
    let mut counted = Vec::new();
    for row in rows {
        let vote = vote(host, row, waits).await?;
        counted.extend((vote != RoleVote::Applied).then_some(vote));
    }
    Ok(counted)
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
                true => {
                    stopped(vote(&host, &place, &Waits::default()).await).map(|undone| undone.why)
                }
                false => design::failure(&host.ask::<Submit<Halo>>(place).await),
            }
        }
    })
}

async fn reopened(host: &Host, node: &Mine) -> Option<String> {
    if node.refuses.is_empty() {
        return None;
    }
    let change = halo_contract::Op::ChangeAllowed {
        node: node.key.clone(),
        add: node.refuses.clone(),
        remove: Vec::new(),
    };
    let whole = halo_contract::Op::Allow {
        node: node.key.clone(),
        grants: [
            &node.allowed[..],
            &unheld(&node.allowed, node.refuses.clone()),
        ]
        .concat(),
    };
    let allow = change_or_whole(host, change, whole).await;
    design::failure(&host.ask::<Submit<Halo>>(allow).await)
}

pub fn stopped(voted: Result<RoleVote, Undone>) -> Option<Undone> {
    match voted {
        Ok(RoleVote::Applied) => None,
        Ok(waiting) => Some(waiting.into()),
        Err(undone) => Some(undone),
    }
}
