//! What a person entrusted an agent with (identity's `Entrust`). An op refused because that person
//! alone may send it is one the agent sends as them (`ActAs`), and a vote that waits for theirs is
//! one the validators' program casts as the agent asks for it (its `Propose`): either is written out
//! whole at the end of the refusal, in place of a request to them. What `ActAs` answers is what each
//! op it sent answered.
use std::collections::BTreeSet;

use ::program::{AccountNumber, QueryCtx};
use approvals_trait::Target;
use identity_role::{Doing, NamedOp, Op, WholeOp, entrusted_by};
use validators_role::Motion;

use super::interface::op_name;
use super::sign::call_to_copy;
use crate::schema::schema_of;

const VOTE: &str = "vote";
const NOTE: &str = "<in the voters' language: what changes once it passes and why>";

/// The ops an `ActAs` sends as somebody; none where the op is no such one.
pub(super) fn sends(ctx: &QueryCtx, program: &str, payload: &[u8]) -> Vec<WholeOp> {
    let env = ctx.env();
    match env.role(abi::role::IDENTITY) {
        Ok(identity) if **identity == *program => {}
        _ => return Vec::new(),
    }
    match abi::decode(payload) {
        Ok(Op::ActAs {
            what: Doing::Ops(ops),
            ..
        }) => ops,
        _ => Vec::new(),
    }
}

/// The people whose votes decide, each once.
pub(super) fn voters(ctx: &QueryCtx) -> Option<Vec<AccountNumber>> {
    let voters = validators_role::voters(ctx).ok()?;
    let people = voters.into_iter().filter_map(|voter| voter.votes);
    Some(people.collect::<BTreeSet<_>>().into_iter().collect())
}

/// What `agent` sends instead of a request to sign `target`, where a person who may sign it
/// entrusted the agent with it.
pub(super) fn instead_of_asking(
    ctx: &QueryCtx,
    agent: AccountNumber,
    target: &Target,
    signers: &[AccountNumber],
) -> Option<String> {
    match target {
        Target::Op {
            program,
            op: payload,
        } => {
            let op = op_name(&schema_of(ctx, program).ok()?.decode_op(payload).ok()?)?;
            let named = NamedOp {
                program: program.clone(),
                op,
            };
            let entrusted = entrusted_by(ctx, signers, agent, named).ok()?;
            let account = *entrusted.first()?;
            let whole = WholeOp {
                program: program.clone(),
                op: payload.clone(),
            };
            let as_them = Op::ActAs {
                account,
                by: None,
                what: Doing::Ops(vec![whole]),
            };
            let env = ctx.env();
            let identity = env.role(abi::role::IDENTITY).ok()?;
            let call = call_to_copy(ctx, identity, &abi::encode(&as_them))?;
            Some(format!(
                "This refusal asked nobody, and nobody has to be asked: account {account} entrusted you with this op, so where it is what they want of you, send it as them with network_call: {call}"
            ))
        }
        Target::Vote { role, op } => {
            let env = ctx.env();
            let valset = env.role(abi::role::VALIDATORS).ok()?;
            let named = NamedOp {
                program: valset.clone(),
                op: VOTE.to_owned(),
            };
            let entrusted = entrusted_by(ctx, &voters(ctx)?, agent, named).ok()?;
            let whose = entrusted.iter().map(|account| format!("account {account}"));
            let whose = whose.reduce(|one, next| format!("{one} and {next}"))?;
            let ask = validators_role::Op::Propose {
                motion: Motion::Role {
                    role: role.clone(),
                    op: op.clone(),
                },
                note: NOTE.to_owned(),
                from: Some(super::sign::FROM.to_owned()),
            };
            let call = call_to_copy(ctx, valset, &abi::encode(&ask))?;
            Some(format!(
                "This refusal asked nobody. {whose} entrusted you with their vote, so where it is what they want of you, send this with network_call once <...> in it is written: {valset} casts their vote and asks whoever has still to vote: {call}"
            ))
        }
        Target::Ops(_) => None,
    }
}
