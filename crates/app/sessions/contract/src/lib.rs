//! The sessions program's interface: its ops and queries over the sessions abi::session describes.
mod rules;
pub mod turns;

use abi::BlobId;
pub use abi::session::*;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::live::{self, Grant};
pub use rules::PROGRAM;

/// The sessions role's ops.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Op {
    /// The calling program declares one of its rooms' session, or ends it with `None`.
    Declare {
        room: String,
        declared: Option<Declared>,
    },
    /// A member node leads a session.
    Claim(Session),
    /// The leader commits one period's log.
    Commit(Log),
    /// The leader stops leading.
    Release(Session),
    /// Anyone shows the kernel that a commit's tick at `position` does not run from `state`
    /// to the root its node signed.
    Settle {
        session: Session,
        commit: u64,
        position: u64,
        state: Vec<(Vec<u8>, Vec<u8>)>,
    },
    /// Anyone shows the kernel that the input at `input` of a commit's tick at `position`
    /// carries a proof its key did not make over [`input_statement`].
    Unsigned {
        session: Session,
        commit: u64,
        position: u64,
        input: u64,
    },
    /// The validators' vote lets a barred node key lead sessions again.
    Lift { node: Vec<u8> },
    /// The leader stops leading a session it cannot run, and says why.
    Fail {
        session: Session,
        code: BlobId,
        reason: String,
        detail: String,
    },
    /// A validator disputes no commit of the session below `commits`.
    Checked { session: Session, commits: u64 },
    /// The next page of what an upgrade began over older rows.
    CarryOn,
}

/// The sessions role's queries.
#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Ask,
)]
#[ask(Contract)]
pub enum Query {
    /// One session's row.
    #[ask(Reply::Session(Option<Row>))]
    Session(crate::Session),
    /// Up to `limit` of a session's commits, from the one after `after`.
    #[ask(Reply::Commits(Vec<(u64, Committed)>))]
    Commits {
        session: crate::Session,
        after: Option<u64>,
        limit: u32,
    },
    /// Up to `limit` declared sessions with their rows, in session order, from the one after
    /// `after`.
    #[ask(Reply::Sessions(Vec<(Session, Row)>))]
    Sessions {
        after: Option<crate::Session>,
        limit: u32,
    },
    /// Up to `limit` of the node keys barred from leading, from the one after `after`.
    #[ask(Reply::Barred(Vec<Vec<u8>>))]
    Barred { after: Option<Vec<u8>>, limit: u32 },
    /// Why nobody leads a session.
    #[ask(Reply::Failure(Option<Failure>))]
    Failure(crate::Session),
}

/// The sessions role's replies, one per query.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    /// The row, if the session was ever declared.
    Session(Option<Row>),
    /// The page of commits, each by its number.
    Commits(Vec<(u64, Committed)>),
    /// The page of sessions, each with its row.
    Sessions(Vec<(Session, Row)>),
    /// The page of barred node keys.
    Barred(Vec<Vec<u8>>),
    /// The last node's failure to run the code the session's program runs now, while no node
    /// leads it.
    Failure(Option<Failure>),
}

/// What the node leading a room's session does there, acting as the room's program: publish the
/// session's state and hear every player's inputs.
pub fn leading() -> Grant {
    Grant {
        publish: vec![STATE_TRACK.into()],
        subscribe: vec![format!("{INPUT_TRACKS}/*")],
    }
}

/// Declares `room`'s session to the sessions role, or ends it with `None`, and grants the
/// program's own account, which the leading node acts as, what [`leading`] names in the room.
pub fn declare(
    ctx: &program::ExecCtx,
    room: impl Into<String>,
    declared: Option<Declared>,
) -> Result<(), program::Error> {
    let room = room.into();
    let role = ctx.env().role(abi::role::SESSIONS)?.clone();
    let own = own_account(ctx)?;
    match declared {
        Some(_) => live::grant(ctx, &room, Some(own), leading()),
        None => live::revoke(ctx, &room, Some(own)),
    }
    ctx.emit(role, &Op::Declare { room, declared }, program::Reply::None);
    Ok(())
}

pub fn own_account(ctx: &program::ExecCtx) -> Result<u64, program::Error> {
    use identity_contract::{Query, Reply};
    let role = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Query::OfProgram {
        program: ctx.env().program.clone(),
    };
    match ctx.query::<Query, Reply>(role.clone(), &asked)? {
        Reply::Number(Some(account)) => Ok(account),
        Reply::Number(None) => Err(program::not_found(
            "this program holds no account to lead its sessions as",
        )),
        other => Err(program::unexpected_reply(&role, "Account", &other)),
    }
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Declare", "Claim", "Commit", "Release", "Settle", "Unsigned", "Lift", "Fail",
            "Checked", "CarryOn"
        ]
    );
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some("sessions");
}
