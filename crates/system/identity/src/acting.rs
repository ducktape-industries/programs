//! Doing something as a person who let somebody (`ActAs`), on one of two grounds: they entrusted whoever
//! sends it with that op (`entrusted`), or approvals has done what they agreed to ahead (`agreed`). Each
//! op is written down as it is done, so the program it reaches learns who had it done. Where neither
//! ground stands nothing of it runs.
use std::future::poll_fn;
use std::pin::Pin;
use std::task::Poll;

use ::program::{Call, Ctx, Error, ExecCtx, ProgramId, wrong_state};
use awaits_role::{AwaitedCall, BringTo, Ending, Ends as _};

use crate::agreed::{agreed, agreed_with};
use crate::entrusted::{CARRIED, entrusted_with, may, write_down};
use crate::refusals::{called, sent_by};
use crate::{AccountNumber, Acted, Doing, Leave, NamedOp, Op, WholeOp};

/// An op by its name, and its bytes.
pub(crate) type Named = (NamedOp, Vec<u8>);

type Sent = (ProgramId, Call);

/// Whoever asks it is `by`, or the sender where that is nobody.
pub(crate) async fn act_as(
    ctx: &Ctx,
    person: AccountNumber,
    by: Option<AccountNumber>,
    what: Doing,
) -> Result<Acted, Error> {
    crate::guards::by_one(ctx)?;
    ctx.ending(Ending::Now)?;
    let sender = crate::rules::acting(ctx)?;
    let by = by.unwrap_or(sender);
    let ops = match what {
        Doing::Ops(ops) => ops,
        Doing::Own(op) => {
            return match do_its_own(ctx, person, by, op.clone())? {
                Some(on) => Ok(Acted {
                    on,
                    answers: Vec::new(),
                }),
                None => Err(sent_by(
                    ctx,
                    person,
                    format!(
                        "{} neither entrusted {} with {op} nor agreed ahead to what it asks",
                        called(ctx, person)?,
                        called(ctx, by)?
                    ),
                )),
            };
        }
    };
    let (on, named) = match by == sender {
        true => (Leave::Entrusted, entrusted_with(ctx, person, by, ops)?),
        false => (Leave::Agreed, agreed_with(ctx, person, by, ops)?),
    };
    let mut sent = Vec::new();
    for (named, op) in named {
        sent.push(send_as(ctx, person, by, named, op)?);
    }
    let answers = match sent.len() > 1 {
        true => all_or_none(ctx, person, sent).await?,
        false => alone(ctx, sent).await?,
    };
    Ok(Acted { on, answers })
}

/// On which ground `by` may do an op of the sending program as `person`: written down where there is one,
/// for that program does the op itself.
pub(crate) fn do_its_own(
    ctx: &ExecCtx,
    person: AccountNumber,
    by: AccountNumber,
    op: String,
) -> Result<Option<Leave>, Error> {
    let program = ctx.env().sending_program()?;
    let named = NamedOp { program, op };
    let on = match may(ctx, by, &named, person)? {
        true => Some(Leave::Entrusted),
        false => agreed(ctx, person, by)?.then_some(Leave::Agreed),
    };
    if on.is_some() {
        write_down(ctx, person, by, named)?;
    }
    Ok(on)
}

/// Sends an op as a person, written down under who had it sent. The program it goes to sees the person,
/// by no key of theirs, so what wants one it refuses by itself.
fn send_as(
    ctx: &Ctx,
    person: AccountNumber,
    by: AccountNumber,
    named: NamedOp,
    op: Vec<u8>,
) -> Result<Sent, Error> {
    let program = named.program.clone();
    let act = write_down(ctx, person, by, named)?;
    let mut call = ctx.carry_raw_as(person, program.clone(), op);
    CARRIED.put(ctx, &call.ticket()?, &act);
    Ok((program, call))
}

/// One op by itself, whose end is this one's too.
async fn alone(ctx: &Ctx, sent: Vec<Sent>) -> Result<Vec<Vec<u8>>, Error> {
    let mut answers = Vec::new();
    for (program, mut call) in sent {
        let ticket = call.ticket()?;
        let held = AwaitedCall { program, ticket };
        ctx.hold(held, BringTo::Work(abi::encode(&ticket)))?;
        answers.push(call.await?);
        ctx.ending_with(ticket, &ticket)?;
    }
    Ok(answers)
}

/// Waits for calls that are kept all or none. Calls run in the order they were sent and answer in it, so
/// once an empty one after them is answered, whichever is still out waits on another program. Refused
/// here, all of them are undone; waited for, the others could not be any more.
async fn all_or_none(
    ctx: &Ctx,
    person: AccountNumber,
    sent: Vec<Sent>,
) -> Result<Vec<Vec<u8>>, Error> {
    let nothing = Op::ActAs {
        account: person,
        by: None,
        what: Doing::Ops(Vec::<WholeOp>::new()),
    };
    let mut after_them = ctx.call_raw(ctx.env().program.clone(), abi::encode(&nothing));
    let mut answers = vec![Vec::new(); sent.len()];
    let calls = sent.into_iter().map(|(_, call)| call);
    let mut out: Vec<(usize, Call)> = calls.enumerate().collect();
    poll_fn(|context| {
        let mut refused = None;
        out.retain_mut(|(nth, call)| match Pin::new(call).poll(context) {
            Poll::Pending => true,
            Poll::Ready(Ok(answer)) => {
                answers[*nth] = answer;
                false
            }
            Poll::Ready(Err(refusal)) => {
                refused.get_or_insert(refusal);
                false
            }
        });
        if let Some(refusal) = refused {
            return Poll::Ready(Err(refusal));
        }
        let every_other_answered = Pin::new(&mut after_them).poll(context).is_ready();
        match (every_other_answered, out.first()) {
            (false, _) => Poll::Pending,
            (true, None) => Poll::Ready(Ok(())),
            (true, Some((nth, _))) => {
                let nth = nth + 1;
                Poll::Ready(Err(wrong_state(format!(
                    "op {nth} waits on another program's answer, and several ops are kept all or none: ask for it alone"
                ))))
            }
        }
    })
    .await?;
    Ok(answers)
}
