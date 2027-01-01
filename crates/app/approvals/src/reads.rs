//! What a request asks is judged as it is asked, by whoever can still mend it: each op reads as an op
//! of the program it goes to, by the schema that program's code carries (a code with none has its bytes
//! kept), a person or an agent signs for each signer, and each signer of a vote has one to cast. A choice
//! is a program's own, so whom it asks is that program's to say.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, QueryCtx, code, invalid};
use abi::role;
use borsh_json::{Fault, Interface};
use identity_role::{
    AsksAccount as _, CallsAccount as _, Kind, RequireAccount as _, known, name_and_number,
};
use validators_role::{Motion, Voter, voters};

use crate::{ProgramId, Subject, Target};

pub(crate) fn somebody_signs(
    ctx: &QueryCtx,
    target: &Subject,
    signers: &[AccountNumber],
) -> Result<(), Error> {
    if matches!(target, Subject::Choice { .. }) {
        return Ok(());
    }
    for signer in signers {
        ctx.require_account(*signer)?;
        if let Some(seat) = computers_seat(ctx, *signer)? {
            let computer = named(ctx, &[*signer])?;
            let whom = match seat.votes {
                Some(voter) => format!("ask {} instead, who manages it", named(ctx, &[voter])?),
                None => "ask whoever runs it".to_owned(),
            };
            return Err(invalid(format!(
                "{computer} is a validator's computer and no person signs as it, so nobody would see \
                 this: {whom}. An op that only the validators' vote may send is asked as target vote"
            )));
        }
        if let Some(nobody) = ctx.why_nobody_signs(*signer)? {
            return Err(invalid(nobody));
        }
    }
    Ok(())
}

/// The seat of the validator whose computer `account` is; none for any other account, nor where nobody
/// votes for a validator.
fn computers_seat(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<Voter>, Error> {
    let kind = known(ctx, account)?.and_then(|known| known.kind());
    let Some(Kind::Program { script: None, .. }) = kind else {
        return Ok(None);
    };
    let seats = match voters(ctx) {
        Err(refused) if refused.code == code::UNSUPPORTED => return Ok(None),
        seats => seats?,
    };
    let mut seats = seats.into_iter();
    Ok(seats.find(|seat| seat.computer == Some(account)))
}

/// Each account that votes for a validator, once.
fn voting(ctx: &QueryCtx) -> Result<BTreeSet<AccountNumber>, Error> {
    let votes = voters(ctx)?.into_iter().filter_map(|voter| voter.votes);
    Ok(votes.collect())
}

pub(crate) fn each_casts_a_vote(
    ctx: &QueryCtx,
    target: &Subject,
    signers: &[AccountNumber],
) -> Result<(), Error> {
    let Subject::Vote { .. } = target else {
        return Ok(());
    };
    let voters = voting(ctx)?;
    let voteless = (signers.iter().copied())
        .filter(|signer| !voters.contains(signer))
        .collect::<Vec<_>>();
    if signers.is_empty() {
        let who = who_votes(ctx, &voters)?;
        return Err(invalid(format!(
            "a vote's signers are who casts it, and this names none. {who}"
        )));
    }
    if voteless.is_empty() {
        return Ok(());
    }
    Err(invalid(format!(
        "no vote of the validators is cast by {}, so nothing would come of asking there. {}",
        named(ctx, &voteless)?,
        who_votes(ctx, &voters)?
    )))
}

fn who_votes(ctx: &QueryCtx, voters: &BTreeSet<AccountNumber>) -> Result<String, Error> {
    if voters.is_empty() {
        let nodes = "No account casts one here: each validator votes with its node's own key, on the computer that node runs on";
        return Ok(nodes.to_owned());
    }
    let named = named(ctx, voters)?;
    Ok(format!("The validators' votes are cast here by {named}"))
}

fn named<'a>(
    ctx: &QueryCtx,
    accounts: impl IntoIterator<Item = &'a AccountNumber>,
) -> Result<String, Error> {
    let mut named = Vec::new();
    for account in accounts {
        named.push(name_and_number(&ctx.called(*account)?, *account));
    }
    Ok(named.join(", "))
}

pub(crate) fn ops_read(ctx: &QueryCtx, target: &Target) -> Result<(), Error> {
    match target {
        Target::Op { program, payload } => reads(ctx, program, payload, "payload"),
        Target::Ops(ops) => (1..).zip(ops).try_for_each(|(at, op)| {
            let named = format!("the payload of op {at}");
            reads(ctx, &op.program, &op.payload, &named)
        }),
        Target::Vote { role, op } => voted_reads(ctx, role, op),
        Target::Choice { .. } => Ok(()),
    }
}

fn voted_reads(ctx: &QueryCtx, role: &str, op: &[u8]) -> Result<(), Error> {
    let program = &filling(ctx, role)?;
    let named = format!("the role {role} is filled by {program}, and the vote's op");
    reads(ctx, program, op, &named)
}

fn voted_within(ctx: &QueryCtx, program: &str, payload: &[u8]) -> Option<(String, Vec<u8>)> {
    if ctx.env().role(role::VALIDATORS).ok()? != program {
        return None;
    }
    let (validators_role::Op::Vote(motion) | validators_role::Op::VoteSince { motion, .. }) =
        abi::decode::<validators_role::Op>(payload).ok()?
    else {
        return None;
    };
    match motion {
        Motion::Role { role, op } => Some((role, op)),
        _ => None,
    }
}

fn filling(ctx: &QueryCtx, role: &str) -> Result<ProgramId, Error> {
    let roles = ctx.env().roles.clone();
    let filled = roles.iter().map(|(role, by)| format!("{role} by {by}"));
    let filled = filled.collect::<Vec<_>>().join(", ");
    if role == role::VALIDATORS {
        let own = their_own(ctx)?;
        return Err(invalid(format!(
            "a vote is no role's op. For what another program does by the vote, role is the one that \
             program fills and op is its op as it stands, with no Vote around it. The roles filled \
             here: {filled}. {own}"
        )));
    }
    if let Some(program) = roles.get(role) {
        return Ok(program.clone());
    }
    let own = their_own(ctx)?;
    Err(invalid(format!(
        "no program fills a role {role:?}, so no vote's op goes there. The roles filled here: {filled}. {own}"
    )))
}

fn their_own(ctx: &QueryCtx) -> Result<String, Error> {
    let validators = ctx.env().role(role::VALIDATORS)?.clone();
    let who = who_votes(ctx, &voting(ctx)?)?;
    Ok(format!(
        "What the validators decide of their own, such as a member, the door, the web app or a limit, \
         is no role's op: ask it with {validators}'s own Propose, which asks everyone who casts a vote \
         at once. {who}"
    ))
}

fn reads(ctx: &QueryCtx, program: &str, payload: &[u8], named: &str) -> Result<(), Error> {
    if ctx.code_of(program)?.is_none() {
        return Err(invalid(format!(
            "no program named {program} runs on this network, so nobody can send it an op"
        )));
    }
    let written = ctx.schema_of(program).ok().flatten();
    let interface = written.and_then(|written| Interface::read(&written).ok());
    if let Some(Err(unread)) = interface.map(|interface| interface.decode_op(payload))
        && !matches!(unread, Fault::Undefined { .. } | Fault::Unsupported { .. })
    {
        return Err(invalid(format!(
            "{named} is no op of {program}: {unread}. harness's network_call takes {program}'s op here \
             as JSON; elsewhere ducktape encode writes the bytes to give"
        )));
    }
    match voted_within(ctx, program, payload) {
        Some((role, op)) => voted_reads(ctx, &role, &op),
        None => Ok(()),
    }
}
