//! What programs ask halo for in the same words: a lane of their own listed, whose a computer is, where a
//! program runs and whose calls it takes there, and which commands it may start. What begins with `placed`
//! is asked from code on a computer.
use ::program::{
    Ctx, Error, ExecCtx, QueryCtx, Reply as Wanted, decoded, unexpected_reply, wrong_state,
};
use abi::AccountNumber;
use abi::role::halo::{QUERY, QueryAsk, SUBMIT};
use borsh::BorshSerialize;

use crate::{ApprovedCommand, Call, Class, Computer, Op, Query, Reply, Which, Working};

pub fn open_lane(ctx: &ExecCtx, name: &str, cap: Class) -> Result<(), Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let name = name.to_owned();
    match ctx.query(halo.clone(), &Query::Lane { name: name.clone() })? {
        Reply::Lane(Some(_)) => {}
        Reply::Lane(None) => {
            ctx.emit(halo, &Op::Open { name, cap }, Wanted::None);
        }
        other => return Err(unexpected_reply(&halo, "Lane", &other)),
    }
    Ok(())
}

pub async fn placed_opens(
    ctx: &Ctx,
    lanes: &[impl AsRef<str>],
    open: &impl BorshSerialize,
) -> Result<(), Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    for lane in lanes {
        let name = lane.as_ref().to_owned();
        match placed_asks(ctx, &halo, &Query::Lane { name }).await? {
            Reply::Lane(Some(_)) => {}
            Reply::Lane(None) => {
                let sent = (ctx.env().program.clone(), abi::encode(open));
                return ctx.call_raw(SUBMIT, abi::encode(&sent)).await.map(drop);
            }
            other => return Err(unexpected_reply(&halo, "Lane", &other)),
        }
    }
    Ok(())
}

async fn placed_asks(ctx: &Ctx, halo: &str, query: &Query) -> Result<Reply, Error> {
    let asked = QueryAsk {
        program: halo.to_owned(),
        query: abi::encode(query),
    };
    let answer = ctx.call_raw(QUERY, abi::encode(&asked)).await?;
    decoded(halo, "Reply", &answer)
}

fn one_computer(key: &[u8]) -> Query {
    Query::Computers {
        which: Which::Keys(vec![key.to_vec()]),
        after: None,
        limit: None,
    }
}

fn computer_told(halo: &str, answer: Reply) -> Result<Option<Computer>, Error> {
    let listed = match answer {
        Reply::Computers { computers, .. } => computers.into_iter().next(),
        other => return Err(unexpected_reply(halo, "Computers", &other)),
    };
    let Some(computer) = listed else {
        return Ok(None);
    };
    let read = computer.read();
    let read =
        read.ok_or_else(|| wrong_state(format!("{halo} answered a computer unread here")))?;
    Ok(Some(read))
}

/// The computer listed under `key`, or none.
pub fn listed(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Computer>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let answer = ctx.query(&halo, &one_computer(key))?;
    computer_told(&halo, answer)
}

pub async fn placed_listed(ctx: &Ctx, key: &[u8]) -> Result<Option<Computer>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let answer = placed_asks(ctx, &halo, &one_computer(key)).await?;
    computer_told(&halo, answer)
}

/// The slot of `program` on one computer, where it takes the call that `taking` is.
pub fn slot_asked(program: &str, node: &[u8], taking: Option<Call>) -> Query {
    Query::Slots {
        program: program.to_owned(),
        node: Some(node.to_vec()),
        taking,
        after: None,
        limit: None,
    }
}

type Slots = (Vec<Working>, Option<Vec<u8>>);

fn slots_told(halo: &str, answer: Reply) -> Result<Slots, Error> {
    let (slots, next) = match answer {
        Reply::Slots { slots, next } => (slots, next),
        other => return Err(unexpected_reply(halo, "Slots", &other)),
    };
    let unread = || wrong_state(format!("{halo} answered a slot unread here"));
    let read = slots.iter().map(|slot| slot.read().ok_or_else(unread));
    Ok((read.collect::<Result<_, _>>()?, next))
}

/// The one slot an answer to [`slot_asked`] tells of, or none.
pub fn slot_told(halo: &str, answer: Reply) -> Result<Option<Working>, Error> {
    Ok(slots_told(halo, answer)?.0.into_iter().next())
}

/// Where `program` runs on `node` and whose calls it takes there, or none where it runs nothing now.
pub fn slot_of(ctx: &QueryCtx, program: &str, node: &[u8]) -> Result<Option<Working>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let answer = ctx.query(&halo, &slot_asked(program, node, None))?;
    slot_told(&halo, answer)
}

pub async fn placed_slot_of(
    ctx: &Ctx,
    program: &str,
    node: &[u8],
) -> Result<Option<Working>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let answer = placed_asks(ctx, &halo, &slot_asked(program, node, None)).await?;
    slot_told(&halo, answer)
}

/// The slots of `program` on the computers after one, in key order, and where the next page starts.
pub fn slots_of(
    ctx: &QueryCtx,
    program: &str,
    after: Option<Vec<u8>>,
    limit: u32,
) -> Result<Slots, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let asked = Query::Slots {
        program: program.to_owned(),
        node: None,
        taking: None,
        after,
        limit: Some(limit),
    };
    let answer = ctx.query(&halo, &asked)?;
    slots_told(&halo, answer)
}

/// What the network lets `program` do on computers, and how it stands on `node`.
pub fn standing_asked(program: &str, node: &[u8]) -> Query {
    Query::Permits {
        programs: vec![program.to_owned()],
        node: Some(node.to_vec()),
    }
}

/// Whether `program` was put on `node`, also while that computer can't run it, which no slot tells.
pub fn is_put_on(ctx: &QueryCtx, program: &str, node: &[u8]) -> Result<bool, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let permits = match ctx.query(&halo, &standing_asked(program, node))? {
        Reply::Permits(permits) => permits,
        other => return Err(unexpected_reply(&halo, "Permits", &other)),
    };
    let read = permits.into_iter().flatten().filter_map(|one| one.read());
    Ok(read.map(|one| one.placed).next().unwrap_or(false))
}

/// Whether the slot of `program` on `node` takes such a call, which its terms alone do not say.
pub fn takes(ctx: &QueryCtx, program: &str, node: &[u8], call: Call) -> Result<bool, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let answer = ctx.query(&halo, &slot_asked(program, node, Some(call)))?;
    Ok(slot_told(&halo, answer)?.is_some())
}

pub async fn placed_takes(
    ctx: &Ctx,
    program: &str,
    node: &[u8],
    call: Call,
) -> Result<bool, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let answer = placed_asks(ctx, &halo, &slot_asked(program, node, Some(call))).await?;
    Ok(slot_told(&halo, answer)?.is_some())
}

/// The commands approved for `program` on `node` whose names come after one, which no name is before "".
pub fn commands_asked(program: &str, node: &[u8], after: &str) -> Query {
    Query::Commands {
        node: node.to_vec(),
        after: Some((program.to_owned(), after.to_owned())),
        limit: None,
    }
}

/// Those of `program` in an answer to [`commands_asked`], and the name to ask on from.
fn commands_told(
    halo: &str,
    program: &str,
    answer: Reply,
) -> Result<(Vec<ApprovedCommand>, Option<String>), Error> {
    let (commands, next) = match answer {
        Reply::Commands { commands, next, .. } => (commands, next),
        other => return Err(unexpected_reply(halo, "Commands", &other)),
    };
    let read = commands.iter().filter_map(|command| command.read());
    let its = read.take_while(|command| command.program == program);
    let next = next.filter(|(of, _)| of == program);
    Ok((its.collect(), next.map(|(_, name)| name)))
}

/// Every command a person approved for `program` on `node`.
pub fn commands_of(
    ctx: &QueryCtx,
    program: &str,
    node: &[u8],
) -> Result<Vec<ApprovedCommand>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let mut commands = Vec::new();
    let mut after = Some(String::new());
    while let Some(name) = after {
        let answer = ctx.query(&halo, &commands_asked(program, node, &name))?;
        let (page, next) = commands_told(&halo, program, answer)?;
        commands.extend(page);
        after = next;
    }
    Ok(commands)
}

pub async fn placed_commands_of(
    ctx: &Ctx,
    program: &str,
    node: &[u8],
) -> Result<Vec<ApprovedCommand>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let mut commands = Vec::new();
    let mut after = Some(String::new());
    while let Some(name) = after {
        let answer = placed_asks(ctx, &halo, &commands_asked(program, node, &name)).await?;
        let (page, next) = commands_told(&halo, program, answer)?;
        commands.extend(page);
        after = next;
    }
    Ok(commands)
}

/// The account that claimed `node`, or none where no one did or the node is not listed.
pub fn claimed_owner(ctx: &QueryCtx, node: &[u8]) -> Result<Option<AccountNumber>, Error> {
    Ok(listed(ctx, node)?.and_then(|listed| listed.owner))
}

/// The one key to keep and show what a computer did by, so that whoever counts by computer counts by the
/// same: the one it is a member of the network with. Working code runs and signs under the key of its
/// halo, and a computer that keeps the chain is a member with that of the `node` beside it.
pub fn computer(halo: &[u8], node: Option<Vec<u8>>) -> Vec<u8> {
    node.unwrap_or_else(|| halo.to_vec())
}

/// As [`ExecCtx::signed_by_an_account`], for a program whose placed code signs its ops with the
/// node's own key: a node an account claimed passes too. A claim gives a node's key an account,
/// but one claimed before claims did may hold none yet.
pub fn signed_by_an_account_or_node(ctx: &ExecCtx) -> Result<(), Error> {
    let Err(refused) = ctx.signed_by_an_account() else {
        return Ok(());
    };
    match claimed_owner(ctx, &ctx.env().signer()?) {
        Ok(Some(_)) => Ok(()),
        _ => Err(refused),
    }
}
