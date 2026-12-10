//! The `approvals` program: a person is asked to sign one exact op, kept as it was asked, and
//! signs it by approving, which sends it as them in that same frame; each request keeps who
//! answered and what the op did.
mod examples;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;

pub use ::program::preview::{LinkAction, Preview};
pub use ::program::{AccountNumber, ProgramId};
pub use program::Approvals;
pub use store::{PageRequest, PageResponse};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "ducktape-industries/approvals";

pub const OBJECT: &str = "approval";

/// What a request asks its signers to send.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Target {
    /// One op of a program, sent as the signer who approves it.
    Op {
        program: ProgramId,
        payload: Vec<u8>,
    },
    /// An op of the program bound to a role, through the validators' vote: each approving signer casts their own vote.
    Vote { role: String, op: Vec<u8> },
}

impl Target {
    pub fn sent<E>(
        &self,
        validators: impl FnOnce() -> Result<ProgramId, E>,
    ) -> Result<(ProgramId, Vec<u8>), E> {
        match self {
            Target::Op { program, payload } => Ok((program.clone(), payload.clone())),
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

/// What one signer's answer did.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Answered {
    /// Approved; the op it sent waits on a call and has not answered yet.
    Sent,
    /// Approved; the op applied at this height.
    Applied { height: u64 },
    /// Approved; the op was refused, for this reason.
    Failed { why: String },
    /// Declined.
    Declined,
}

/// One signer's answer to a request.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Answer {
    pub by: AccountNumber,
    pub height: u64,
    pub answered: Answered,
}

/// A request: who asked whom to sign what and why, and how it stands.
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

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Approval requests: an account asks named people to sign one exact op, kept as it was asked; a signer approves it, which sends that op as them in the same frame, or declines it, and each request keeps every answer and what the op did. Its links are duck://<network>/@ducktape-industries/approvals/<n>."
)]
pub enum Op {
    #[tool_op(description = "Ask signers to sign one op: target is {op: {program, payload}} for an op of a program, sent as the signer who approves, or {vote: {role, op}} for an op of a role's program through the validators' vote, each approving signer casting their own. why says what it is for. Any account; refused for an op of approvals itself or no signers. Returns the request's number.", returns = u64, example = crate::examples::ask)]
    Ask {
        target: Target,
        why: String,
        signers: Vec<AccountNumber>,
    },
    #[tool_op(description = "Approve request n and send its op as yourself in this frame: only a signer who has not answered, while it is open, in a frame the signer signs and sends straight here. The first answer closes a request for an op; a vote closes once every signer answered.", example = crate::examples::approve)]
    Approve { n: u64 },
    #[tool_op(description = "Decline request n: only a signer who has not answered, while it is open, signing it themself. It closes a request for an op.", example = crate::examples::decline)]
    Decline { n: u64 },
    #[tool_op(description = "Take back request n while it is open: its asker only. Answers already given stay.", example = crate::examples::withdraw)]
    Withdraw { n: u64 },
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
    #[tool_query(description = "One request: its asker, target op, why, signers, state and every answer with what the op did; null for none.", example = crate::examples::approval)]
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
    #[tool_query(description = "A preview of the link to request [n]: its why and state as title and caption, and its op as the body a reader describes by the target program's schema; null for none.", example = crate::examples::link_preview)]
    LinkPreview { path: Vec<String>, lines: u64 },
    #[ask(Reply::LinkActions(Vec<LinkAction>))]
    #[reads(state::APPROVALS)]
    #[tool_query(description = "What reader may do from the link to request [n] now: Approve and Decline for a signer who has not answered an open request, Withdraw for its asker while open, each with its op of this program; none otherwise.", example = crate::examples::link_actions)]
    LinkActions {
        path: Vec<String>,
        reader: AccountNumber,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Approval(Option<Approval>),
    Approvals(PageResponse<Approval>),
    LinkPreviews(::store::labels::Labels),
    LinkPreview(Option<Preview>),
    LinkActions(Vec<LinkAction>),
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
            };
            (
                format!("Ask to sign {sends}"),
                vec![
                    field("why", Value::text(why.clone())),
                    field(
                        "signers",
                        Value::List(signers.iter().copied().map(Value::Account).collect()),
                    ),
                ],
            )
        }
        Op::Approve { n } => (
            format!("Approve request {n} and send its op as you"),
            Vec::new(),
        ),
        Op::Decline { n } => (format!("Decline request {n}"), Vec::new()),
        Op::Withdraw { n } => (format!("Withdraw request {n}"), Vec::new()),
    };
    describe::Description { title, fields }
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        ["Ask", "Approve", "Decline", "Withdraw"]
    );
}
