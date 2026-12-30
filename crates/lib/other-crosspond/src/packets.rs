//! What went over each link and what became of it: a packet waits until the vote says what the other
//! network answered, or until its link closes.
use abi::carrier::crosspond::LinkId;
use abi::{AccountNumber, Refusal};
use awaits_role::{Ending, Ends as _, Unhindered, WorkEnd};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use crosspond_role::Status;
use crosspond_trait::Delivery;
use program::{Error, ExecCtx, QueryCtx, Reply, code, not_found, unauthorized, wrong_state};

use crate::lines;

/// An op on its way to a program of another network.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Packet {
    /// The role its op is for there, and by which the program in it here waits for the answer.
    pub role: String,
    pub op: Vec<u8>,
    pub from: AccountNumber,
    pub deadline: Option<u64>,
    /// The front of the op by which whoever waits here is told.
    pub told: Option<Vec<u8>>,
    pub status: Status,
}

impl Packet {
    pub(crate) fn new(
        role: String,
        op: Vec<u8>,
        from: AccountNumber,
        deadline: Option<u64>,
        told: Option<Vec<u8>>,
    ) -> Packet {
        Packet {
            role,
            op,
            from,
            deadline,
            told,
            status: Status::Pending,
        }
    }
}

/// A packet's link and its number there.
type At = (LinkId, u64);

pub(crate) fn send(ctx: &ExecCtx, to: LinkId, packet: Packet) -> Result<u64, Error> {
    if packet.from & abi::FOREIGN != 0 {
        return Err(unauthorized(
            "an account of another network sends over no link from here",
        ));
    }
    let mut line = lines::open(ctx, to)?;
    line.packets.push(packet);
    let seq = line.packets.len() as u64;
    lines::put(ctx, to, &line);
    let at: At = (to, seq);
    Unhindered(ctx).ending(Ending::later(&at, None))?;
    Ok(seq)
}

pub(crate) fn status(ctx: &QueryCtx, to: LinkId, seq: u64) -> Result<Option<Status>, Error> {
    let Some(at) = place(seq) else {
        return Ok(None);
    };
    let packets = lines::line(ctx, to)?.packets;
    Ok(packets.into_iter().nth(at).map(|packet| packet.status))
}

/// Where the packet of this number stands among its link's.
fn place(seq: u64) -> Option<usize> {
    usize::try_from(seq.checked_sub(1)?).ok()
}

pub(crate) fn answered(
    ctx: &ExecCtx,
    to: LinkId,
    seq: u64,
    result: Result<Vec<u8>, Refusal>,
) -> Result<(), Error> {
    lines::by_the_vote(ctx)?;
    let mut line = lines::open(ctx, to)?;
    let sent = place(seq).and_then(|at| line.packets.get_mut(at));
    let packet = sent.ok_or_else(|| not_found(format!("no packet {seq} went over link {to}")))?;
    if packet.status != Status::Pending {
        return Err(wrong_state(format!("packet {seq} is answered already")));
    }
    packet.status = Status::Done(result.clone());
    tell(ctx, (to, seq), packet, result)?;
    lines::put(ctx, to, &line);
    Ok(())
}

/// A packet whose link closed before it was answered.
pub(crate) fn ended(ctx: &ExecCtx, at: At, packet: &mut Packet) -> Result<(), Error> {
    if packet.status != Status::Pending {
        return Ok(());
    }
    packet.status = Status::Closed;
    let closed = Refusal::new(code::WRONG_STATE, "the link closed before an answer came");
    tell(ctx, at, packet, Err(closed))
}

fn tell(
    ctx: &ExecCtx,
    at: At,
    packet: &Packet,
    result: Result<Vec<u8>, Refusal>,
) -> Result<(), Error> {
    let (to, seq) = at;
    let over = match &result {
        Ok(_) => WorkEnd::done(format!("packet {seq} is answered")),
        Err(refusal) => WorkEnd::failed(refusal.sentence.clone()),
    };
    Unhindered(ctx).end(&at, over)?;
    let waits = ctx.env().roles.get(&packet.role).cloned();
    if let (Some(told), Some(program)) = (&packet.told, waits) {
        let delivery = Delivery { to, seq, result };
        let op = [told.clone(), abi::encode(&delivery)].concat();
        ctx.emit_raw(program, op, Reply::Wanted);
    }
    Ok(())
}
