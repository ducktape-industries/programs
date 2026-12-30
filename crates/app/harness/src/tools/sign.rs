//! The request that asks someone else to sign an op, whole and ready to send, for the end of a
//! refusal that says who may send that op.
use ::program::{AccountNumber, Asked, ProgramId, QueryCtx, Unsigned};
use approvals_contract::{Op, ProgramOp, Target};
use serde_json::{Value, json};
use valset_contract::voters;

use super::inner_op::{to_copy, unpacked};
use super::interface::encoded;
use super::{Write, entrusted};
use crate::schema::schema_of;

const WHY: &str = "<for whoever signs, in their language and in plain words: first what changes once they approve, then why it is needed, what happens if they don't approve, and whether it can be undone>";
const FROM: &str = "<the duck:// link of the message, task or page this came from>";
const SIGNERS: &str = "<the account number of each person who may sign it>";
const VOTERS: &str = "<the account number of each person who manages a validator's node account>";

// a longer op is not worth saying again to the agent that has just written it
const SAID_AGAIN: usize = 4096;

/// An op as an agent sent it.
pub(crate) struct Sent {
    program: ProgramId,
    payload: Vec<u8>,
}

impl Sent {
    pub(crate) fn of(write: &Write) -> Option<Sent> {
        (write.payload.len() <= SAID_AGAIN).then(|| Sent {
            program: write.target.clone(),
            payload: write.payload.clone(),
        })
    }
}

/// For an op its account may not send: the refusal's own words name who may.
pub(crate) fn after(ctx: &QueryCtx, thread: u64, sent: Sent, refused: &str) -> Option<String> {
    let asked = ctx.env().asked_in(refused)?;
    let Sent { program, payload } = sent;
    let as_somebody = entrusted::sends(ctx, &program, &payload);
    let was_its_own = as_somebody.is_none();
    let (program, payload) = as_somebody.unwrap_or((program, payload));
    let Asked {
        signers,
        is_the_asker,
        what,
    } = asked;
    let signers = match is_the_asker {
        true => asked_by(ctx, thread)
            .map(|asked| asked.person)
            .into_iter()
            .collect(),
        false => signers,
    };
    let target = match what {
        Unsigned::Itself => Target::Op { program, payload },
        Unsigned::AsVoteOf(role) => Target::Vote { role, op: payload },
        Unsigned::Instead { program, ops } => {
            let sent = |payload| ProgramOp {
                program: program.clone(),
                payload,
            };
            Target::Ops(ops.into_iter().map(sent).collect())
        }
        Unsigned::VoteInstead { role, op } => Target::Vote { role, op },
        Unsigned::ByTheScheduler => {
            let scheduled = scheduler_contract::Op::ScheduleAt {
                time: 0,
                target: program,
                payload,
            };
            Target::Vote {
                role: abi::role::SCHEDULER.to_owned(),
                op: abi::encode(&scheduled),
            }
        }
    };
    let agent = crate::agents::thread(ctx, thread).ok()?.agent;
    let by_their_leave = was_its_own
        .then(|| entrusted::instead_of_asking(ctx, agent, &target, &signers))
        .flatten();
    by_their_leave.or_else(|| request(ctx, thread, target, signers))
}

/// The request for any target; ops that belong together are one, `Target::Ops`. `None` where no
/// program takes requests.
pub(crate) fn request(
    ctx: &QueryCtx,
    thread: u64,
    target: Target,
    signers: Vec<AccountNumber>,
) -> Option<String> {
    let approvals = ctx.env().role(abi::role::APPROVALS).ok()?.clone();
    let (signers, unnamed) = match target {
        Target::Vote { .. } if signers.is_empty() => {
            (voters::voters(ctx).unwrap_or_default(), VOTERS)
        }
        _ => (signers, SIGNERS),
    };
    let is_unnamed = signers.is_empty();
    let ask = abi::encode(&Op::AskFrom {
        target,
        why: WHY.to_owned(),
        signers,
        from: asked_at(ctx, thread).unwrap_or_else(|| FROM.to_owned()),
    });
    let mut op = written_out(ctx, &approvals, &ask)?;
    if is_unnamed {
        op["ask_from"]["signers"] = json!([unnamed]);
    }
    let call = to_copy(&json!({ "program": approvals, "op": op }));
    Some(format!(
        "This refusal asked nobody. Where a request of yours for this op has run already, it is done and nothing is left to send. Otherwise, whoever signs decides by signing, so do not ask whether to ask them: send this with network_call now and post them its link, once each <...> in it is written: {call}"
    ))
}

/// An op in the words `network_call` takes, to send as it stands.
pub(super) fn call_to_copy(ctx: &QueryCtx, program: &str, op: &[u8]) -> Option<String> {
    let op = written_out(ctx, program, op)?;
    Some(to_copy(&json!({ "program": program, "op": op })))
}

fn written_out(ctx: &QueryCtx, program: &str, op: &[u8]) -> Option<Value> {
    let written = schema_of(ctx, program).ok()?.decode_op(op).ok()?;
    Some(with_text_as_text(ctx, program, unpacked(ctx, written), op))
}

// Bytes that are text, such as a key made of a path, read as that text where the op stays the same:
// whoever copies the request has nothing to turn into hex.
fn with_text_as_text(ctx: &QueryCtx, program: &str, op: Value, bytes: &[u8]) -> Value {
    let read = as_text(op.clone());
    match encoded(ctx, program, &read) {
        Ok(written) if written == bytes => read,
        _ => op,
    }
}

fn as_text(value: Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.into_iter().map(as_text).collect()),
        Value::Object(fields) => {
            let fields = fields.into_iter();
            Value::Object(fields.map(|(name, value)| (name, as_text(value))).collect())
        }
        Value::String(said) => match text_of(&said) {
            Some(text) => json!({ "utf8": text }),
            None => Value::String(said),
        },
        value => value,
    }
}

fn text_of(hex: &str) -> Option<String> {
    let text = String::from_utf8(design::unhex(hex)?).ok()?;
    let is_said = |letter: char| !letter.is_control() | (letter == '\0');
    (!text.is_empty() & text.chars().all(is_said)).then_some(text)
}

struct AskedBy {
    person: AccountNumber,
    root_key: String,
    root: Option<u64>,
    seq: u64,
}

// The newest message of a person's that this conversation still owes an answer. A post that said it
// was done before it was has answered it all the same, so then the one that last gave the turn.
fn asked_by(ctx: &QueryCtx, thread: u64) -> Option<AskedBy> {
    let mut owed = crate::owed::to_people(ctx, thread).ok()?;
    if let Some((person, asked)) = owed.pop() {
        return Some(AskedBy {
            person,
            root_key: asked.root_key,
            root: asked.root,
            seq: asked.seq,
        });
    }
    let last = crate::state::ASKED_IN.get(ctx, &thread).ok()??;
    let person = last.by.account()?;
    crate::posted::is_person(ctx, person)
        .ok()?
        .then(|| AskedBy {
            person,
            root_key: last.at.root_key(),
            root: last.thread,
            seq: last.seq,
        })
}

fn asked_at(ctx: &QueryCtx, thread: u64) -> Option<String> {
    let asked = asked_by(ctx, thread)?;
    let network = crate::agents::network(ctx).ok()?;
    let at = conversations_contract::Address::of_root_key(&asked.root_key)?;
    if let Some(room) = chat_contract::room_of(&at.root_key()) {
        let message = [room, asked.seq.to_string()];
        return crate::buried::link_on(&network, chat_contract::PROGRAM, &message);
    }
    let at = crate::rooms::thread_at(at, asked.root);
    let path = conversations_contract::link::path(&at, Some(asked.seq));
    crate::buried::link_on(&network, conversations_contract::PROGRAM, &path)
}
