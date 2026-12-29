//! What a person entrusted an agent with (identity's `Entrust`). An op refused because that person
//! alone may send it is one the agent sends as them (`ActFor`), and a vote that waits for theirs is
//! one valset casts as the agent asks for it (its `Ask`): either is written out whole at the end of
//! the refusal, in place of a request to them. What `ActFor` answers is the answer of the op it sent.
use ::program::{AccountNumber, ProgramId, QueryCtx};
use approvals_contract::Target;
use identity_contract::{NamedOp, Op, entrusted_by};
use valset_contract::{Motion, voters};

use super::interface::op_name;
use super::sign::call_to_copy;
use crate::schema::schema_of;

const VOTE: &str = "vote";
const NOTE: &str = "<in the voters' language: what changes once it passes and why>";

/// The op an `ActFor` sends, and the program it goes to.
pub(super) fn sends(ctx: &QueryCtx, program: &str, payload: &[u8]) -> Option<(ProgramId, Vec<u8>)> {
    let env = ctx.env();
    let identity = env.role(abi::role::IDENTITY).ok()?;
    if *program != **identity {
        return None;
    }
    match abi::decode::<Op>(payload).ok()? {
        Op::ActFor { program, op, .. } => Some((program, op)),
        _ => None,
    }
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
        Target::Op { program, payload } => {
            let op = op_name(&schema_of(ctx, program).ok()?.decode_op(payload).ok()?)?;
            let named = NamedOp {
                program: program.clone(),
                op,
            };
            let entrusted = entrusted_by(ctx, signers, agent, named).ok()?;
            let account = *entrusted.first()?;
            let as_them = Op::ActFor {
                account,
                program: program.clone(),
                op: payload.clone(),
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
            let voters = voters::voters(ctx).ok()?;
            let entrusted = entrusted_by(ctx, &voters, agent, named).ok()?;
            let whose = entrusted.iter().map(|account| format!("account {account}"));
            let whose = whose.reduce(|one, next| format!("{one} and {next}"))?;
            let ask = valset_contract::Op::Ask {
                motion: Motion::Role {
                    role: role.clone(),
                    op: op.clone(),
                },
                note: NOTE.to_owned(),
            };
            let call = call_to_copy(ctx, valset, &abi::encode(&ask))?;
            Some(format!(
                "This refusal asked nobody. {whose} entrusted you with their vote, so where it is what they want of you, send this with network_call once <...> in it is written: valset casts their vote and asks whoever has still to vote: {call}"
            ))
        }
        _ => None,
    }
}
