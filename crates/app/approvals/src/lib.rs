//! The `approvals` program: an account suggests one exact op, or several kept all or none, for
//! named people to run themselves, or a program asks a choice of two of its own ops and settles
//! it; each request keeps who answered it.
mod examples;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;

pub use ::program::preview::{LinkAction, LinkOp, LinkStatus, Preview, Tone};
pub use ::program::{AccountNumber, ProgramId};
pub use program::Approvals;
pub use store::{PageRequest, PageResponse};

use ::abi::bulk;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "ducktape-industries/approvals";

pub const OBJECT: &str = "approval";

pub const APPROVE: &str = "Approve";

pub const DECLINE: &str = "Decline";

/// One op of a program, as a request of several ops holds each of them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ProgramOp {
    pub program: ProgramId,
    pub payload: Vec<u8>,
}

/// What a request suggests its signers send.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Target {
    /// One op of a program, which a signer sends themself.
    Op {
        program: ProgramId,
        payload: Vec<u8>,
    },
    /// An op of the program bound to a role, through the validators' vote: each signer casts their own vote.
    Vote { role: String, op: Vec<u8> },
    /// Two ops of the program that asked, which a signer sends one of and that program settles.
    Choice {
        program: ProgramId,
        key: String,
        approve: Vec<u8>,
        decline: Vec<u8>,
    },
    /// Several ops of any programs, which a signer sends themself as one: run in order, kept all or none.
    Ops(Vec<ProgramOp>),
}

impl Target {
    pub fn sent<E>(
        &self,
        validators: impl FnOnce() -> Result<ProgramId, E>,
    ) -> Result<(ProgramId, Vec<u8>), E> {
        match self {
            Target::Op { program, payload } => Ok((program.clone(), payload.clone())),
            Target::Choice {
                program, approve, ..
            } => Ok((program.clone(), approve.clone())),
            Target::Ops(ops) => Ok(as_one(ops.iter().cloned())),
            Target::Vote { role, op } => {
                let vote = valset_contract::Op::Vote(valset_contract::Motion::Role {
                    role: role.clone(),
                    op: op.clone(),
                });
                Ok((validators()?, ::abi::encode(&vote)))
            }
        }
    }
}

/// Several ops as the one op of the kernel's `$bulk` that runs them in order, kept all or none.
pub fn as_one(ops: impl IntoIterator<Item = ProgramOp>) -> (ProgramId, Vec<u8>) {
    let steps = ops.into_iter().map(|op| bulk::Step {
        target: op.program,
        payload: op.payload,
        fills: Vec::new(),
    });
    let bulk = bulk::Bulk {
        steps: steps.collect(),
    };
    (bulk::PROGRAM.to_owned(), ::abi::encode(&bulk))
}

/// Whether a request still takes answers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum State {
    /// It takes answers.
    Open,
    /// Its answers are in: the first for an op, every signer's for a vote.
    Closed,
    /// Its asker took it back.
    Withdrawn,
}

/// One signer's answer.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Answered {
    /// Retired: approvals once sent the op itself and waited on its answer.
    Sent,
    /// Retired: approvals once saw the op it sent apply, at this height.
    Applied { height: u64 },
    /// Retired: the op approvals once sent was refused, for this reason.
    Failed { why: String },
    /// Declined.
    Declined,
    /// The signer says they ran the op: approvals does not see it, so the asker checks their frame.
    Ran,
    /// The program that asked a choice says the signer's approve op applied.
    Approved,
}

/// One signer's answer to a request.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Answer {
    pub by: AccountNumber,
    pub height: u64,
    pub answered: Answered,
}

/// A request: who suggested whom run what and why, and how it stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Approval {
    pub n: u64,
    pub asker: AccountNumber,
    pub target: Target,
    pub why: String,
    pub signers: Vec<AccountNumber>,
    pub height: u64,
    pub state: State,
    pub answers: Vec<Answer>,
}

/// One account's own answer beside the request it answered, without the request's op.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AnsweredRequest {
    pub n: u64,
    pub asker: AccountNumber,
    pub why: String,
    pub height: u64,
    pub answered: Answered,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "How you get a person to do what only their signature can do. When an op needs an account you don't act as (a person's own file, key or name, a deploy under a name someone else holds, a validators' vote), ask it here: the signer sees the exact op in their app and approves it with one tap, and you hear ran or declined. Post the request's link in a message that mentions them. Several ops that belong together go in one request, approved once and kept all or none, so never ask the same person many requests in a row where one says it. Approval requests: an account suggests one exact op, or several run as one, kept as they were asked, for named people to run themselves; a signer runs it from the link and records it with ran, or declines it, and each request keeps every answer. A program asks a choice for a person's yes or no on something of its own: two of its own ops, of which the person sends one, and it settles the request as that op applies. approvals sends no op. Its links are duck://<network>/@ducktape-industries/approvals/<n>."
)]
pub enum Op {
    #[tool_op(description = "Use it whenever an op needs someone else's signature, instead of asking them to send it by hand. Suggest one op, or several as one, for signers to run themselves: target is {op: {program, payload}} for an op of a program, {ops: [{program, payload}, ..]} for several ops of any programs that a signer approves once, run in order and kept all or none (each is an op a signer sends and that finishes in its own block: one that waits on another program's answer, such as an egress request or a compute run, makes the whole refused when it is sent, so ask it alone), or {vote: {role, op}} for an op of a role's program through the validators' vote, each signer casting their own; a program asks {choice: {program, key, approve, decline}} itself, as program, for two of its own ops, of which a signer sends one and the program settles it. why says what it is for. Any account (a choice only from its program, one open choice per key); refused for an op of approvals itself, for ops naming none, or for no signers. Returns the request's number.", returns = u64, example = crate::examples::ask)]
    Ask {
        target: Target,
        why: String,
        signers: Vec<AccountNumber>,
    },
    #[tool_op(description = "Retired, always refused: approvals sends no op. A signer runs the request's op themself and records it with ran.", example = crate::examples::approve)]
    Approve { n: u64 },
    #[tool_op(description = "Decline request n: only a signer who has not answered, while it is open. It closes a request for an op or several. Refused for a choice, which its program settles.", example = crate::examples::decline)]
    Decline { n: u64 },
    #[tool_op(description = "Take back request n while it is open: its asker only. Answers already given stay.", example = crate::examples::withdraw)]
    Withdraw { n: u64 },
    #[tool_op(description = "Record that you ran request n's op and it applied: only a signer who has not answered, while it is open. Refused for a choice, which its program settles. approvals does not see the op itself, so the asker checks the signer's frame. The first answer closes a request for an op or several; a vote closes once every signer answered.", example = crate::examples::ran)]
    Ran { n: u64 },
    #[tool_op(description = "List under each account the answers it gave before approvals kept that list, which History reads: a walk over every request in number order, page.limit requests a call (20 when null). Answers the cursor to pass as page.after for the next call, null once every request is walked. Anyone: it writes only what the requests' answers already say, and walking again changes nothing.", returns = Option<Vec<u8>>, example = crate::examples::index_history)]
    IndexHistory { page: PageRequest },
    #[tool_op(description = "From the program that asked choice key, in the frame where a signer's own approve or decline op applied to it: record by's answer (approved, or declined), which closes the request. Refused from any other sender, or for a by who is no signer still to answer it. A key with no open choice is already settled: nothing is written and it answers Ok.", example = crate::examples::settle)]
    Settle {
        key: String,
        by: AccountNumber,
        approved: bool,
    },
    #[tool_op(description = "From the program that asked choice key: take it back while it is open, as withdraw does for an asker. Refused from any sender but a program. A key with no open choice is already taken back: nothing is written and it answers Ok.", example = crate::examples::withdraw_choice)]
    WithdrawChoice { key: String },
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Approvals)]
pub enum Query {
    #[ask(Reply::Approval(Option<Approval>))]
    #[reads(state::APPROVALS)]
    #[tool_query(description = "One request: its asker, target op or ops, why, signers, state and every answer; null for none.", example = crate::examples::approval)]
    Approval { n: u64 },
    #[ask(Reply::Approvals(PageResponse<Approval>))]
    #[reads(state::WAITING, state::APPROVALS)]
    #[tool_query(description = "A page of the open requests a signer has not answered, oldest first.", example = crate::examples::waiting)]
    Waiting {
        signer: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Approvals(PageResponse<Approval>))]
    #[reads(state::ASKED, state::APPROVALS)]
    #[tool_query(description = "A page of the requests an account asked, oldest first, whatever their state.", example = crate::examples::asked)]
    Asked {
        by: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[reads(state::APPROVALS)]
    #[tool_query(description = "Plain-text labels of request links (each path [n]), a page at a time; null for a path that names no request. An omitted limit returns one reference; resume the same paths with next.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::LinkPreview(Option<Preview>))]
    #[reads(state::APPROVALS)]
    #[tool_query(description = "A preview of the link to request [n]: its why as title, who asked it and how it stands as caption, and its op as the body a reader describes by the target program's schema, or for several ops how many and of which programs; null for none.", example = crate::examples::link_preview)]
    LinkPreview { path: Vec<String>, lines: u64 },
    #[ask(Reply::LinkActions(Vec<LinkAction>))]
    #[reads(state::APPROVALS)]
    #[tool_query(description = "What reader may do from the link to request [n] now: for a signer who has not answered an open request, Approve (its op sent to its program, then ran here; several ops and that ran as one op of $bulk, kept all or none) and Decline, or for a choice Approve and Decline each sending one of its program's two ops; Withdraw for its asker while open; none otherwise.", example = crate::examples::link_actions)]
    LinkActions {
        path: Vec<String>,
        reader: AccountNumber,
    },
    #[ask(Reply::LinkStatus(Option<LinkStatus>))]
    #[reads(state::APPROVALS)]
    #[tool_query(description = "How the request a link names [n] stands once answered: Approved (good) or Declined (danger), Answered (quiet) for a vote every signer answered, Withdrawn (quiet); null while it is open or for none.", example = crate::examples::link_status)]
    LinkStatus { path: Vec<String> },
    #[ask(Reply::History(PageResponse<AnsweredRequest>))]
    #[reads(state::ANSWERED, state::APPROVALS)]
    #[tool_query(description = "A page of the answers an account gave, newest first by the block of the answer and then by the greater request number: each with its request's number, asker and why, and the block and kind of that account's own answer. It says what the account recorded, whatever became of the request since; approval reads the request itself, with its op, state and every answer.", example = crate::examples::history)]
    History {
        signer: AccountNumber,
        page: PageRequest,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Approval(Option<Approval>),
    Approvals(PageResponse<Approval>),
    LinkPreviews(::store::labels::Labels),
    LinkPreview(Option<Preview>),
    LinkActions(Vec<LinkAction>),
    LinkStatus(Option<LinkStatus>),
    History(PageResponse<AnsweredRequest>),
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Ask {
            target,
            why,
            signers,
        } => {
            let sends = match target {
                Target::Op { program, .. } => format!("an op of {program}"),
                Target::Vote { role, .. } => format!("a vote on the {role} role's program"),
                Target::Choice { program, .. } => format!("a choice of {program}"),
                Target::Ops(ops) => format!("{} ops run as one", ops.len()),
            };
            (
                format!("Suggest {sends}"),
                vec![
                    field("why", Value::text(why.clone())),
                    field(
                        "signers",
                        Value::List(signers.iter().copied().map(Value::Account).collect()),
                    ),
                ],
            )
        }
        Op::Approve { n } => (format!("Approve request {n} (retired)"), Vec::new()),
        Op::Decline { n } => (format!("Decline request {n}"), Vec::new()),
        Op::Withdraw { n } => (format!("Withdraw request {n}"), Vec::new()),
        Op::Ran { n } => (format!("Record that you ran request {n}"), Vec::new()),
        Op::IndexHistory { .. } => ("Index each account's answers".to_owned(), Vec::new()),
        Op::Settle { key, by, approved } => {
            let answer = match approved {
                true => "approved",
                false => "declined",
            };
            (
                format!("Settle choice {key}: {answer}"),
                vec![field("by", Value::Account(*by))],
            )
        }
        Op::WithdrawChoice { key } => (format!("Withdraw choice {key}"), Vec::new()),
    };
    describe::Description { title, fields }
}
