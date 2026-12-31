//! acp's chain side. An agent runs by a command that the person who manages it approved, on the computer it
//! was approved on (`commands`). A turn goes to the computer its talk began on, and one that begins a talk to
//! the computer the agent stays on, the first that took one of its talks. It waits there while that is off
//! (`turns`). The command keeps each talk itself; here stands which session is whose. What the command asks
//! before a step goes to that same person through approvals (`questions`), unless they allowed all of it at
//! once. What an agent read and thought stays on its computer where they chose that (`hiding`). How much of
//! that person's plan is used their computer says once an answer is over (`plans`). What is true of one
//! coding agent alone, a program of its own says (`adapters`), which the agent's settings name. A command
//! stays open from one turn of a talk to the next, until the talk is over (`staying`).
mod adapters;
mod by_trait;
mod commands;
mod hiding;
mod plans;
mod questions;
mod staying;
#[cfg(test)]
mod tests;
mod turns;
mod upgrade;

use ::program::implements::Implements;
use ::program::requires::{Halo, OnAComputer, Requires, WorksFor};
use ::program::schema::{Table, joined};
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
use abi::BlobId;
use abi::open::Open;
use abi::role::halo::Capability;
pub use adapters::{FAMILY, chosen_rows};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use commands::{Fits, fits};
pub use contract::*;
pub use hiding::HIDDEN;
pub use plans::{LastRead, PLANS, Said};
pub use questions::{ALLOWED, Allowed};
pub use staying::{STAYING, Stays};
use store::{Map, Set};
pub use turns::{begins, event};

/// What a turn that waits for a computer asks of one. `provider` is what the agent's settings name: the
/// adapter of its agent, or this program for the one its person approved, whichever it is. `body` is the
/// request, as blobs joined in order.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Wanted {
    pub agent: AccountNumber,
    pub provider: ProgramId,
    pub talk: String,
    pub body: Vec<BlobId>,
}

/// What a computer is handed of a turn: the same, and by which command it runs there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Handed {
    pub agent: AccountNumber,
    pub provider: ProgramId,
    pub command: String,
    /// Who had approved the command as the turn came to it, and so the only one who allows a step there,
    /// whoever manages the agent by then.
    pub by: AccountNumber,
    pub questions_allowed: bool,
    pub body: Vec<BlobId>,
}

/// The session a talk goes on in, and the command that keeps it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Session {
    pub session: String,
    pub node: Vec<u8>,
    pub command: String,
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

/// By agent and talk.
pub const SESSIONS: Map<(AccountNumber, String), Session> = Map::new("sessions/");
/// The computer that took the newest talk of an agent, where its next ones begin too.
pub const HOMES: Map<AccountNumber, Vec<u8>> = Map::new("homes/");
pub const TURNS: Map<u64, Turn> = Map::new("turns/");
/// The talk an open turn began, by its name, while its agent has said nothing in it: it may never have
/// heard what an agent is told once.
pub const FIRST_WORDS: Map<u64, String> = Map::new("first-words/");
/// What came of a turn's calls, each in parts joined in order, until the turn is over.
pub const RETURNED: Map<(u64, String), Vec<BlobId>> = Map::new("returned/");
pub const UNDER_WAY: Set<(u64, String)> = Set::new("under-way/");
/// The turns whose person answered, by the computer that is to tell their command.
pub const TOLD: Set<(Vec<u8>, u64)> = Set::new("told/");
/// What is to be stopped, by its computer: the command of a turn that was taken back, or one that may stay
/// open no more, each by the number of the turn that started it.
pub const STOPPING: Set<(Vec<u8>, u64)> = Set::new("stopping/");
const ASKED_FOR: Map<(Vec<u8>, String), AskedFor> = Map::new("asked-for/");

const OWN: &[Table] = &[
    adapters::CHOSEN.table(),
    ALLOWED.table(),
    HIDDEN.table(),
    SESSIONS.table(),
    HOMES.table(),
    TURNS.table(),
    FIRST_WORDS.table(),
    RETURNED.table(),
    UNDER_WAY.table(),
    TOLD.table(),
    STOPPING.table(),
    STAYING.table(),
    ASKED_FOR.table(),
    PLANS.table(),
    upgrade::TIES.table(),
    upgrade::TALKS.table(),
];

pub struct Acp;

impl Program for Acp {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    /// Each adapter says that whoever fills it takes the turns.
    const FILLS: &'static [&'static str] = &[acp_trait::NAME];
    /// An agent's settings may name it as the provider too, but the role `harness-provider` is for who
    /// answers a provider that is no program.
    const IMPLEMENTS: Option<Implements> = Some(Implements {
        roles: Vec::new,
        ..::program::implements!(Acp: acp_trait, ahead_trait, harness_provider_trait, pending_trait, placed_trait, subscriber_trait)
    });
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const LANDS_AFTER: &'static [&'static str] = &["halo"];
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
        works_for: WorksFor::Unasked,
    });

    const TABLES: &'static [Table] = &joined::<
        { OWN.len() + halo_queue::TABLES.len() + moves::TABLES.len() },
    >(&[OWN, halo_queue::TABLES, moves::TABLES]);
    const WALKS: &'static [&'static str] =
        &moves::names::<{ upgrade::MOVES.len() }>(upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, upgrade::MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, upgrade::carry_on)
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        adapters::renamed(ctx, from, to)?;
        halo_queue::renamed(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Returned { id, calls } => {
                turns::what_returned(ctx, id, calls).map(Reply::Returned)
            }
            Query::Adapters { page } => adapters::listed(ctx, &page).map(Reply::Adapters),
            Query::SetUp { adapter, folder } => {
                adapters::set_up(ctx, &adapter, folder).map(Reply::SetUp)
            }
            Query::Takes { node, ids } => turns::takes(ctx, &node, ids).map(Reply::Takes),
            Query::Enough { id } => turns::is_enough(ctx, id).map(Reply::Enough),
            Query::Interrupts { id, has_worked } => {
                turns::is_interrupted(ctx, id, has_worked).map(Reply::Enough)
            }
            Query::Plans { agent, provider } => {
                let plans = plans::of(ctx, &commands::stands(ctx, agent, &provider, None)?)?;
                Ok(Reply::Plans(plans.iter().map(Open::of).collect()))
            }
            Query::HidesSteps { agent } => Ok(Reply::HidesSteps(hiding::hides(ctx, agent))),
            Query::Open { node, page } => staying::open(ctx, &node, &page).map(Reply::Open),
        }
    }
}

impl Awaiting for Acp {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_queue::signed_by_an_account_or_node(&ctx)?;
        match op {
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
            Op::Changed { id, sha256 } => commands::changed(&ctx, id, sha256),
            Op::Stopped { id } => turns::stopped(&ctx, id),
            Op::Lost { node, limit } => turns::lost(&ctx, node, limit).await,
            #[allow(deprecated)]
            Op::Hear => Ok(()),
            Op::Adapt { adapter, choice } => adapters::adapt(&ctx, &adapter, choice),
            Op::AllowQuestions {
                agent,
                node,
                command,
                allowed,
            } => questions::allow(&ctx, agent, node, command, allowed),
            Op::Take { id } => turns::take(&ctx, id).await,
            Op::CarryOn => moves::after_landing(&ctx, &[], &Op::CarryOn, upgrade::carry_on),
            Op::Left {
                command,
                session,
                left,
            } => plans::read(&ctx, command, session, left),
            Op::HideSteps { agent, hidden } => hiding::hide(&ctx, agent, hidden),
            Op::StaysOpen {
                id,
                last,
                events,
                answer,
                kept,
            } => turns::stays_open(&ctx, id, last, events, answer, kept).await,
        }
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let turn = |id: &u64| vec![field("turn", Value::count(*id))];
    let (title, fields) = match op {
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
        Op::StaysOpen { id, .. } => (
            "An agent's turn is over, and its command stays open",
            turn(id),
        ),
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
        #[allow(deprecated)]
        Op::Hear => (
            "Do nothing: halo tells acp of its computers by itself",
            Vec::new(),
        ),
        Op::Adapt { adapter, choice } => {
            let mut fields = vec![field("adapter", Value::text(adapter))];
            let title = match choice {
                Choice::On { code } => {
                    fields.push(field("its code", Value::Hash(code.digest().to_vec())));
                    "Turn on the program that knows a coding agent"
                }
                Choice::Off => "Turn off the program that knows a coding agent",
                Choice::AsPublished => "Leave whether an adapter is on to who published it",
            };
            (title, fields)
        }
        Op::AllowQuestions {
            agent,
            node,
            command,
            allowed,
        } => {
            let title = match allowed {
                true => "Let an agent take every step without asking you",
                false => "Have an agent ask you before each step again",
            };
            let fields = vec![
                field("agent", Value::Account(*agent)),
                field("computer", Value::Key(node.clone())),
                field("command", Value::text(command)),
            ];
            (title, fields)
        }
        Op::Take { id } => ("A computer takes an agent's turn", turn(id)),
        Op::CarryOn => ("Go on with the work of an upgrade", Vec::new()),
        Op::Left { command, .. } => (
            "A computer says how much of a coding agent's plan is used",
            vec![field("command", Value::text(command))],
        ),
        Op::HideSteps { agent, hidden } => {
            let title = match hidden {
                true => "Keep what an agent reads and thinks on the computer it runs on",
                false => "Show what an agent reads and thinks to everybody here",
            };
            (title, vec![field("agent", Value::Account(*agent))])
        }
    };
    describe::Description {
        title: title.to_owned(),
        fields,
    }
}
