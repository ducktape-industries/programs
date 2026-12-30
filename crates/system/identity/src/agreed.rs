//! What a person agreed to ahead. They list the accounts whose requests they want nobody to ask them
//! about, and each counts by itself: an agent under one of them, or one of their own, is asked about until
//! it is listed too. approvals keeps every request, and has such a one done here as the person
//! (`DoAgreed`) in place of asking them. The program an op reaches learns who asked it from the same
//! record as for an entrusted one (`entrusted`). What says who holds the person's account, and what would
//! let others do more as them, waits for their own signature all the same.
use std::future::poll_fn;
use std::pin::Pin;
use std::task::Poll;

use ::program::{Call, Ctx, Error, ExecCtx, QueryCtx, invalid, unauthorized, wrong_state};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Map;

use crate::entrusted::{a_person_signs, manager_of, named_op, send_as, whoever_manages};
use crate::refusals::{called, sent_by};
use crate::rules::{acting, acts_under, may_act};
use crate::{AccountNumber, AgreedAhead, AgreedWith, Holder, Op, WholeOp};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Agreed {
    since: u64,
    others: Vec<Listed>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Listed {
    account: AccountNumber,
    /// Who decided what the agent listed does as the person signed. Under somebody else it doesn't count.
    managed_by: Option<AccountNumber>,
}

pub(crate) const AGREED: Map<AccountNumber, Agreed> = Map::new("agreed-ahead/");

pub(crate) fn agree_ahead(ctx: &ExecCtx, mut others: Vec<AccountNumber>) -> Result<(), Error> {
    let me = a_person_signs(ctx)?;
    if others.is_empty() {
        return Err(invalid(
            "this names nobody: name each account whose requests go through unasked, or send ask_me_again to be asked about everybody's",
        ));
    }
    others.sort_unstable();
    others.dedup();
    let mut listed = Vec::new();
    for account in others {
        let managed_by = whoever_manages(ctx, me, Holder::Account(account))?;
        listed.push(Listed {
            account,
            managed_by,
        });
    }
    let agreed = Agreed {
        since: ctx.env().time,
        others: listed,
    };
    AGREED.put(ctx, &me, &agreed);
    Ok(())
}

/// Adds one account to whoever is listed. The others stay as they were taken down, and `by` is taken down
/// anew, with whoever decides now what it does.
pub(crate) fn agree_ahead_to(ctx: &ExecCtx, by: AccountNumber) -> Result<(), Error> {
    let me = a_person_signs(ctx)?;
    let managed_by = whoever_manages(ctx, me, Holder::Account(by))?;
    let mut agreed = AGREED.get(ctx, &me)?.unwrap_or_else(|| Agreed {
        since: ctx.env().time,
        others: Vec::new(),
    });
    agreed.others.retain(|listed| listed.account != by);
    agreed.others.push(Listed {
        account: by,
        managed_by,
    });
    agreed.others.sort_unstable_by_key(|listed| listed.account);
    AGREED.put(ctx, &me, &agreed);
    Ok(())
}

pub(crate) fn ask_me_again(ctx: &ExecCtx) -> Result<(), Error> {
    AGREED.remove(ctx, &acting(ctx)?);
    Ok(())
}

/// Takes `account` off the list of whose requests nobody asks `person` about. With the last one, nothing
/// they agreed to ahead is left.
pub(crate) fn ask_again_about(
    ctx: &ExecCtx,
    person: AccountNumber,
    account: AccountNumber,
) -> Result<(), Error> {
    let Some(mut agreed) = AGREED.get(ctx, &person)? else {
        return Ok(());
    };
    agreed.others.retain(|listed| listed.account != account);
    match agreed.others.is_empty() {
        true => AGREED.remove(ctx, &person),
        false => AGREED.put(ctx, &person, &agreed),
    }
    Ok(())
}

fn stands(ctx: &QueryCtx, listed: &Listed) -> Result<bool, Error> {
    let Listed {
        account,
        managed_by,
    } = listed;
    Ok(may_act(ctx, *account)? && manager_of(ctx, *account)? == *managed_by)
}

/// Whether nobody has to ask `person` about what `by` asks of them.
pub(crate) fn agreed(
    ctx: &QueryCtx,
    person: AccountNumber,
    by: AccountNumber,
) -> Result<bool, Error> {
    let Some(agreed) = AGREED.get(ctx, &person)? else {
        return Ok(false);
    };
    if !may_act(ctx, person)? {
        return Ok(false);
    }
    let listed = agreed.others.iter().find(|listed| listed.account == by);
    listed.map_or(Ok(false), |listed| stands(ctx, listed))
}

pub(crate) fn agreed_to(
    ctx: &QueryCtx,
    by: AccountNumber,
    persons: Vec<AccountNumber>,
) -> Result<Vec<AccountNumber>, Error> {
    let mut agreed_to = Vec::new();
    for person in persons {
        if agreed(ctx, person, by)? {
            agreed_to.push(person);
        }
    }
    Ok(agreed_to)
}

pub(crate) fn agreed_ahead(
    ctx: &QueryCtx,
    person: AccountNumber,
) -> Result<Option<Open<AgreedAhead>>, Error> {
    let Some(Agreed { since, others }) = AGREED.get(ctx, &person)? else {
        return Ok(None);
    };
    let mut whose = vec![person];
    whose.extend(others.iter().map(|listed| listed.account));
    let mut told = Vec::new();
    for listed in &others {
        told.push(AgreedWith {
            account: listed.account,
            stands: stands(ctx, listed)?,
            under: acts_under(ctx, listed.account, &whose)?,
        });
    }
    Ok(Some(Open::of(&AgreedAhead {
        others: told,
        since,
    })))
}

/// Does as `person` what `by` asked of them, on the word of approvals, which keeps who asked what.
pub(crate) async fn do_agreed(
    ctx: &Ctx,
    person: AccountNumber,
    by: AccountNumber,
    ops: Vec<WholeOp>,
) -> Result<(), Error> {
    if ops.is_empty() {
        return Ok(());
    }
    let approvals = ctx.env().role(abi::role::APPROVALS)?.clone();
    if !ctx.sent_by_program(&approvals)? {
        return Err(unauthorized(format!(
            "only {approvals}, which keeps who asks what of whom, has done what somebody agreed to ahead: ask it there"
        )));
    }
    if !agreed(ctx, person, by)? {
        return Err(sent_by(
            ctx,
            person,
            format!(
                "{} did not agree ahead to what {} asks",
                called(ctx, person)?,
                called(ctx, by)?
            ),
        ));
    }
    let mut named = Vec::new();
    for WholeOp { program, op } in &ops {
        if ctx.same_program(program, &ctx.env().program)? {
            let op = abi::decode::<Op>(op).map_err(|unread| invalid(unread.to_string()))?;
            not_signed_alone(ctx, person, &op)?;
        }
        named.push(named_op(ctx, program, op)?);
    }
    let mut sent = Vec::new();
    for (WholeOp { op, .. }, named) in ops.into_iter().zip(named) {
        sent.push(send_as(ctx, person, by, named, op)?);
    }
    if sent.len() > 1 {
        let nothing = Op::DoAgreed {
            account: person,
            by,
            ops: Vec::new(),
        };
        let after_them = ctx.call_raw(ctx.env().program.clone(), abi::encode(&nothing));
        return all_or_none(sent, after_them).await;
    }
    for alone in sent {
        alone.await?;
    }
    Ok(())
}

/// Waits for calls that are kept all or none. Calls run in the order they were sent and answer in it, so
/// once the empty one after them is answered, whichever is still out waits on another program. Refused
/// here, all of them are undone; waited for, the others could not be any more.
async fn all_or_none(sent: Vec<Call>, mut after_them: Call) -> Result<(), Error> {
    let mut out: Vec<(usize, Call)> = (1..).zip(sent).collect();
    poll_fn(|context| {
        let mut refused = None;
        out.retain_mut(|(_, call)| match Pin::new(call).poll(context) {
            Poll::Pending => true,
            Poll::Ready(Ok(_)) => false,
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
            (true, Some((nth, _))) => Poll::Ready(Err(wrong_state(format!(
                "op {nth} waits on another program's answer, and several ops are kept all or none: ask for it alone"
            )))),
        }
    })
    .await
}

fn not_signed_alone(ctx: &QueryCtx, person: AccountNumber, op: &Op) -> Result<(), Error> {
    if !is_signed_alone(person, op) {
        return Ok(());
    }
    Err(sent_by(
        ctx,
        person,
        format!(
            "{} signs this alone, whatever they agreed to ahead: it says who holds their account, or what others may do as them",
            called(ctx, person)?
        ),
    ))
}

/// Whether an op of identity's waits for the person's own signature, whoever asks it of them.
pub(crate) fn is_signed_alone(person: AccountNumber, op: &Op) -> bool {
    match op {
        // who holds the account: its keys and devices, the words that bring it back, its end
        Op::AddKey { .. }
        | Op::AddKeyInvited { .. }
        | Op::AddGuard { .. }
        | Op::SetGuards { .. }
        | Op::PublishDeviceEntry { .. }
        | Op::RetireDeviceEntry { .. }
        | Op::FoundDeviceGroup { .. }
        | Op::CommitDeviceGroup { .. }
        | Op::PublishDeviceKeyPackages { .. }
        | Op::SetAccountMlsKey { .. }
        | Op::ShareSecret { .. }
        | Op::PublishRecoveryKey { .. }
        | Op::SealToRecoveryKey { .. }
        | Op::AnswerAsking { .. } => true,
        Op::RemoveKey { account, .. }
        | Op::AddReaderKey { account, .. }
        | Op::Suspend { account }
        | Op::Revoke { account } => *account == person,
        Op::RevokeMany { accounts } => accounts.contains(&person),
        // what others may do as them, or they as others
        Op::Entrust { .. }
        | Op::AgreeAhead { .. }
        | Op::AgreeAheadTo { .. }
        | Op::ActFor { .. } => true,
        // to want an agent somebody else made: from then on it counts as theirs (`acts_for`)
        Op::SetManager { manager, .. } => *manager == person,
        Op::CreateAgent { .. }
        | Op::SetName { .. }
        | Op::SetProfile { .. }
        | Op::SetAvatar { .. }
        | Op::SetLook { .. }
        | Op::SetBio { .. }
        | Op::SetStatus { .. }
        | Op::Resume { .. }
        | Op::SetOwnership { .. }
        | Op::AnswerParty { .. }
        | Op::NarrowTo { .. }
        | Op::SetScript { .. }
        | Op::SetStandIns { .. }
        | Op::Invite { .. }
        | Op::InviteNode { .. }
        | Op::WithdrawInvite { .. }
        | Op::Block { .. }
        | Op::TakeBack { .. }
        | Op::GiveBack { .. }
        | Op::AskMeAgain
        | Op::AddEphemeralKey { .. }
        | Op::RemoveEphemeralKey { .. } => false,
        // from a key on no account, or from a program: refused as they run, whoever is named the sender
        Op::Create { .. }
        | Op::CreateInvited { .. }
        | Op::AskToJoin { .. }
        | Op::StopAsking { .. }
        | Op::Foreign { .. }
        | Op::ForeignCard { .. }
        | Op::Crossed { .. }
        | Op::Recrossed { .. }
        | Op::NodeAccount { .. }
        | Op::NodeInvited { .. }
        | Op::ResourceAccount { .. }
        | Op::UseEntrusted { .. }
        | Op::DoAgreed { .. }
        | Op::CarryOn => false,
    }
}
