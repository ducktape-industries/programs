//! The part of an app that runs on a node, as a view shows it: what it asks for there, the nodes it
//! runs on, and running it on a node of the reader's or stopping it (README).

#[macro_use(say)]
extern crate view as _;

use futures::future::{join_all, try_join_all};
use halo_contract::{
    Callers, Capability, Contract as Halo, Grants, PlacementId, lacking, placed_with, unheld,
};
pub use program::requires::WorksFor;
use program::requires::{self, Stated};
use schedule_view::{Reader, Waits};
use view::methods::{BlobSection, BulkStep, SectionAsk, Submitted};
use view::prelude::*;
use vote_view::{RoleVote, Undone, reads};

mod computer;
mod door;
mod network;
mod seen;
mod standing;
#[cfg(test)]
mod tests;
mod ui;

use computer::Put;
pub use computer::{
    Able, Answers, Asks, AtWork, Computer, Computers, Does, Limits, Slot, Stands, Unsent, answer,
    ask_for_work, computers, lets, limit_use, open_to_everyone, switch_off, switch_on, take,
    take_out, turn_away,
};
pub use door::{Door, door};
pub use network::{Says, motion};
pub use seen::{Runs, Seen, listed, listed_beside, seen};
pub use standing::Standing;
pub use ui::{Shown, asked, asks_first, barred, called, section};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hosted {
    pub asks: Vec<Capability>,
    pub targets: Vec<String>,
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
    /// Whom it answers there; none where it does not stand or nobody calls it.
    pub answers: Option<Answers>,
    /// All the app does there once its owner runs it, or lets it do what a new version asks for.
    pub placing: Vec<Capability>,
    /// What of that its owner has yet to let it do.
    pub refuses: Vec<Capability>,
    pub works_for: WorksFor,
    /// Everyone in the network may use every program there.
    pub is_open: bool,
    pub says: Says,
    pub computer_lacks: Vec<Capability>,
    /// Why the computer cannot do what it lacks, as it told; none where its own settings leave it out.
    pub cannot: Vec<String>,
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
    /// What its code states and the vote has yet to let it have, some of which it works without.
    pub lacks: Vec<halo_contract::Op>,
}

impl Row {
    pub fn holds(&self, grant: Capability) -> bool {
        let kept = self.kept.iter().flat_map(|row| &row.grants);
        kept.chain(&self.optional).any(|held| *held == grant)
    }

    /// Whether it lacks what its code does not do its work without.
    pub fn lacks_a_need(&self) -> bool {
        use halo_contract::Op;
        let is_needed = |op: &Op| matches!(op, Op::ChangeGrants { .. } | Op::Grants { .. });
        self.lacks.iter().any(is_needed)
    }

    /// Whether what it lacks stays out of the vote that brings its code (`halo_contract::waits_for_owners`).
    pub fn waits_for_owners(&self) -> bool {
        halo_contract::waits_for_owners(self.kept.as_ref(), &self.lacks)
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
    let stated = statement(&host, &code).await?.unwrap_or_default();
    let words = stated.on_a_computer.as_ref();
    let works_for = words.map_or(WorksFor::Unasked, |words| words.works_for);
    let row = beside(&host, &program, stated).await?;
    let whole = row.completed();
    let Some(kept) = whole.kept else {
        return Ok(None);
    };
    let (asks, targets) = (kept.grants, kept.targets);
    let slots = halo_contract::ask::SlotsOf {
        program: program.clone(),
        after: None,
        limit: None,
    };
    let mine = async {
        let takes = (asks.as_slice(), whole.optional.as_slice());
        mine(&host, &reader, &program, takes, works_for).await
    };
    let ((_, slots, next), mine) = futures::try_join!(host.query(slots), mine)?;
    Ok(Some(Hosted {
        asks,
        targets,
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
    program: &str,
    (needs, optional): (&[Capability], &[Capability]),
    works_for: WorksFor,
) -> Result<Vec<Mine>, Error> {
    let Some(owner) = reader.account else {
        return Ok(Vec::new());
    };
    let owned = halo_contract::ask::NodesOf {
        owner,
        after: None,
        limit: None,
    };
    let (_, nodes, _) = host.query(owned).await?;
    if nodes.is_empty() {
        return Ok(Vec::new());
    }
    let says = Says::read(host, reader).await?;
    let mine = nodes.into_iter().map(|node| async move {
        let key = node.key;
        let hosting = host.query(halo_contract::ask::Hosting { key: key.clone() });
        let machine = host.query(halo_contract::ask::Machine { key: key.clone() });
        let lent = host.query(halo_contract::ask::Lent { node: key.clone() });
        let there = computer::does_there(host, &key, program);
        let (hosting, can, lent, there) = futures::try_join!(hosting, machine, lent, there)?;
        let Some(hosting) = hosting else {
            return Ok(None);
        };
        let can = can.unwrap_or_default();
        let (may, stands) = match there {
            Some(there) => (there.may.0, there.stands),
            None => (Vec::new(), None),
        };
        let refuses = unheld(&may, placed_with(needs, optional, &hosting.allowed));
        let called = stands.as_ref().filter(|_| works_for != WorksFor::Unasked);
        let answers = called.map(|stands| {
            Answers::of(stands.callers.as_deref(), Some(owner), stands.for_its_owner)
        });
        let computer_lacks = needs.iter().filter(|grant| !can.contains(grant));
        let computer_lacks: Vec<Capability> = computer_lacks.copied().collect();
        let cannot = match computer_lacks.is_empty() {
            true => Vec::new(),
            false => cannot(host, &key, &computer_lacks).await?,
        };
        Ok::<_, Error>(Some(Mine {
            slot: stands.map(|stands| stands.id),
            answers,
            placing: [may, refuses.clone()].concat(),
            refuses,
            works_for,
            is_open: (lent.and_then(|lent| lent.read())).is_some_and(|lent| lent.anyone.0),
            says,
            computer_lacks,
            cannot,
            key,
        }))
    });
    Ok(try_join_all(mine).await?.into_iter().flatten().collect())
}

async fn cannot(host: &Host, key: &[u8], lacks: &[Capability]) -> Result<Vec<String>, Error> {
    let told = halo_contract::ask::Lacks { key: key.to_vec() };
    let told = host.query(told).await?.into_iter();
    let whys = told.filter(|(grant, _)| lacks.contains(grant));
    Ok(computer::each_once(whys.map(|(_, why)| why)))
}

async fn statement(host: &Host, code: &str) -> Result<Option<Stated>, Error> {
    let asked = SectionAsk {
        id: code.to_owned(),
        name: requires::SECTION.to_owned(),
    };
    let held = host.ask::<BlobSection>(asked).await?;
    let Some(section) = held.and_then(|held| held.section) else {
        return Ok(None);
    };
    Ok(Some(requires::read(&section)?))
}

pub async fn unvoted(host: &Host, program: &str, code: &str) -> Result<Option<Row>, Error> {
    let stated = statement(host, code).await?;
    let Some(stated) = stated.filter(|stated| stated.halo.is_some()) else {
        return Ok(None);
    };
    let row = beside(host, program, stated).await?;
    Ok((!row.lacks.is_empty()).then_some(row))
}

pub async fn row(host: &Host, program: &str, code: &str) -> Result<Row, Error> {
    let stated = statement(host, code).await?;
    beside(host, program, stated.unwrap_or_default()).await
}

async fn beside(host: &Host, program: &str, stated: Stated) -> Result<Row, Error> {
    let kept = halo_contract::ask::Grants {
        program: program.to_owned(),
    };
    let kept = host.query(kept).await?;
    let optional = optional(host, program).await?;
    let lacks = match stated.halo {
        Some(needs) => lacking(program, needs, kept.clone(), optional.clone()),
        None => Vec::new(),
    };
    let row = Row {
        kept,
        optional: optional.unwrap_or_default(),
        lacks,
    };
    Ok(row.read_by_halo(host).await)
}

async fn change_or_whole(
    host: &Host,
    change: halo_contract::Op,
    whole: halo_contract::Op,
) -> halo_contract::Op {
    match reads(host, halo_contract::PROGRAM, abi::encode(&change)).await {
        true => change,
        false => whole,
    }
}

async fn optional(host: &Host, program: &str) -> Result<Option<Vec<Capability>>, Error> {
    let asked = halo_contract::ask::Optional {
        program: program.to_owned(),
    };
    host.query_where_known(asked).await
}

/// The reader's vote for `op`, joined where it waits among the motions the reader was shown.
pub async fn vote(host: &Host, op: &halo_contract::Op, waits: &Waits) -> Result<RoleVote, Undone> {
    schedule_view::cast(host, waits.vote(motion(op))).await
}

pub async fn allow(
    host: &Host,
    rows: &[halo_contract::Op],
    waits: &Waits,
) -> Result<Vec<RoleVote>, Undone> {
    let mut counted = Vec::new();
    for row in rows {
        let vote = vote(host, row, waits).await?;
        counted.extend((vote != RoleVote::Applied).then_some(vote));
    }
    Ok(counted)
}

impl Mine {
    /// Its owner lets the app do there all it asks for, beside what it does.
    fn lets(&self, program: &str) -> halo_contract::Op {
        let nobody_new = Callers::Named(Vec::new());
        computer::place(&self.key, program, &self.placing, nobody_new)
    }
}

pub async fn send(host: Host, program: String, press: Press) -> Result<(), Undone> {
    let node = match press {
        Press::Run(node) => node,
        Press::Stop(slot) => return switch_off(host, slot).await,
    };
    let put = Put {
        node: &node.key,
        program: &program,
        does: &node.placing,
        works_for: node.works_for,
        is_open: node.is_open,
    };
    let (place, work) = put.ops();
    network::in_one_act(&host, vec![place], node.says.of(None, work)).await
}

fn kept(sent: &Result<Submitted, Error>) -> Result<(), Undone> {
    Undone::of(sent).map_or(Ok(()), Err)
}

/// The reader's yes on each computer of theirs that runs `program`, to what a vote would have it do
/// there beside what it does: halo takes that vote once the owner of every such computer said so.
pub fn yes_where_it_runs(program: &str, mine: &[Mine]) -> Vec<BulkStep> {
    let runs = mine.iter().filter(|node| node.slot.is_some());
    let asks = runs.filter(|node| !node.refuses.is_empty());
    asks.map(|node| network::step::<Halo>(&node.lets(program)))
        .collect()
}

pub fn stopped(voted: Result<RoleVote, Undone>) -> Option<Undone> {
    match voted {
        Ok(RoleVote::Applied) => None,
        Ok(waiting) => Some(waiting.into()),
        Err(undone) => Some(undone),
    }
}

view::sentences!();
