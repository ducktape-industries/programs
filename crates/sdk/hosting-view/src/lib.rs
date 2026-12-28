//! The part of an app that runs on a node, as a view shows it: what it asks for there, the nodes it
//! runs on, and running it on a node of the reader's or stopping it (README).

#[macro_use(say)]
extern crate view as _;

use futures::future::{join_all, try_join_all};
use halo_contract::{
    Capability, Contract as Halo, Grants, PlacementId, lacking, unheld, unsaid_of_owners,
};
use program::requires::{self, Stated};
use schedule_view::{Reader, Waits, known};
use valset_contract::Motion;
use view::methods::{BlobSection, SectionAsk, Submit};
use view::prelude::*;
use vote_view::{RoleVote, Undone, reads};

mod computer;
mod door;
mod standing;
#[cfg(test)]
mod tests;
mod ui;

pub use computer::{
    Able, Answers, AtWork, Computer, Computers, Does, Rule, Rules, Stands, Whom, answer, computers,
    set_rule, starts, switch_off, switch_on, take, take_out, turn_away,
};
pub use door::{Door, door};
pub use standing::Standing;
pub use ui::{Shown, asked, section, short};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hosted {
    pub asks: Vec<Capability>,
    pub optional: Vec<Capability>,
    /// Whether the vote has yet to say if it starts by itself on the computers people add.
    pub undecided: bool,
    pub allowed: bool,
    pub runs_on: Vec<Vec<u8>>,
    pub more: bool,
    pub mine: Vec<Mine>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mine {
    pub key: Vec<u8>,
    pub slot: Option<PlacementId>,
    pub answers: Option<Answers>,
    pub by_vote: bool,
    pub allowed: Vec<Capability>,
    pub refuses: Vec<Capability>,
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
    /// What its code does not do its work without.
    pub lacks: Vec<halo_contract::Op>,
    /// What the vote has not said of it on the computers people add: it works without that word.
    pub undecided: Option<halo_contract::Op>,
}

impl Row {
    pub fn holds(&self, grant: Capability) -> bool {
        let kept = self.kept.iter().flat_map(|row| &row.grants);
        kept.chain(&self.optional).any(|held| *held == grant)
    }

    pub fn votes(&self) -> Vec<halo_contract::Op> {
        match self.unnamed() {
            Some(_) => Vec::new(),
            None => self.unvoted().cloned().collect(),
        }
    }

    fn unvoted(&self) -> impl Iterator<Item = &halo_contract::Op> {
        self.lacks.iter().chain(&self.undecided)
    }

    pub fn completed(&self) -> Row {
        let mut whole = Row {
            lacks: Vec::new(),
            undecided: None,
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
        undecided: row.undecided.is_some(),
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
        let rows = match slot {
            Some(_) => computer::does_on(host, &node.key).await?,
            None => Vec::new(),
        };
        let stands = rows.into_iter().find(|row| row.program == program);
        let stands = stands.and_then(|row| row.stands);
        let lacks = |grant: &&Capability| !hosting.takes.contains(grant);
        let computer_lacks: Vec<Capability> = (asks.iter().filter(lacks).copied())
            .filter(|grant| hosting.allowed.contains(grant))
            .collect();
        let cannot = match computer_lacks.is_empty() {
            true => Vec::new(),
            false => cannot(host, &node.key, &computer_lacks).await?,
        };
        Ok::<_, Error>(Some(Mine {
            slot,
            answers: stands.map(|stands| Answers::of(&stands, account)),
            by_vote: passes && hosting.chain_places,
            refuses: asks.iter().filter(lacks).copied().collect(),
            computer_lacks,
            cannot,
            allowed: hosting.allowed,
            key: node.key,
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

async fn passes_alone(host: &Host, voices: u64) -> Result<bool, Error> {
    if voices == 0 {
        return Ok(false);
    }
    let open = schedule_view::motions(host).await?;
    Ok(voices >= open.needed)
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
    let is_left = row.unvoted().next().is_some();
    Ok(is_left.then_some(row))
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
    let (lacks, undecided) = match stated.halo {
        Some(needs) => {
            let has_switch = stated.on_a_computer.is_some_and(|does| does.has_switch);
            let ruled = of_owners(host, program).await?;
            (
                lacking(program, needs, kept.clone(), optional.clone()),
                unsaid_of_owners(program, has_switch, ruled),
            )
        }
        None => (Vec::new(), None),
    };
    let row = Row {
        kept,
        optional: optional.unwrap_or_default(),
        lacks,
        undecided,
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
    known(host.query(asked).await)
}

async fn of_owners(host: &Host, program: &str) -> Result<Option<Option<bool>>, Error> {
    let asked = halo_contract::ask::ForOwners {
        program: program.to_owned(),
    };
    known(host.query(asked).await)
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
    waits: &Waits,
) -> Result<Vec<RoleVote>, Undone> {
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
            let opened = reopened(&host, &node.key, &node.allowed, &node.refuses);
            if let Some(problem) = opened.await {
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

async fn reopened(
    host: &Host,
    node: &[u8],
    allowed: &[Capability],
    refuses: &[Capability],
) -> Option<String> {
    if refuses.is_empty() {
        return None;
    }
    let change = halo_contract::Op::ChangeAllowed {
        node: node.to_vec(),
        add: refuses.to_vec(),
        remove: Vec::new(),
    };
    let whole = halo_contract::Op::Allow {
        node: node.to_vec(),
        grants: [allowed, &unheld(allowed, refuses.to_vec())].concat(),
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

view::sentences!();
