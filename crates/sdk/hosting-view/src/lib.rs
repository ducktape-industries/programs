//! The part of an app that runs on a node, as a view shows it: what it asks for there, the nodes it
//! runs on, and running it on a node of the reader's or stopping it (README).

#[macro_use(say)]
extern crate view as _;

use futures::future::{join_all, try_join_all};
use halo_contract::{
    Capability, Contract as Halo, Grants, PlacementId, lacking, over_a_computer, unsaid_of_owners,
};
use program::requires::{self, Stated};
use schedule_view::{Reader, Waits};
use valset_contract::{Contract as Valset, Motion, Op as ValsetOp, Part};
use view::bulk;
use view::methods::{
    BlobSection, BulkStep, Bulked, Call, Interface, SectionAsk, Submit, Submitted,
};
use view::prelude::*;
use vote_view::{RoleVote, Undone, reads};

mod computer;
mod door;
mod seen;
mod standing;
#[cfg(test)]
mod tests;
mod ui;

pub use computer::{
    Able, Answers, AtWork, Computer, Computers, Does, Limits, May, Stands, Whom, answer, computers,
    let_network_place, lets, limit_use, switch_off, switch_on, take, take_out, takes_back,
    turn_away,
};
pub use door::{Door, door};
pub use seen::{Runs, Seen, listed, listed_beside, seen};
pub use standing::Standing;
pub use ui::{Shown, asked, asks_first, barred, called, section};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hosted {
    pub asks: Vec<Capability>,
    pub targets: Vec<String>,
    pub optional: Vec<Capability>,
    /// Whether the vote has yet to say if it works for each computer's owner and all their agents.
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
    /// What its owner has not said yes to, which running the app there asks them.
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
    /// What its code states and the vote has yet to let it have, some of which it works without.
    pub lacks: Vec<halo_contract::Op>,
    /// What the vote has not said of it on the computers people add: it works without that word.
    pub undecided: Option<halo_contract::Op>,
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
        match reader.account {
            Some(account) => {
                let may_ask = (asks.as_slice(), whole.optional.as_slice());
                mine(&host, &reader, account, &program, may_ask).await
            }
            None => Ok(Vec::new()),
        }
    };
    let ((_, slots, next), mine) = futures::try_join!(host.query(slots), mine)?;
    Ok(Some(Hosted {
        asks,
        targets,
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
    (asks, optional): (&[Capability], &[Capability]),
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
    let passes = passes_alone(host, reader).await?;
    let mine = nodes.into_iter().map(|node| async move {
        let hosting = host.query(halo_contract::ask::Hosting {
            key: node.key.clone(),
        });
        let slot = host.query(halo_contract::ask::SlotOf {
            program: program.to_owned(),
            node: node.key.clone(),
        });
        let machine = host.query(halo_contract::ask::Machine {
            key: node.key.clone(),
        });
        let Some(hosting) = hosting.await? else {
            return Ok(None);
        };
        let accepts = machine.await?.unwrap_or_default();
        let may = may(host, &node.key, program).await?;
        let slot = slot.await?;
        let by_vote = passes && takes_a_vote(&hosting, asks, optional);
        let its_owner_places_it = match &slot {
            Some(slot) => slot.by == account,
            None => !by_vote,
        };
        let optional = may_ask(optional, its_owner_places_it);
        let slot = slot.map(|slot| slot.id);
        let rows = match slot {
            Some(_) => computer::does_on(host, &node.key).await?,
            None => Vec::new(),
        };
        let stands = rows.into_iter().find(|row| row.program == program);
        let stands = stands.and_then(|row| row.stands);
        let computer_lacks = asks.iter().filter(|grant| !accepts.contains(grant));
        let computer_lacks: Vec<Capability> = computer_lacks.copied().collect();
        let cannot = match computer_lacks.is_empty() {
            true => Vec::new(),
            false => cannot(host, &node.key, &computer_lacks).await?,
        };
        Ok::<_, Error>(Some(Mine {
            slot,
            answers: stands.map(|stands| Answers::of(&stands, account)),
            by_vote,
            refuses: unsaid(asks, &optional, may.as_deref(), &hosting.allowed),
            computer_lacks,
            cannot,
            key: node.key,
        }))
    });
    Ok(try_join_all(mine).await?.into_iter().flatten().collect())
}

/// Whether a vote may place on that computer a program that needs `needs` and may ask for `optional`: the
/// network runs apps there, and the program would be handed nothing that only what the owner placed
/// themselves has.
pub(crate) fn takes_a_vote(
    hosting: &halo_contract::Hosting,
    needs: &[Capability],
    optional: &[Capability],
) -> bool {
    let is_allowed = |grant: &&Capability| hosting.allowed.contains(grant);
    let mut handed = needs.iter().chain(optional.iter().filter(is_allowed));
    hosting.chain_places && !handed.any(|grant| grant.is_its_owners_alone())
}

/// What the node's owner lets `program` do there. None from a halo that keeps one list for every
/// program, before it kept a yes for each.
async fn may(host: &Host, node: &[u8], program: &str) -> Result<Option<Vec<Capability>>, Error> {
    let mut after = None;
    loop {
        let asked = halo_contract::ask::May {
            node: node.to_vec(),
            after,
            limit: None,
        };
        let Some((_, said, next)) = host.query_where_known(asked).await? else {
            return Ok(None);
        };
        let mut said = said.into_iter();
        if let Some(said) = said.find(|said| said.program == program) {
            return Ok(Some(said.may));
        }
        after = next;
        if after.is_none() {
            return Ok(Some(Vec::new()));
        }
    }
}

/// What an app asks an owner for beside what it needs: what nobody but them gives it has only where they
/// place it, so a yes to that beside the vote's placement would stop the vote.
fn may_ask(optional: &[Capability], its_owner_places_it: bool) -> Vec<Capability> {
    (optional.iter().copied())
        .filter(|grant| its_owner_places_it || !grant.is_its_owners_alone())
        .collect()
}

fn unsaid(
    asks: &[Capability],
    optional: &[Capability],
    may: Option<&[Capability]>,
    allowed: &[Capability],
) -> Vec<Capability> {
    let Some(may) = may else {
        let barred = asks.iter().filter(|grant| !allowed.contains(grant));
        return barred.copied().collect();
    };
    let is_said = |grant: &Capability| match over_a_computer(*grant) {
        true => may.contains(grant),
        false => allowed.contains(grant),
    };
    let mut unsaid = Vec::new();
    for grant in asks.iter().chain(optional) {
        let is_new = !is_said(grant) && !unsaid.contains(grant);
        unsaid.extend(is_new.then_some(*grant));
    }
    unsaid
}

async fn cannot(host: &Host, key: &[u8], lacks: &[Capability]) -> Result<Vec<String>, Error> {
    let told = halo_contract::ask::Lacks { key: key.to_vec() };
    let told = host.query(told).await?.into_iter();
    let whys = told.filter(|(grant, _)| lacks.contains(grant));
    Ok(computer::each_once(whys.map(|(_, why)| why)))
}

/// Whether the reader's votes pass a motion with nobody else's.
async fn passes_alone(host: &Host, reader: &Reader) -> Result<bool, Error> {
    let voices = schedule_view::voices(host, reader).await?.len() as u64;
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
    host.query_where_known(asked).await
}

async fn of_owners(host: &Host, program: &str) -> Result<Option<Option<bool>>, Error> {
    let asked = halo_contract::ask::ForOwners {
        program: program.to_owned(),
    };
    host.query_where_known(asked).await
}

pub fn motion(op: &halo_contract::Op) -> Motion {
    Motion::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(op),
    }
}

fn part(op: &halo_contract::Op) -> Part {
    Part::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(op),
        with: Vec::new(),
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

pub async fn send(host: Host, program: String, press: Press) -> Result<(), Undone> {
    let node = match press {
        Press::Run(node) => node,
        Press::Stop(id) => {
            let stop = halo_contract::Op::Unplace { id };
            return kept(&host.ask::<Submit<Halo>>(stop).await);
        }
    };
    let there = (node.key.as_slice(), program.as_str());
    if node.by_vote {
        return in_one_act(&host, there, &node.refuses, None, vec![place_on(there)]).await;
    }
    let ruled = of_owners(&host, &program).await;
    let ruled = ruled.map_err(|error| design::sentence(&error))?;
    let place = match ruled.flatten() {
        Some(_) => computer::place_for(there, None),
        None => place_on(there),
    };
    in_one_act(&host, there, &node.refuses, Some(place), Vec::new()).await
}

/// Placed so by its owner a program answers them alone, and by the network's vote everyone.
pub(crate) fn place_on((node, program): (&[u8], &str)) -> halo_contract::Op {
    halo_contract::Op::PlaceOn {
        node: node.to_vec(),
        program: program.to_owned(),
        folder: None,
    }
}

/// The owner's yes to what of `unsaid` a program does there, their own placement of it, and the reader's
/// one vote for all that is the network's to say: one act, asked with one card.
pub(crate) async fn in_one_act(
    host: &Host,
    there: (&[u8], &str),
    unsaid: &[Capability],
    place: Option<halo_contract::Op>,
    networks: Vec<halo_contract::Op>,
) -> Result<(), Undone> {
    let vote = updating::motion_of(networks.iter().map(part).collect());
    let vote = vote.map(ValsetOp::Vote);
    let placed = place.iter().map(step::<Halo>);
    let then = placed.chain(vote.iter().map(step::<Valset>)).collect();
    let (node, program) = there;
    let answer = with_yes(host, node, program, unsaid, then).await;
    match vote {
        Some(vote) => stopped(vote_view::submitted(host, vote, answer).await).map_or(Ok(()), Err),
        None => kept(&answer),
    }
}

fn kept(sent: &Result<Submitted, Error>) -> Result<(), Undone> {
    Undone::of(sent).map_or(Ok(()), Err)
}

fn step<P: Interface>(op: &P::Op) -> BulkStep {
    Call::op::<P>(P::NAME, op).into()
}

/// The owner's yes to what `program` does on that node, where that is unsaid, and in one act with it what
/// waits on that yes: the app asks for all of it with one card, and none stands without the others.
pub(crate) async fn with_yes(
    host: &Host,
    node: &[u8],
    program: &str,
    unsaid: &[Capability],
    then: Vec<BulkStep>,
) -> Result<Submitted, Error> {
    let yes = yes(host, node, program, unsaid).await;
    let yes = yes.map(|yes| step::<Halo>(&yes));
    let steps = yes.into_iter().chain(then).collect();
    bulk::send(host, steps).await.map(Bulked::submitted)
}

/// The reader's yes on each computer of theirs that runs `program`, to what a vote would have it do
/// there beside what it does: halo takes that vote once the owner of every such computer said so.
pub async fn yes_where_it_runs(host: &Host, program: &str, mine: &[Mine]) -> Vec<BulkStep> {
    let runs = mine.iter().filter(|node| node.slot.is_some());
    let each = runs.map(|node| yes(host, &node.key, program, &node.refuses));
    let each = join_all(each).await.into_iter().flatten();
    each.map(|yes| step::<Halo>(&yes)).collect()
}

/// The owner's yes to what `program` would do there and has none for yet. A halo from before it kept a
/// yes for each program takes it for every program on that node.
async fn yes(
    host: &Host,
    node: &[u8],
    program: &str,
    unsaid: &[Capability],
) -> Option<halo_contract::Op> {
    if unsaid.is_empty() {
        return None;
    }
    let yes = computer::letting(node, program, unsaid, &[]);
    let for_every_program = halo_contract::Op::ChangeAllowed {
        node: node.to_vec(),
        add: unsaid.to_vec(),
        remove: Vec::new(),
    };
    Some(change_or_whole(host, yes, for_every_program).await)
}

pub fn stopped(voted: Result<RoleVote, Undone>) -> Option<Undone> {
    match voted {
        Ok(RoleVote::Applied) => None,
        Ok(waiting) => Some(waiting.into()),
        Err(undone) => Some(undone),
    }
}

view::sentences!();
