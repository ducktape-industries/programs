//! acp's chain side. An agent runs by one command its person approved on one computer (`ties`), and a
//! request for a turn of its goes to that computer alone, waiting while it is off (`turns`). The command
//! keeps each talk itself; here stands which session is whose. What the command asks before a step goes to
//! that same person through approvals (`questions`), unless they allowed all of it at once.
mod by_trait;
mod questions;
#[cfg(test)]
mod tests;
mod ties;
mod turns;

use ::program::implements::Implements;
use ::program::requires::{Halo, OnAComputer, Requires};
use ::program::schema::{Table, joined};
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
use abi::BlobId;
use abi::role::halo::Capability;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use contract::*;
use store::{Map, Set};
pub use turns::{begins, event};

/// What a computer is handed of a turn: whose it is, by which command it runs there and by whose word,
/// and the request, as blobs joined in order.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Handed {
    pub agent: AccountNumber,
    pub command: String,
    /// The tie's own, as the turn began: who let the agent run on their computer, and so the only one
    /// who allows a step there, whoever manages the agent by then.
    pub by: AccountNumber,
    pub questions_allowed: bool,
    /// The tie's own: a session kept under another is of another command.
    pub since: u64,
    pub body: Vec<BlobId>,
}

/// The session a talk goes on in, and the tie it was begun under.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Remembered {
    pub session: String,
    pub since: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Turn {
    pub agent: AccountNumber,
    pub stage: Stage,
}

/// What a person was last asked to approve a command with: the checksum of its file, which was not the
/// one named by the approval that stood, known by its block. After another approval they are asked anew.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct AskedFor {
    approved_at: u64,
    sha256: [u8; 32],
}

/// How far a turn is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Stage {
    /// Its command was told nothing yet.
    Handed = 0,
    /// Its command may have been told all of it, so it is never told again.
    Begun = 1,
    /// Its command waits for a person, and nothing runs for it on the computer but the command itself.
    Asking { kept: Vec<u8> } = 2,
    /// The person answered, and the computer is to tell the command.
    Told { yes: bool, kept: Vec<u8> } = 3,
}

pub const TIES: Map<AccountNumber, Tie> = Map::new("ties/");
pub const TALKS: Map<(AccountNumber, String), Remembered> = Map::new("talks/");
pub const TURNS: Map<u64, Turn> = Map::new("turns/");
/// The talk an open turn began, by its name, while its agent has said nothing in it: it may never have
/// heard what an agent is told once.
pub const FIRST_WORDS: Map<u64, String> = Map::new("first-words/");
/// What came of a turn's calls, each in parts joined in order, until the turn is over.
pub const RETURNED: Map<(u64, String), Vec<BlobId>> = Map::new("returned/");
const UNDER_WAY: Set<(u64, String)> = Set::new("under-way/");
/// The turns whose person answered, by the computer that is to tell their command.
pub const TOLD: Set<(Vec<u8>, u64)> = Set::new("told/");
/// The turns taken back, by the computer their command may still run on.
pub const STOPPING: Set<(Vec<u8>, u64)> = Set::new("stopping/");
const ASKED_FOR: Map<(Vec<u8>, String), AskedFor> = Map::new("asked-for/");

const OWN: &[Table] = &[
    TIES.table(),
    TALKS.table(),
    TURNS.table(),
    FIRST_WORDS.table(),
    RETURNED.table(),
    UNDER_WAY.table(),
    TOLD.table(),
    STOPPING.table(),
    ASKED_FOR.table(),
];

pub struct Acp;

impl Program for Acp {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    /// Asked by its own name, which an agent's settings give as the provider, so it fills no role: a
    /// network's `model` answers every other provider.
    const IMPLEMENTS: Option<Implements> = Some(Implements {
        roles: Vec::new,
        ..::program::implements!(Acp: model_trait, pending_trait)
    });
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[],
        halo: Some(Halo {
            grants: &[Capability::Command, Capability::Submit],
            targets: &[],
            optional: &[],
        }),
    };

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Local agents",
        says: "Runs a coding agent that is on it, by a command its owner approved, as an agent of this network.",
        has_switch: false,
    });

    const TABLES: &'static [Table] =
        &joined::<{ OWN.len() + halo_queue::TABLES.len() }>(&[OWN, halo_queue::TABLES]);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        halo_queue::renamed(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Tied { agent } => TIES.get(ctx, &agent).map(Reply::Tied),
            Query::Ties { page } => ties::page(ctx, &page).map(Reply::Ties),
            Query::Returned { id, calls } => {
                turns::what_returned(ctx, id, calls).map(Reply::Returned)
            }
        }
    }
}

impl Awaiting for Acp {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_queue::signed_by_an_account_or_node(&ctx)?;
        match op {
            Op::Tie {
                agent,
                node,
                command,
                questions_allowed,
            } => ties::tie(&ctx, agent, node, command, questions_allowed),
            Op::Untie { agent } => ties::untie(&ctx, agent),
            Op::Answer { id, yes } => questions::answer(&ctx, id, yes),
            Op::Began { id, talk } => turns::began(&ctx, id, talk).await,
            Op::Events(events) => turns::events(&ctx, events).await,
            Op::Asks { id, question, kept } => questions::asks(&ctx, id, &question, kept),
            Op::GoesOn { id } => questions::goes_on(&ctx, id),
            Op::UnderWay { id, call } => turns::under_way(&ctx, id, call),
            Op::End {
                id,
                last,
                events,
                answer,
                forgets,
            } => turns::end(&ctx, id, last, events, answer, forgets).await,
            Op::Changed { id, sha256 } => ties::changed(&ctx, id, sha256),
            Op::Stopped { id } => turns::stopped(&ctx, id),
            Op::Lost { node, limit } => turns::lost(&ctx, node, limit).await,
            Op::Hear => turns::hear(&ctx),
        }
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let turn = |id: &u64| vec![field("turn", Value::count(*id))];
    let (title, fields) = match op {
        Op::Tie {
            agent,
            node,
            command,
            questions_allowed,
        } => {
            let asks = match questions_allowed {
                true => "nobody: each is allowed at once",
                false => "whoever sends this",
            };
            let fields = vec![
                field("agent", Value::Account(*agent)),
                field("computer", Value::Key(node.clone())),
                field("command", Value::text(command)),
                field("what the command asks goes to", Value::text(asks)),
            ];
            ("Run an agent by a command on a computer", fields)
        }
        Op::Untie { agent } => (
            "Run an agent by no command any more",
            vec![field("agent", Value::Account(*agent))],
        ),
        Op::Answer { id, yes: true } => ("Allow what an agent's command asks, once", turn(id)),
        Op::Answer { id, yes: false } => ("Refuse what an agent's command asks", turn(id)),
        Op::Began { id, .. } => ("An agent's turn begins", turn(id)),
        Op::Events(events) => (
            "An agent's answer forms",
            events
                .first()
                .map(|event| turn(&event.id))
                .unwrap_or_default(),
        ),
        Op::Asks { id, question, .. } => {
            let mut fields = turn(id);
            fields.push(field("asks", Value::text(&question.title)));
            ("An agent's command asks before a step", fields)
        }
        Op::GoesOn { id } => ("An agent's turn goes on", turn(id)),
        Op::UnderWay { id, call } => {
            let mut fields = turn(id);
            fields.push(field("call", Value::text(call)));
            ("An agent waits no longer for a call", fields)
        }
        Op::End { id, .. } => ("An agent's turn is over", turn(id)),
        Op::Changed { id, sha256 } => {
            let mut fields = turn(id);
            fields.push(field("checksum", Value::Hash(sha256.to_vec())));
            ("An approved command changed on its computer", fields)
        }
        Op::Stopped { id } => ("A turn's command runs no more", turn(id)),
        Op::Lost { node, limit } => (
            "End the turns a computer left",
            vec![
                field("node", Value::Hash(node.clone())),
                field("limit", Value::count(*limit)),
            ],
        ),
        Op::Hear => (
            "Hear from halo each computer that stops running acp",
            Vec::new(),
        ),
    };
    describe::Description {
        title: title.to_owned(),
        fields,
    }
}
