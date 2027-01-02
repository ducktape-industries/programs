//! What the network has to agree to beside what a computer's owner does there, sent in the same act (README).
use halo_contract::{Contract as Halo, Op};
use schedule_view::Reader;
use validators_role::{Motion, Op as ValsetOp, Part};
use view::bulk;
use view::methods::{BulkStep, Bulked, Call, Interface as _};
use view::prelude::*;
use vote_view::Undone;

/// How the reader has the network agree to something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Says {
    /// Their votes pass it with nobody else's.
    Votes,
    /// Whoever votes here is asked.
    Asks,
    /// Nobody can be: each validator votes with its node's own key.
    #[default]
    Nobody,
}

impl Says {
    pub(crate) async fn read(host: &Host, reader: &Reader) -> Result<Says, Error> {
        if passes_alone(host, reader).await? {
            return Ok(Says::Votes);
        }
        Ok(match vote_view::open::asks_somebody(host).await? {
            true => Says::Asks,
            false => Says::Nobody,
        })
    }

    /// What goes along with an owner's act: the `work` their computer is to be sent, and `powers`, the vote that
    /// lets a program ask for what they let it do. That one waits for Software to ask for it with the rest of an
    /// update, unless it passes here.
    pub(crate) fn of(self, powers: Option<Op>, work: Vec<Op>) -> Option<ValsetOp> {
        let motion = |ops: Vec<Op>| updating::motion_of(ops.iter().map(part).collect());
        match self {
            Says::Votes => motion(powers.into_iter().chain(work).collect()).map(ValsetOp::Vote),
            Says::Asks => motion(work).map(|motion| ValsetOp::Propose {
                motion,
                note: say!(this_computer_answers_everyone).to_owned(),
                from: None,
            }),
            Says::Nobody => None,
        }
    }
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

pub(crate) fn motion(op: &Op) -> Motion {
    Motion::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(op),
    }
}

fn part(op: &Op) -> Part {
    Part::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(op),
        with: Vec::new(),
    }
}

/// The network sends that computer the work of `programs` that names none.
pub(crate) fn send_work(node: &[u8], programs: &[String]) -> Vec<Op> {
    let each = programs.iter().map(|program| Op::SendWork {
        node: node.to_vec(),
        program: program.clone(),
        sends: true,
    });
    each.collect()
}

/// What an owner does with their computer and what the network is to say of it: one act, asked with one card, of
/// which none stands without the others.
pub(crate) async fn in_one_act(
    host: &Host,
    its_owners: Vec<Op>,
    vote: Option<ValsetOp>,
) -> Result<(), Undone> {
    let mut steps: Vec<BulkStep> = its_owners.iter().map(step).collect();
    if let Some(vote) = &vote {
        match host.step(vote.clone()).await {
            Ok(vote) => steps.push(vote),
            Err(refused) => return super::kept(&Err(refused)),
        }
    }
    if steps.is_empty() {
        return Ok(());
    }
    let answer = bulk::send(host, steps).await.map(Bulked::submitted);
    match vote {
        Some(vote @ ValsetOp::Vote(_)) => {
            let voted = vote_view::submitted(host, vote, answer).await;
            super::stopped(voted).map_or(Ok(()), Err)
        }
        _ => super::kept(&answer),
    }
}

fn step(op: &Op) -> BulkStep {
    Call::op::<Halo>(Halo::NAME, op).into()
}
