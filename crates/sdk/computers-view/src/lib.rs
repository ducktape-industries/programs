//! What a page says of a program on computers: what the network lets it do there beside what its code
//! states, the vote on the rest, and the owner's yes which that vote waits for (README).

#[macro_use(say)]
extern crate view as _;

use abi::open::Open;
use futures::future::try_join_all;
use halo_role::given::{beyond, is_nothing, with_all_that_opens};
use halo_role::{
    Callers, Capability, Computer, Given, Grants, Op, Permitted, Placing, Which, act, allows, ask,
    lacking, named_by_place,
};
use program::requires::{self, Stated, StatedHalo};
use validators_role::{Motion, Waiting};
use view::bulk;
use view::host::Ended;
use view::methods::{BlobSection, BulkStep, Bulked, SectionAsk};
use view::prelude::*;
use vote_view::{RoleVote, Undone, Waits, reads};

mod door;
#[cfg(test)]
mod tests;
mod ui;

pub use door::{Door, door};
pub use ui::{asked, called, if_allowed, unnamed, writes_to};

/// What a program may do on computers as far as the network goes, and what its code states beside that.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// None for a program the network lets run on no computer.
    pub stands: Option<Permitted>,
    /// The vote that lets it do what its code states and it may not yet, some of which it works without.
    pub lacks: Option<Op>,
}

/// How a vote stands: how many are in, and whether all of the reader's are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    pub cast: u64,
    pub mine_are_in: bool,
}

impl Row {
    fn of(program: &str, stands: Option<Permitted>, needs: Option<StatedHalo>) -> Row {
        let lacks = needs.and_then(|needs| lacking(program, needs, stands.clone()));
        Row { stands, lacks }
    }

    pub fn holds(&self, power: Capability) -> bool {
        let mut stands = self.stands.iter();
        stands.any(|stands| holds(stands, power))
    }

    /// Whether its code does not do its work before that vote.
    pub fn lacks_a_need(&self) -> bool {
        match (&self.stands, &self.lacks) {
            (None, Some(_)) => true,
            (Some(_), Some(Op::Permit { add, .. })) => *add != Grants::default(),
            _ => false,
        }
    }

    /// Whether that vote stays out of the one that brings its code (`halo_role::waits_for_owners`).
    pub fn waits_for_owners(&self) -> bool {
        halo_role::waits_for_owners(self.stands.as_ref(), self.lacks.as_ref())
    }

    /// That vote as a page may ask for it: none where it would let the program do what this build has no
    /// word for.
    pub fn vote(&self) -> Option<&Op> {
        self.lacks.as_ref().filter(|op| allows(op).is_some())
    }

    /// What the network lets it do once that vote passed.
    pub fn completed(&self) -> Permitted {
        let mut whole = self.stands.clone().unwrap_or_default();
        if let Some(Op::Permit { add, optional, .. }) = &self.lacks {
            whole.grants.grants.extend(&add.grants);
            whole.grants.targets.extend(add.targets.iter().cloned());
            whole.optional.extend(optional);
        }
        whole
    }

    pub fn standing(&self, voices: &[Vec<u8>], motions: &[Waiting]) -> Standing {
        let asked = self.lacks.as_ref().map(|op| Open::from(motion(op)));
        let mut open = motions.iter();
        let open = open.find(|waiting| asked.as_ref() == Some(&waiting.motion));
        let voters = open.map_or(&[][..], |waiting| waiting.voters.as_slice());
        let all_mine = voices.iter().all(|voice| voters.contains(voice));
        Standing {
            cast: voters.len() as u64,
            mine_are_in: !voices.is_empty() && all_mine,
        }
    }
}

/// Whether what the network lets a program do on computers has `power` in it.
pub fn holds(stands: &Permitted, power: Capability) -> bool {
    let mut held = stands.grants.grants.iter().chain(&stands.optional);
    held.any(|held| *held == power)
}

/// The path of the page on which Nodes shows where `program` runs, under whichever program fills the halo role.
pub fn runs_at(program: &str) -> Vec<&str> {
    std::iter::once("run").chain(program.split('/')).collect()
}

/// What the code under `code`, a blob id as `blob.section` takes one, states of itself.
pub async fn statement(host: &Host, code: &str) -> Result<Option<Stated>, Error> {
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

pub async fn row(host: &Host, program: &str, code: &str) -> Result<Row, Error> {
    let stated = statement(host, code).await?;
    beside(host, program, stated.and_then(|stated| stated.halo)).await
}

/// The row of a program of whose code the vote has yet to say something.
pub async fn unvoted(host: &Host, program: &str, code: &str) -> Result<Option<Row>, Error> {
    let stated = statement(host, code).await?;
    let Some(needs) = stated.and_then(|stated| stated.halo) else {
        return Ok(None);
    };
    let row = beside(host, program, Some(needs)).await?;
    Ok(row.lacks.is_some().then_some(row))
}

/// The row of a program whose code states `needs`. It lacks nothing on a network whose computers' program
/// leaves such a vote out: nobody could cast it.
pub async fn beside(host: &Host, program: &str, needs: Option<StatedHalo>) -> Result<Row, Error> {
    let asked = ask::Permits {
        programs: vec![program.to_owned()],
        node: None,
    };
    let stands = host.query(asked).await?;
    let stands = stands
        .into_iter()
        .flatten()
        .find_map(|stands| stands.read());
    let mut row = Row::of(program, stands, needs);
    if let Some(vote) = &row.lacks {
        let judge = host.seat(abi::role::HALO).await?;
        let is_known = reads(host, &judge, abi::encode(vote)).await;
        row.lacks = row.lacks.filter(|_| is_known);
    }
    Ok(row)
}

pub fn motion(op: &Op) -> Motion {
    Motion::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(op),
    }
}

/// The reader's vote for `op`, joined where it waits among the motions the reader was shown, in one act with
/// their `yes` to it on their own computers ([`yes_where_it_runs`]).
pub async fn vote(
    host: &Host,
    op: &Op,
    yes: Vec<BulkStep>,
    waits: &Waits,
) -> Result<RoleVote, Undone> {
    let vote = waits.vote(motion(op));
    let sent = match host.step(vote.clone()).await {
        Ok(step) => {
            let steps = yes.into_iter().chain([step]).collect();
            bulk::send(host, steps).await.map(Bulked::submitted)
        }
        Err(refusal) => Err(refusal),
    };
    vote_view::submitted(host, vote, sent).await
}

/// The reader's yes, on each computer of theirs that `permit`'s program was put on, to what that vote
/// would let it do there beside what it does. It goes in one act with the vote, which the network takes
/// only once the owner of every such computer said so.
pub async fn yes_where_it_runs(
    host: &Host,
    reader: Option<u64>,
    permit: &Op,
) -> Result<Vec<BulkStep>, Error> {
    let (
        Some(owner),
        Op::Permit {
            program,
            add,
            optional,
        },
    ) = (reader, permit)
    else {
        return Ok(Vec::new());
    };
    let adds = Given {
        powers: [&add.grants[..], optional].concat(),
        targets: add.targets.clone(),
        ..Given::default()
    };
    let there = computers(host, owner).await?;
    let each = there
        .iter()
        .map(|computer| yes(host, program, computer, &adds));
    Ok(try_join_all(each).await?.into_iter().flatten().collect())
}

/// Its owner's yes to `adds` on `computer`, where `program` runs and does not do all of that yet.
async fn yes(
    host: &Host,
    program: &str,
    computer: &Computer,
    adds: &Given,
) -> Result<Option<BulkStep>, Error> {
    let asked = ask::Permits {
        programs: vec![program.to_owned()],
        node: Some(computer.key.clone()),
    };
    let there = host.query(asked).await?;
    let there = there.into_iter().flatten().find_map(|there| there.read());
    let there = there.filter(|there| there.placed);
    let place = there.and_then(|there| asking(&there, computer, program, adds.clone()));
    match place {
        Some(place) => step(host, place).await.map(Some),
        None => Ok(None),
    }
}

/// What `computer`'s owner is asked for so that `program`, which stands there as `there` says or is put there,
/// does `wants` too, and answers nobody more; none where it does all that.
pub fn asking(
    there: &Permitted,
    computer: &Computer,
    program: &str,
    wants: Given,
) -> Option<Placing> {
    let wants = match computer.holds_each_to_its_own() {
        true => wants,
        false => with_all_that_opens(wants),
    };
    let has = there.gives().unwrap_or_else(|| said_by_name(there, &wants));
    let does_all = there.placed && is_nothing(&beyond(&has, &wants));
    let (node, nobody_new) = (computer.key.clone(), Callers::Named(Vec::new()));
    (!does_all).then(|| there.placing(node, program.to_owned(), &wants, nobody_new))
}

/// What `there` has of `wants` where halo is from before an owner gave a program each part: its powers by
/// their names, and whatever has none there, which nobody could be asked for.
fn said_by_name(there: &Permitted, wants: &Given) -> Given {
    let unasked = wants.powers.iter().copied();
    let unasked = unasked.filter(|power| !named_by_place(*power));
    Given {
        powers: there.does.iter().copied().chain(unasked).collect(),
        ..wants.clone()
    }
}

/// A placement as the op it goes as. A page sends that one and not halo's `Op`, whose every op its code would
/// then ask for.
enum Sent {
    Whole(act::PlaceWithin),
    ByName(act::Place),
}

impl From<Placing> for Sent {
    fn from(placing: Placing) -> Sent {
        let Placing {
            node,
            program,
            gives,
            callers,
            is_whole,
        } = placing;
        match is_whole {
            true => Sent::Whole(act::PlaceWithin {
                node,
                program,
                gives: Open::of(&gives),
                callers,
            }),
            false => Sent::ByName(act::Place {
                node,
                program,
                does: gives.powers,
                callers,
            }),
        }
    }
}

async fn step(host: &Host, placing: Placing) -> Result<BulkStep, Error> {
    match placing.into() {
        Sent::Whole(place) => host.step(place).await,
        Sent::ByName(place) => host.step(place).await,
    }
}

/// Has the owner asked for `placing`, and says how that ended.
pub async fn places(host: &Host, placing: Placing) -> Ended {
    match placing.into() {
        Sent::Whole(place) => host.act(place).await,
        Sent::ByName(place) => host.act(place).await,
    }
}

/// The keys of the computers `owner` has here.
pub async fn owned(host: &Host, owner: u64) -> Result<Vec<Vec<u8>>, Error> {
    let computers = computers(host, owner).await?;
    Ok(computers.into_iter().map(|computer| computer.key).collect())
}

pub async fn computers(host: &Host, owner: u64) -> Result<Vec<Computer>, Error> {
    let (mut computers, mut after) = (Vec::new(), None);
    loop {
        let asked = ask::Computers {
            which: Which::Of(owner),
            after,
            limit: None,
        };
        let (page, next) = host.query(asked).await?;
        computers.extend(page.iter().filter_map(|computer| computer.read()));
        after = next;
        if after.is_none() {
            return Ok(computers);
        }
    }
}

view::sentences!();
