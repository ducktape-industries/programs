//! How what crosspond was asked ends, and a packet whose op goes on after its answer: this network
//! says so to the sender's crosspond, then answers the packet, and brings the end in a packet of its
//! own. Only a program whose code says when its ops end is called; any other's packet is a message.
use ::program::{Ctx, Error, ExecCtx, QueryCtx, not_found, unexpected_reply};
use abi::Refusal;
use abi::open::Open;
use awaits_contract::{
    AwaitedCall, CallBrought, CallCame, Ending, Ends as _, Ticket, Unhindered, WorkEnd,
};
use borsh::BorshSerialize;

use super::{Sending, commit, link, peer_of, settle_after};
use crate::state::{CALLED, ENDED_FIRST, GOES_ON, STATUSES, UNANSWERED, Unanswered};
use crate::{AccountNumber, LinkId, NetworkId, Op, Packet, Status, Word};

#[derive(BorshSerialize)]
pub(super) enum Work {
    /// A packet sent over a link, by its number there.
    Packet(LinkId, u64),
    /// A blob asked of a link's network.
    Request(u64),
    /// The link an introduction is to make.
    Connection(NetworkId),
}

pub(super) fn starts(ctx: &ExecCtx, work: &Work) -> Result<(), Error> {
    let by = Unhindered(ctx);
    if by.called_as().is_none() {
        return by.ending(Ending::Now);
    }
    CALLED.insert(ctx, &abi::encode(work));
    by.ending(Ending::later(work, None))
}

pub(super) fn ends(ctx: &ExecCtx, work: &Work, outcome: WorkEnd) -> Result<(), Error> {
    let named = abi::encode(work);
    if !CALLED.has(ctx, &named) {
        return Ok(());
    }
    CALLED.remove(ctx, &named);
    Unhindered(ctx).end(work, outcome)
}

pub(super) fn come_later(ctx: &QueryCtx, port: &str) -> bool {
    let answers_by_message = crate::is_protocol_role(port);
    let told = crate::queries::section_of_role(ctx, port, ::program::ends::SECTION);
    !answers_by_message && matches!(told, Ok(Some(_)))
}

/// A packet run in its port's program, by the link it came over, its number there and its digest.
#[derive(Clone, Copy)]
pub(crate) struct Ran {
    pub(crate) link: LinkId,
    pub(crate) seq: u64,
    pub(crate) packet: [u8; 32],
}

pub(crate) async fn run(
    ctx: &Ctx,
    ran: Ran,
    account: AccountNumber,
    port: String,
    op: Vec<u8>,
) -> Result<(), Error> {
    let env = ctx.env();
    ctx.sent_by(&env.program)?;
    let program = env.role(&port)?.clone();
    let mut call = ctx.call_raw_as(account, program.clone(), op);
    let ticket = call.ticket()?;
    let Ran { link, seq, packet } = ran;
    let brought = CallBrought::to_op(|brought| Op::Ended {
        link,
        seq,
        packet,
        brought,
    });
    Unhindered(ctx).hold(AwaitedCall { program, ticket }, brought)?;
    let answer = call.await.map_err(::program::kernel::refusal_from);
    answered(ctx, ran, ticket, answer).await
}

pub(crate) async fn ended(ctx: &Ctx, ran: Ran, brought: CallBrought) -> Result<(), Error> {
    ctx.sent_by(ctx.env().role(abi::role::AWAITS)?)?;
    let outcome = match brought.came {
        CallCame::Answer(answer) => return answered(ctx, ran, brought.call.ticket, answer).await,
        CallCame::End(outcome) => outcome,
    };
    if link(ctx, ran.link)?.closed {
        return Ok(());
    }
    let network = network(ctx)?;
    let ours = |path: String| ducklink::on_chain(&network, &path).unwrap_or(path);
    let outcome = WorkEnd {
        link: outcome.link.map(ours),
        data: None,
        ..outcome
    };
    let word = Word::Ended {
        seq: ran.seq,
        outcome: Open::of(&outcome),
    };
    say(ctx, ran.link, &word).await.map(drop)
}

async fn answered(
    ctx: &Ctx,
    ran: Ran,
    ticket: Ticket,
    answer: Result<Vec<u8>, Refusal>,
) -> Result<(), Error> {
    let row = link(ctx, ran.link)?;
    if row.closed {
        return Ok(());
    }
    let goes_on = answer.is_ok() && Unhindered(ctx).ends_later(ticket)?.is_some();
    match answer {
        Ok(answer) if goes_on => {
            let told = say(ctx, ran.link, &Word::GoesOn { seq: ran.seq }).await?;
            let unanswered = Unanswered {
                seq: ran.seq,
                packet: ran.packet,
                answer,
            };
            UNANSWERED.put(ctx, &(ran.link, told), &unanswered);
            Ok(())
        }
        answer => {
            let peer = peer_of(ran.link, &row)?;
            settle_after(ctx, &(ran.link, ran.seq), peer, ran.packet, answer)
        }
    }
}

async fn say(ctx: &Ctx, to: LinkId, word: &Word) -> Result<u64, Error> {
    let crosspond = abi::role::CROSSPOND;
    let itself_there = Sending {
        to,
        port: crosspond.to_owned(),
        op: abi::encode(word),
        deadline: None,
        told: None,
        about: Vec::new(),
    };
    let account = own_account(ctx)?;
    commit(ctx, itself_there, account, Some(crosspond.to_owned())).await
}

pub(super) fn heard(ctx: &ExecCtx, id: LinkId, packet: &Packet) -> Result<(), Error> {
    let said_by_itself = packet.via.as_deref() == Some(abi::role::CROSSPOND);
    if !said_by_itself {
        return Ok(());
    }
    match abi::decode::<Word>(&packet.op) {
        Ok(Word::GoesOn { seq }) => {
            let waited_for = CALLED.has(ctx, &abi::encode(&Work::Packet(id, seq)));
            if waited_for {
                GOES_ON.insert(ctx, &(id, seq));
            }
            Ok(())
        }
        Ok(Word::Ended { seq, outcome }) => {
            let key = (id, seq);
            let name = link(ctx, id)?.name;
            let outcome = match outcome.read() {
                Some(over) => WorkEnd {
                    said: in_its_words(&name, "says", &over.said),
                    ..over
                },
                None => WorkEnd::failed(format!(
                    "{name} said how it ended in words this network cannot read"
                )),
            };
            match STATUSES.get(ctx, &key)? {
                Some(Status::Pending) => ENDED_FIRST.put(ctx, &key, &outcome),
                _ => packet_ends(ctx, key, outcome)?,
            }
            Ok(())
        }
        Err(_) => Ok(()),
    }
}

pub(super) fn over(
    ctx: &ExecCtx,
    to: LinkId,
    packet: &Packet,
    status: &Status,
) -> Result<(), Error> {
    let key = (to, packet.seq);
    let row = link(ctx, to)?;
    let came_to = match status {
        Status::Pending => return Ok(()),
        Status::Done(Ok(_)) => {
            let did = format!("the {} program of {} did it", packet.port, row.name);
            WorkEnd::done(did)
        }
        Status::Done(Err(refusal)) => WorkEnd::failed(refused_there(&row.name, refusal)),
        Status::Refused { reason } => WorkEnd::failed(reason.clone()),
        Status::Closed => closed_first(&row.name),
    };
    let answered = matches!(status, Status::Done(Ok(_)));
    let outcome = match ENDED_FIRST.get(ctx, &key)? {
        Some(ended) => Some(ended),
        None if answered && GOES_ON.has(ctx, &key) => None,
        None => Some(came_to),
    };
    if let Some(waiting) = UNANSWERED.get(ctx, &key)? {
        UNANSWERED.remove(ctx, &key);
        if !row.closed {
            let ran = (to, waiting.seq);
            let peer = peer_of(to, &row)?;
            settle_after(ctx, &ran, peer, waiting.packet, Ok(waiting.answer))?;
        }
    }
    match outcome {
        Some(outcome) => packet_ends(ctx, key, outcome),
        None => Ok(()),
    }
}

/// The same number is another account on this network, and whoever reads these words would turn to that one.
fn in_its_words(name: &str, does: &str, words: &str) -> String {
    format!("{name} {does} (an account's number here is {name}'s, not this network's): {words}")
}

/// By the program there or by the crosspond before it: the ack does not say which.
pub(crate) fn refused_there(name: &str, refusal: &Refusal) -> String {
    in_its_words(name, "refused it", &refusal.sentence)
}

/// A sent packet's work is over: whoever sent it hears how, with the answer its op gave there.
fn packet_ends(ctx: &ExecCtx, key: (LinkId, u64), outcome: WorkEnd) -> Result<(), Error> {
    GOES_ON.remove(ctx, &key);
    ENDED_FIRST.remove(ctx, &key);
    let outcome = match STATUSES.get(ctx, &key)? {
        Some(Status::Done(Ok(answer))) => outcome.with(answer),
        _ => outcome,
    };
    ends(ctx, &Work::Packet(key.0, key.1), outcome)
}

fn closed_first(name: &str) -> WorkEnd {
    WorkEnd::failed(format!("the link to {name} closed before its end came"))
}

pub(super) fn closed(ctx: &ExecCtx, id: LinkId, name: &str, page: u64) -> Result<usize, Error> {
    let going = GOES_ON.scan(ctx, GOES_ON.prefix_of(&id).limit(page))?;
    for key in &going {
        packet_ends(ctx, *key, closed_first(name))?;
    }
    Ok(going.len())
}

fn network(ctx: &QueryCtx) -> Result<String, Error> {
    let name = String::from_utf8_lossy(&ctx.env().chain_id).into_owned();
    let home = crate::queries::home(ctx)?;
    ducklink::ChainId::of(&name, &home)
        .map(|chain| chain.authority())
        .ok_or_else(|| {
            ::program::wrong_state(format!("the network's name {name:?} is no chain label"))
        })
}

pub(super) fn own_account(ctx: &QueryCtx) -> Result<AccountNumber, Error> {
    use identity_contract::{Query, Reply};
    let env = ctx.env();
    let identity = env.role(abi::role::IDENTITY)?.clone();
    let asked = Query::OfProgram {
        program: env.program.clone(),
    };
    match ctx.query::<Query, Reply>(&identity, &asked)? {
        Reply::Number(Some(account)) => Ok(account),
        Reply::Number(None) => Err(not_found("crosspond holds no account of its own")),
        other => Err(unexpected_reply(&identity, "OfProgram", &other)),
    }
}
